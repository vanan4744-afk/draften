//! GPU-ready vertex extraction converting internal `f64` world coordinates (mm)
//! into origin-relative `f32` line segments via `FloatingOrigin::to_gpu_f32`.
//!
//! No raw world-to-`f32` casts occur anywhere in this crate.

pub mod bvh;
pub mod gpu_3d;
pub mod gpu_surface;
pub mod mesh_packet;

pub use bvh::{pick_scene_ray, Aabb, MeshBvh, PickHit};
pub use gpu_3d::{GpuCameraUniform, GpuMeshVertex, MESH_SHADER_WGSL};
pub use gpu_surface::{build_line_vertices, GpuAdapterSummary, GpuLineVertex, LINE_SHADER_WGSL};
pub use mesh_packet::{
    build_packet_from_bodies, build_scene_mesh_packet, BinaryMeshPacket, MeshPacketError,
    MESH_PACKET_HEADER_BYTES, MESH_PACKET_MAGIC, MESH_PACKET_VERSION,
};

use dc_doc::{
    transform_block_child, ColorRgba, Document, EntityId, EntityKind, HatchPattern, LineType,
};
use dc_math::{Point2, Point3, Vec3};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_4, PI, TAU};

/// Default segment count used to tessellate 2D circles cleanly for GPU line lists.
pub const DEFAULT_CIRCLE_SEGMENTS: usize = 64;
const MAX_HATCH_LINES: usize = 2000;
const MAX_BLOCK_DEPTH: usize = 8;

/// A single origin-relative line segment ready for GPU line-list upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderSegment {
    pub entity_id: EntityId,
    pub start_gpu: [f32; 3],
    pub end_gpu: [f32; 3],
    pub color: ColorRgba,
    pub lineweight_mm: f32,
    #[serde(default)]
    pub linetype: LineType,
}

/// World-space text label emitted for dimensions, leaders, and `Text2D` annotations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderText {
    pub entity_id: EntityId,
    pub position_gpu: [f32; 3],
    pub text: String,
    pub height_mm: f32,
    pub rotation_rad: f32,
    pub color: ColorRgba,
}

/// Infinite or semi-infinite non-printing construction guide (`Xline2D` / `Ray2D`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderInfiniteGuide {
    pub entity_id: EntityId,
    pub origin_gpu: [f32; 3],
    pub dir_gpu: [f32; 3],
    pub bidirectional: bool,
    pub color: ColorRgba,
}

/// Complete extracted scene frame suitable for WebGL/WebGPU/Canvas2D upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderScene {
    /// Floating origin subtracted from every vertex in `segments`.
    pub origin_offset_mm: Point3,
    pub segments: Vec<RenderSegment>,
    #[serde(default)]
    pub texts: Vec<RenderText>,
    #[serde(default)]
    pub guides: Vec<RenderInfiniteGuide>,
    pub total_entities: usize,
    pub visible_entities: usize,
}

/// Standard ViewCube orthographic/isometric camera presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewPreset {
    #[default]
    Iso,
    Top,
    Front,
    Right,
}

impl ViewPreset {
    /// Returns orthonormal screen basis vectors `(right, up, forward)` in world space (Z-up).
    pub fn basis(self) -> (Vec3, Vec3, Vec3) {
        let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
        let inv_sqrt3 = 1.0 / 3.0_f64.sqrt();
        let inv_sqrt6 = 1.0 / 6.0_f64.sqrt();
        match self {
            Self::Top => (
                Vec3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
                Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
            ),
            Self::Front => (
                Vec3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
                Vec3 {
                    x: 0.0,
                    y: -1.0,
                    z: 0.0,
                },
            ),
            Self::Right => (
                Vec3 {
                    x: 0.0,
                    y: 1.0,
                    z: 0.0,
                },
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 1.0,
                },
                Vec3 {
                    x: 1.0,
                    y: 0.0,
                    z: 0.0,
                },
            ),
            Self::Iso => (
                Vec3 {
                    x: inv_sqrt2,
                    y: inv_sqrt2,
                    z: 0.0,
                },
                Vec3 {
                    x: -inv_sqrt6,
                    y: inv_sqrt6,
                    z: 2.0 * inv_sqrt6,
                },
                Vec3 {
                    x: inv_sqrt3,
                    y: -inv_sqrt3,
                    z: inv_sqrt3,
                },
            ),
        }
    }
}

