//! GPU-ready vertex extraction converting internal `f64` world coordinates (mm)
//! into origin-relative `f32` line segments via `FloatingOrigin::to_gpu_f32`.
//!
//! No raw world-to-`f32` casts occur anywhere in this crate.

pub mod gpu_surface;

pub use gpu_surface::{build_line_vertices, GpuAdapterSummary, GpuLineVertex, LINE_SHADER_WGSL};

use dc_doc::{ColorRgba, Document, EntityId, EntityKind};
use dc_math::{Point3, Vec3};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Default segment count used to tessellate 2D circles cleanly for GPU line lists.
pub const DEFAULT_CIRCLE_SEGMENTS: usize = 64;

/// A single origin-relative line segment ready for GPU line-list upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderSegment {
    pub entity_id: EntityId,
    pub start_gpu: [f32; 3],
    pub end_gpu: [f32; 3],
    pub color: ColorRgba,
    pub lineweight_mm: f32,
}

/// Complete extracted scene frame suitable for WebGL/WebGPU/Canvas2D upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderScene {
    /// Floating origin subtracted from every vertex in `segments`.
    pub origin_offset_mm: Point3,
    pub segments: Vec<RenderSegment>,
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

/// Extract visible entities from `doc` into origin-relative `f32` GPU segments.
pub fn extract_scene(doc: &Document, circle_segments: usize) -> RenderScene {
    let seg_count = circle_segments.max(12);
    let mut segments = Vec::with_capacity(doc.entity_count());
    let mut visible_entities = 0usize;

    for entity in doc.entities.values() {
        let Some(layer) = doc.layers.get(&entity.layer_id) else {
            continue;
        };
        if !layer.visible {
            continue;
        }
        visible_entities += 1;
        let lineweight_mm = layer.lineweight_mm as f32;

        let mut push_seg = |p0: dc_math::Point2, p1: dc_math::Point2| {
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
                entity_id: entity.id,
                start_gpu: doc.origin.to_gpu_f32(s3),
                end_gpu: doc.origin.to_gpu_f32(e3),
                color: layer.color,
                lineweight_mm,
            });
        };

        match &entity.kind {
            EntityKind::Line2D { start, end } => {
                push_seg(*start, *end);
            }
            EntityKind::Circle2D { center, radius_mm } => {
                for i in 0..seg_count {
                    let a0 = (i as f64) * TAU / (seg_count as f64);
                    let a1 = ((i + 1) as f64) * TAU / (seg_count as f64);
                    push_seg(
                        dc_math::Point2 {
                            x: center.x + radius_mm * a0.cos(),
                            y: center.y + radius_mm * a0.sin(),
                        },
                        dc_math::Point2 {
                            x: center.x + radius_mm * a1.cos(),
                            y: center.y + radius_mm * a1.sin(),
                        },
                    );
                }
            }
            EntityKind::Polyline2D { points, closed } => {
                for w in points.windows(2) {
                    push_seg(w[0], w[1]);
                }
                if *closed && points.len() >= 3 {
                    push_seg(points[points.len() - 1], points[0]);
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
                    push_seg(
                        dc_math::Point2 {
                            x: center.x + radius_mm * a0.cos(),
                            y: center.y + radius_mm * a0.sin(),
                        },
                        dc_math::Point2 {
                            x: center.x + radius_mm * a1.cos(),
                            y: center.y + radius_mm * a1.sin(),
                        },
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
                    dc_math::Point2 {
                        x: center.x + lx * cr - ly * sr,
                        y: center.y + lx * sr + ly * cr,
                    }
                };
                for i in 0..seg_count {
                    let a0 = (i as f64) * TAU / (seg_count as f64);
                    let a1 = ((i + 1) as f64) * TAU / (seg_count as f64);
                    push_seg(pt(a0), pt(a1));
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
                    push_seg(verts[i], verts[(i + 1) % verts.len()]);
                }
            }
            EntityKind::Spline2D {
                control_points,
                closed,
            } => {
                let sampled = dc_math::sample_catmull_rom_spline(control_points, *closed, 12);
                for w in sampled.windows(2) {
                    push_seg(w[0], w[1]);
                }
            }
        }
    }

    RenderScene {
        origin_offset_mm: doc.origin.offset_mm,
        segments,
        total_entities: doc.entity_count(),
        visible_entities,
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
}