/// Extract visible entities from `doc` into origin-relative `f32` GPU segments & text labels.
pub fn extract_scene(doc: &Document, circle_segments: usize) -> RenderScene {
    let seg_count = circle_segments.max(12);
    let mut segments = Vec::with_capacity(doc.entity_count());
    let mut texts = Vec::new();
    let mut guides = Vec::new();
    let mut visible_entities = 0usize;

    for entity in doc.entities.values() {
        let Some(layer) = doc.layers.get(&entity.layer_id) else {
            continue;
        };
        if !layer.visible {
            continue;
        }
        visible_entities += 1;
        match &entity.kind {
            EntityKind::Xline2D { origin, direction } => {
                let len = direction.x.hypot(direction.y).max(1e-12);
                guides.push(RenderInfiniteGuide {
                    entity_id: entity.id,
                    origin_gpu: doc.origin.to_gpu_f32(Point3 {
                        x: origin.x,
                        y: origin.y,
                        z: 0.0,
                    }),
                    dir_gpu: [(direction.x / len) as f32, (direction.y / len) as f32, 0.0],
                    bidirectional: true,
                    color: layer.color,
                });
            }
            EntityKind::Ray2D { origin, direction } => {
                let len = direction.x.hypot(direction.y).max(1e-12);
                guides.push(RenderInfiniteGuide {
                    entity_id: entity.id,
                    origin_gpu: doc.origin.to_gpu_f32(Point3 {
                        x: origin.x,
                        y: origin.y,
                        z: 0.0,
                    }),
                    dir_gpu: [(direction.x / len) as f32, (direction.y / len) as f32, 0.0],
                    bidirectional: false,
                    color: layer.color,
                });
            }
            _ => {
                emit_entity(
                    doc,
                    entity.id,
                    &entity.kind,
                    layer.color,
                    layer.lineweight_mm as f32,
                    layer.linetype,
                    seg_count,
                    0,
                    &mut segments,
                    &mut texts,
                );
            }
        }
    }

    RenderScene {
        origin_offset_mm: doc.origin.offset_mm,
        segments,
        texts,
        guides,
        total_entities: doc.entity_count(),
        visible_entities,
    }
}

fn push_arrow(
    push_seg: &mut impl FnMut(Point2, Point2),
    tip: Point2,
    dir_x: f64,
    dir_y: f64,
    size: f64,
) {
    let perp_x = -dir_y * size * 0.34;
    let perp_y = dir_x * size * 0.34;
    let base = Point2 {
        x: tip.x - dir_x * size,
        y: tip.y - dir_y * size,
    };
    push_seg(
        tip,
        Point2 {
            x: base.x + perp_x,
            y: base.y + perp_y,
        },
    );
    push_seg(
        tip,
        Point2 {
            x: base.x - perp_x,
            y: base.y - perp_y,
        },
    );
}

fn emit_hatch_lines(
    boundary: &[Point2],
    spacing_mm: f64,
    angle_rad: f64,
    push_seg: &mut impl FnMut(Point2, Point2),
    remaining: &mut usize,
) {
    if boundary.len() < 3 || spacing_mm <= 0.0 || *remaining == 0 {
        return;
    }
    let (sa, ca) = angle_rad.sin_cos();
    // Rotate polygon by -angle so scanlines are horizontal in local space
    let rot: Vec<Point2> = boundary
        .iter()
        .map(|p| Point2 {
            x: p.x * ca + p.y * sa,
            y: -p.x * sa + p.y * ca,
        })
        .collect();
    let mut min_y = rot[0].y;
    let mut max_y = rot[0].y;
    for p in &rot {
        if p.y < min_y {
            min_y = p.y;
        }
        if p.y > max_y {
            max_y = p.y;
        }
    }
    let span = max_y - min_y;
    if span <= 1e-6 {
        return;
    }
    let step = spacing_mm.max(span / 400.0);
    let mut y = min_y + step * 0.5;
    let mut xs = Vec::with_capacity(16);

    while y < max_y && *remaining > 0 {
        xs.clear();
        for i in 0..rot.len() {
            let a = rot[i];
            let b = rot[(i + 1) % rot.len()];
            let crosses = (a.y <= y && b.y > y) || (b.y <= y && a.y > y);
            if crosses {
                let t = (y - a.y) / (b.y - a.y);
                xs.push(a.x + t * (b.x - a.x));
            }
        }
        xs.sort_by(|u, v| u.total_cmp(v));
        let mut idx = 0;
        while idx + 1 < xs.len() && *remaining > 0 {
            let x0 = xs[idx];
            let x1 = xs[idx + 1];
            if (x1 - x0) > 1e-5 {
                let p0 = Point2 {
                    x: x0 * ca - y * sa,
                    y: x0 * sa + y * ca,
                };
                let p1 = Point2 {
                    x: x1 * ca - y * sa,
                    y: x1 * sa + y * ca,
                };
                push_seg(p0, p1);
                *remaining -= 1;
            }
            idx += 2;
        }
        y += step;
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_entity(
    doc: &Document,
    entity_id: EntityId,
    kind: &EntityKind,
    color: ColorRgba,
    lineweight_mm: f32,
    linetype: LineType,
    seg_count: usize,
    depth: usize,
    segments: &mut Vec<RenderSegment>,
    texts: &mut Vec<RenderText>,
) {
    let mut push_seg_style = |p0: Point2, p1: Point2, lt: LineType, lw: f32| {
        let s3 = Point3 {
            x: p0.x,
            y: p0.y,
            z: 0.0,
        };
        let e3 = Point3 {
            x: p1.x,
            y: p1.y,
            z: 0.0,
        };
        segments.push(RenderSegment {
            entity_id,
            start_gpu: doc.origin.to_gpu_f32(s3),
            end_gpu: doc.origin.to_gpu_f32(e3),
            color,
            lineweight_mm: lw,
            linetype: lt,
        });
    };

    let push_text = |texts: &mut Vec<RenderText>, p: Point2, txt: String, h: f64, rot: f64| {
        texts.push(RenderText {
            entity_id,
            position_gpu: doc.origin.to_gpu_f32(Point3 {
                x: p.x,
                y: p.y,
                z: 0.0,
            }),
            text: txt,
            height_mm: h as f32,
            rotation_rad: rot as f32,
            color,
        });
    };

    match kind {
        EntityKind::Line2D { start, end } => {
            push_seg_style(*start, *end, linetype, lineweight_mm);
        }
        EntityKind::Circle2D { center, radius_mm } => {
            for i in 0..seg_count {
                let a0 = (i as f64) * TAU / (seg_count as f64);
                let a1 = ((i + 1) as f64) * TAU / (seg_count as f64);
                push_seg_style(
                    Point2 {
                        x: center.x + radius_mm * a0.cos(),
                        y: center.y + radius_mm * a0.sin(),
                    },
                    Point2 {
                        x: center.x + radius_mm * a1.cos(),
                        y: center.y + radius_mm * a1.sin(),
                    },
                    linetype,
                    lineweight_mm,
                );
            }
        }
        EntityKind::Polyline2D { points, closed } => {
            for w in points.windows(2) {
                push_seg_style(w[0], w[1], linetype, lineweight_mm);
            }
            if *closed && points.len() >= 3 {
                push_seg_style(points[points.len() - 1], points[0], linetype, lineweight_mm);
            }
        }
        EntityKind::Arc2D {
            center,
            radius_mm,
            start_angle_rad,
            end_angle_rad,
        } => {
            let sweep = dc_math::ccw_sweep_rad(*start_angle_rad, *end_angle_rad);
            let steps = ((sweep / TAU) * (seg_count as f64)).ceil().max(8.0) as usize;
            for i in 0..steps {
                let a0 = start_angle_rad + sweep * (i as f64) / (steps as f64);
                let a1 = start_angle_rad + sweep * ((i + 1) as f64) / (steps as f64);
                push_seg_style(
                    Point2 {
                        x: center.x + radius_mm * a0.cos(),
                        y: center.y + radius_mm * a0.sin(),
                    },
                    Point2 {
                        x: center.x + radius_mm * a1.cos(),
                        y: center.y + radius_mm * a1.sin(),
                    },
                    linetype,
                    lineweight_mm,
                );
            }
        }
        EntityKind::Ellipse2D {
            center,
            rx_mm,
            ry_mm,
            rotation_rad,
        } => {
            let (sr, cr) = rotation_rad.sin_cos();
            let pt = |ang: f64| {
                let lx = rx_mm * ang.cos();
                let ly = ry_mm * ang.sin();
                Point2 {
                    x: center.x + lx * cr - ly * sr,
                    y: center.y + lx * sr + ly * cr,
                }
            };
            for i in 0..seg_count {
                let a0 = (i as f64) * TAU / (seg_count as f64);
                let a1 = ((i + 1) as f64) * TAU / (seg_count as f64);
                push_seg_style(pt(a0), pt(a1), linetype, lineweight_mm);
            }
        }
        EntityKind::Polygon2D {
            center,
            radius_mm,
            sides,
            rotation_rad,
        } => {
            let verts =
                dc_math::regular_polygon_vertices(*center, *radius_mm, *sides, *rotation_rad);
            for i in 0..verts.len() {
                push_seg_style(
                    verts[i],
                    verts[(i + 1) % verts.len()],
                    linetype,
                    lineweight_mm,
                );
            }
        }
        EntityKind::Spline2D {
            control_points,
            closed,
        } => {
            let sampled = dc_math::sample_catmull_rom_spline(control_points, *closed, 12);
            for w in sampled.windows(2) {
                push_seg_style(w[0], w[1], linetype, lineweight_mm);
            }
        }
        EntityKind::DimensionLinear {
            p1,
            p2,
            offset_mm,
            text_override,
        } => {
            let dx = p2.x - p1.x;
            let dy = p2.y - p1.y;
            let len = dx.hypot(dy);
            if len <= 1e-6 {
                return;
            }
            let ux = dx / len;
            let uy = dy / len;
            let nx = -uy;
            let ny = ux;
            let sign = if *offset_mm >= 0.0 { 1.0 } else { -1.0 };
            let ext_over = 2.0 * sign;
            let d1 = Point2 {
                x: p1.x + nx * offset_mm,
                y: p1.y + ny * offset_mm,
            };
            let d2 = Point2 {
                x: p2.x + nx * offset_mm,
                y: p2.y + ny * offset_mm,
            };
            let lw = (lineweight_mm * 0.72).max(0.15);
            let mut ps = |a: Point2, b: Point2| push_seg_style(a, b, LineType::Continuous, lw);
            ps(
                *p1,
                Point2 {
                    x: d1.x + nx * ext_over,
                    y: d1.y + ny * ext_over,
                },
            );
            ps(
                *p2,
                Point2 {
                    x: d2.x + nx * ext_over,
                    y: d2.y + ny * ext_over,
                },
            );
            ps(d1, d2);
            let arr = (len * 0.1).clamp(2.2, 4.2);
            push_arrow(&mut ps, d1, -ux, -uy, arr);
            push_arrow(&mut ps, d2, ux, uy, arr);
            let mid = Point2 {
                x: 0.5 * (d1.x + d2.x) + nx * 2.4 * sign,
                y: 0.5 * (d1.y + d2.y) + ny * 2.4 * sign,
            };
            let label = text_override.clone().unwrap_or_else(|| {
                doc.metadata
                    .display_unit
                    .format_mm(len, 1)
                    .unwrap_or_else(|_| format!("{len:.1} mm"))
            });
            let mut ang = dy.atan2(dx);
            if ang > PI * 0.5 || ang < -PI * 0.5 {
                ang += PI;
            }
            push_text(texts, mid, label, 3.6, ang);
        }
        EntityKind::DimensionRadius {
            center,
            radius_mm,
            angle_rad,
            is_diameter,
            text_override,
        } => {
            let (sa, ca) = angle_rad.sin_cos();
            let p_edge = Point2 {
                x: center.x + radius_mm * ca,
                y: center.y + radius_mm * sa,
            };
            let p_start = if *is_diameter {
                Point2 {
                    x: center.x - radius_mm * ca,
                    y: center.y - radius_mm * sa,
                }
            } else {
                *center
            };
            let lw = (lineweight_mm * 0.72).max(0.15);
            let mut ps = |a: Point2, b: Point2| push_seg_style(a, b, LineType::Continuous, lw);
            ps(p_start, p_edge);
            let arr = (radius_mm * 0.22).clamp(2.0, 4.0);
            push_arrow(&mut ps, p_edge, ca, sa, arr);
            if *is_diameter {
                push_arrow(&mut ps, p_start, -ca, -sa, arr);
            }
            let unit = doc.metadata.display_unit;
            let val = if *is_diameter {
                radius_mm * 2.0
            } else {
                *radius_mm
            };
            let prefix = if *is_diameter { "Ø" } else { "R" };
            let label = text_override.clone().unwrap_or_else(|| {
                let formatted = unit
                    .format_mm(val, 1)
                    .unwrap_or_else(|_| format!("{val:.1} mm"));
                format!("{prefix}{formatted}")
            });
            let mid = Point2 {
                x: p_edge.x + ca * 4.0,
                y: p_edge.y + sa * 4.0,
            };
            push_text(texts, mid, label, 3.6, 0.0);
        }
        EntityKind::DimensionAngular {
            vertex,
            p1,
            p2,
            radius_mm,
            text_override,
        } => {
            let a1 = (p1.y - vertex.y).atan2(p1.x - vertex.x);
            let a2 = (p2.y - vertex.y).atan2(p2.x - vertex.x);
            let sweep = dc_math::ccw_sweep_rad(a1, a2);
            let lw = (lineweight_mm * 0.72).max(0.15);
            let mut ps = |a: Point2, b: Point2| push_seg_style(a, b, LineType::Continuous, lw);
            let steps = 20usize;
            for i in 0..steps {
                let t0 = a1 + sweep * (i as f64) / (steps as f64);
                let t1 = a1 + sweep * ((i + 1) as f64) / (steps as f64);
                ps(
                    Point2 {
                        x: vertex.x + radius_mm * t0.cos(),
                        y: vertex.y + radius_mm * t0.sin(),
                    },
                    Point2 {
                        x: vertex.x + radius_mm * t1.cos(),
                        y: vertex.y + radius_mm * t1.sin(),
                    },
                );
            }
            ps(
                *vertex,
                Point2 {
                    x: vertex.x + (radius_mm + 2.5) * a1.cos(),
                    y: vertex.y + (radius_mm + 2.5) * a1.sin(),
                },
            );
            ps(
                *vertex,
                Point2 {
                    x: vertex.x + (radius_mm + 2.5) * a2.cos(),
                    y: vertex.y + (radius_mm + 2.5) * a2.sin(),
                },
            );
            let mid_a = a1 + sweep * 0.5;
            let pos = Point2 {
                x: vertex.x + (radius_mm + 4.5) * mid_a.cos(),
                y: vertex.y + (radius_mm + 4.5) * mid_a.sin(),
            };
            let deg = sweep.to_degrees();
            let label = text_override
                .clone()
                .unwrap_or_else(|| format!("{deg:.1}°"));
            push_text(texts, pos, label, 3.6, 0.0);
        }
        EntityKind::Text2D {
            position,
            text,
            height_mm,
            rotation_rad,
        } => {
            push_text(texts, *position, text.clone(), *height_mm, *rotation_rad);
        }
        EntityKind::Leader2D {
            points,
            text,
            height_mm,
        } => {
            let lw = (lineweight_mm * 0.72).max(0.15);
            let mut ps = |a: Point2, b: Point2| push_seg_style(a, b, LineType::Continuous, lw);
            for w in points.windows(2) {
                ps(w[0], w[1]);
            }
            if points.len() >= 2 {
                let dx = points[0].x - points[1].x;
                let dy = points[0].y - points[1].y;
                let len = dx.hypot(dy);
                if len > 1e-6 {
                    push_arrow(&mut ps, points[0], dx / len, dy / len, 3.2);
                }
            }
            if let Some(last) = points.last() {
                ps(
                    *last,
                    Point2 {
                        x: last.x + 8.0,
                        y: last.y,
                    },
                );
                push_text(
                    texts,
                    Point2 {
                        x: last.x + 10.0,
                        y: last.y + height_mm * 0.25,
                    },
                    text.clone(),
                    *height_mm,
                    0.0,
                );
            }
        }
        EntityKind::Hatch2D {
            boundary,
            pattern,
            spacing_mm,
            angle_rad,
        } => {
            let lw = (lineweight_mm * 0.55).max(0.12);
            let mut ps = |a: Point2, b: Point2| push_seg_style(a, b, LineType::Continuous, lw);
            let mut remaining = MAX_HATCH_LINES;
            match pattern {
                HatchPattern::Diagonal => {
                    emit_hatch_lines(
                        boundary,
                        *spacing_mm,
                        FRAC_PI_4 + angle_rad,
                        &mut ps,
                        &mut remaining,
                    );
                }
                HatchPattern::Cross => {
                    emit_hatch_lines(
                        boundary,
                        *spacing_mm,
                        FRAC_PI_4 + angle_rad,
                        &mut ps,
                        &mut remaining,
                    );
                    emit_hatch_lines(
                        boundary,
                        *spacing_mm,
                        -FRAC_PI_4 + angle_rad,
                        &mut ps,
                        &mut remaining,
                    );
                }
                HatchPattern::Horizontal => {
                    emit_hatch_lines(boundary, *spacing_mm, *angle_rad, &mut ps, &mut remaining);
                }
                HatchPattern::Vertical => {
                    emit_hatch_lines(
                        boundary,
                        *spacing_mm,
                        PI * 0.5 + angle_rad,
                        &mut ps,
                        &mut remaining,
                    );
                }
                HatchPattern::Grid => {
                    emit_hatch_lines(boundary, *spacing_mm, *angle_rad, &mut ps, &mut remaining);
                    emit_hatch_lines(
                        boundary,
                        *spacing_mm,
                        PI * 0.5 + angle_rad,
                        &mut ps,
                        &mut remaining,
                    );
                }
            }
        }
        EntityKind::BlockRef {
            block_id,
            position,
            scale,
            rotation_rad,
        } => {
            if depth >= MAX_BLOCK_DEPTH {
                return;
            }
            let Some(def) = doc.get_block(*block_id) else {
                return;
            };
            for child in &def.entities {
                if let Some(world_child) =
                    transform_block_child(child, def.base_point, *position, *scale, *rotation_rad)
                {
                    emit_entity(
                        doc,
                        entity_id,
                        &world_child,
                        color,
                        lineweight_mm,
                        linetype,
                        seg_count,
                        depth + 1,
                        segments,
                        texts,
                    );
                }
            }
        }
        EntityKind::Xline2D { .. } | EntityKind::Ray2D { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_doc::{EntityId, EntityKind};
    use dc_math::{approx_eq_tol, FloatingOrigin, Point2};

    #[test]
    fn extract_scene_preserves_utm_precision_and_tessellates_circles(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = Document::new("UTM Render");
        let base_x = 785_432_125.0;
        let base_y = 9_215_678_500.0;
        doc.origin = FloatingOrigin::new(Point3::new(base_x, base_y, 0.0)?)?;

        let layer_id = doc.active_layer_id;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::Line2D {
                start: Point2::new(base_x, base_y)?,
                end: Point2::new(base_x + 12.5, base_y + 25.0)?,
            },
            None,
        )?;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::Circle2D {
                center: Point2::new(base_x + 5.0, base_y + 5.0)?,
                radius_mm: 2.0,
            },
            None,
        )?;

        let scene = extract_scene(&doc, 24);
        assert_eq!(scene.total_entities, 2);
        assert_eq!(scene.visible_entities, 2);
        // 1 line segment + 24 circle segments = 25 segments
        assert_eq!(scene.segments.len(), 25);

        let line = scene
            .segments
            .iter()
            .find(|s| s.start_gpu[0].abs() < 1e-4 && s.start_gpu[1].abs() < 1e-4)
            .ok_or("missing line segment")?;
        assert!(approx_eq_tol(f64::from(line.end_gpu[0]), 12.5, 1e-4));
        assert!(approx_eq_tol(f64::from(line.end_gpu[1]), 25.0, 1e-4));
        Ok(())
    }

    #[test]
    fn view_preset_bases_are_unit_length() {
        for preset in [
            ViewPreset::Iso,
            ViewPreset::Top,
            ViewPreset::Front,
            ViewPreset::Right,
        ] {
            let (r, u, f) = preset.basis();
            assert!((r.length() - 1.0).abs() < 1e-9);
            assert!((u.length() - 1.0).abs() < 1e-9);
            assert!((f.length() - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn build_line_vertices_emits_two_vertices_per_segment() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut doc = Document::new("Verts");
        let layer = doc.active_layer_id;
        doc.insert_entity_raw(
            EntityId::new(),
            layer,
            EntityKind::Line2D {
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(10.0, 20.0)?,
            },
            None,
        )?;
        let scene = extract_scene(&doc, 12);
        let verts = build_line_vertices(&scene);
        assert_eq!(verts.len(), 2);
        assert_eq!(verts[1].position, [10.0, 20.0, 0.0]);
        assert!(LINE_SHADER_WGSL.contains("vs_main"));
        Ok(())
    }

    #[test]
    fn stage_2b_renders_hatch_dimensions_and_blocks() -> Result<(), Box<dyn std::error::Error>> {
        use dc_doc::{BlockDef, BlockId};

        let mut doc = Document::new("Render 2B");
        let layer_id = doc.active_layer_id;
        let blk_id = BlockId::new();
        doc.upsert_block_raw(BlockDef {
            id: blk_id,
            name: "Marker".to_owned(),
            base_point: Point2::ORIGIN,
            entities: vec![EntityKind::Polygon2D {
                center: Point2::ORIGIN,
                radius_mm: 5.0,
                sides: 4,
                rotation_rad: 0.0,
            }],
            description: None,
        })?;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::BlockRef {
                block_id: blk_id,
                position: Point2::new(20.0, 10.0)?,
                scale: 2.0,
                rotation_rad: 0.0,
            },
            None,
        )?;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::DimensionLinear {
                p1: Point2::new(0.0, 0.0)?,
                p2: Point2::new(50.0, 0.0)?,
                offset_mm: -10.0,
                text_override: None,
            },
            None,
        )?;
        doc.insert_entity_raw(
            EntityId::new(),
            layer_id,
            EntityKind::Hatch2D {
                boundary: vec![
                    Point2::new(0.0, 0.0)?,
                    Point2::new(30.0, 0.0)?,
                    Point2::new(30.0, 20.0)?,
                    Point2::new(0.0, 20.0)?,
                ],
                pattern: HatchPattern::Horizontal,
                spacing_mm: 5.0,
                angle_rad: 0.0,
            },
            None,
        )?;

        let scene = extract_scene(&doc, 24);
        assert_eq!(scene.total_entities, 3);
        assert!(scene.segments.len() >= 15);
        assert!(scene.texts.iter().any(|t| t.text.contains("50.0 mm")));
        Ok(())
    }
}
