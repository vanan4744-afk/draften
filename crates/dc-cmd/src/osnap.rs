//! Pure `f64` Object Snap (OSNAP) query engine for Draften Stage 2A.

use dc_doc::{Document, EntityId, EntityKind};
use dc_math::{
    closest_point_on_circle, closest_point_on_segment, intersect_segments,
    regular_polygon_vertices, Point2,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::FRAC_PI_2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapKind {
    Endpoint,
    Midpoint,
    Center,
    Quadrant,
    Intersection,
    Nearest,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnapCandidate {
    pub point: Point2,
    pub kind: SnapKind,
    pub entity_id: Option<EntityId>,
}

/// Bitflag/config options for active OSNAP modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsnapConfig {
    pub endpoint: bool,
    pub midpoint: bool,
    pub center: bool,
    pub quadrant: bool,
    pub intersection: bool,
    pub nearest: bool,
}

impl Default for OsnapConfig {
    fn default() -> Self {
        Self {
            endpoint: true,
            midpoint: true,
            center: true,
            quadrant: true,
            intersection: true,
            nearest: false,
        }
    }
}

/// Find the highest-priority OSNAP candidate within `radius_mm` of `cursor`.
pub fn find_osnap(
    doc: &Document,
    cursor: Point2,
    radius_mm: f64,
    cfg: OsnapConfig,
) -> Option<SnapCandidate> {
    let mut best_priority: Option<(u8, f64, SnapCandidate)> = None;
    let mut segments: Vec<(EntityId, Point2, Point2)> = Vec::new();

    let mut consider =
        |point: Point2, kind: SnapKind, priority: u8, entity_id: Option<EntityId>| {
            let d = cursor.distance_to(point);
            if d > radius_mm {
                return;
            }
            let cand = SnapCandidate {
                point,
                kind,
                entity_id,
            };
            match best_priority {
                None => best_priority = Some((priority, d, cand)),
                Some((bp, bd, _)) if priority < bp || (priority == bp && d < bd) => {
                    best_priority = Some((priority, d, cand));
                }
                _ => {}
            }
        };

    for entity in doc.entities.values() {
        if let Some(layer) = doc.layers.get(&entity.layer_id) {
            if !layer.visible {
                continue;
            }
        }
        match &entity.kind {
            EntityKind::Line2D { start, end } => {
                segments.push((entity.id, *start, *end));
                if cfg.endpoint {
                    consider(*start, SnapKind::Endpoint, 1, Some(entity.id));
                    consider(*end, SnapKind::Endpoint, 1, Some(entity.id));
                }
                if cfg.midpoint {
                    consider(start.midpoint(*end), SnapKind::Midpoint, 2, Some(entity.id));
                }
                if cfg.nearest {
                    consider(
                        closest_point_on_segment(cursor, *start, *end),
                        SnapKind::Nearest,
                        5,
                        Some(entity.id),
                    );
                }
            }
            EntityKind::Polyline2D { points, closed } => {
                if cfg.endpoint {
                    for p in points {
                        consider(*p, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                }
                for w in points.windows(2) {
                    segments.push((entity.id, w[0], w[1]));
                    if cfg.midpoint {
                        consider(w[0].midpoint(w[1]), SnapKind::Midpoint, 2, Some(entity.id));
                    }
                    if cfg.nearest {
                        consider(
                            closest_point_on_segment(cursor, w[0], w[1]),
                            SnapKind::Nearest,
                            5,
                            Some(entity.id),
                        );
                    }
                }
                if *closed && points.len() >= 3 {
                    let a = points[points.len() - 1];
                    let b = points[0];
                    segments.push((entity.id, a, b));
                    if cfg.midpoint {
                        consider(a.midpoint(b), SnapKind::Midpoint, 2, Some(entity.id));
                    }
                }
            }
            EntityKind::Circle2D {
                center,
                radius_mm: r,
            } => {
                if cfg.center {
                    consider(*center, SnapKind::Center, 2, Some(entity.id));
                }
                if cfg.quadrant {
                    for k in 0..4 {
                        let a = (k as f64) * FRAC_PI_2;
                        consider(
                            Point2 {
                                x: center.x + r * a.cos(),
                                y: center.y + r * a.sin(),
                            },
                            SnapKind::Quadrant,
                            3,
                            Some(entity.id),
                        );
                    }
                }
                if cfg.nearest {
                    consider(
                        closest_point_on_circle(cursor, *center, *r),
                        SnapKind::Nearest,
                        5,
                        Some(entity.id),
                    );
                }
            }
            EntityKind::Arc2D {
                center,
                radius_mm: r,
                start_angle_rad,
                end_angle_rad,
            } => {
                if cfg.center {
                    consider(*center, SnapKind::Center, 2, Some(entity.id));
                }
                if cfg.endpoint {
                    consider(
                        Point2 {
                            x: center.x + r * start_angle_rad.cos(),
                            y: center.y + r * start_angle_rad.sin(),
                        },
                        SnapKind::Endpoint,
                        1,
                        Some(entity.id),
                    );
                    consider(
                        Point2 {
                            x: center.x + r * end_angle_rad.cos(),
                            y: center.y + r * end_angle_rad.sin(),
                        },
                        SnapKind::Endpoint,
                        1,
                        Some(entity.id),
                    );
                }
                if cfg.midpoint {
                    let sweep = dc_math::ccw_sweep_rad(*start_angle_rad, *end_angle_rad);
                    let mid_a = start_angle_rad + 0.5 * sweep;
                    consider(
                        Point2 {
                            x: center.x + r * mid_a.cos(),
                            y: center.y + r * mid_a.sin(),
                        },
                        SnapKind::Midpoint,
                        2,
                        Some(entity.id),
                    );
                }
            }
            EntityKind::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => {
                if cfg.center {
                    consider(*center, SnapKind::Center, 2, Some(entity.id));
                }
                if cfg.quadrant {
                    let (sr, cr) = rotation_rad.sin_cos();
                    for (lx, ly) in [(*rx_mm, 0.0), (-*rx_mm, 0.0), (0.0, *ry_mm), (0.0, -*ry_mm)] {
                        consider(
                            Point2 {
                                x: center.x + lx * cr - ly * sr,
                                y: center.y + lx * sr + ly * cr,
                            },
                            SnapKind::Quadrant,
                            3,
                            Some(entity.id),
                        );
                    }
                }
            }
            EntityKind::Polygon2D {
                center,
                radius_mm: r,
                sides,
                rotation_rad,
            } => {
                if cfg.center {
                    consider(*center, SnapKind::Center, 2, Some(entity.id));
                }
                let verts = regular_polygon_vertices(*center, *r, *sides, *rotation_rad);
                for (idx, v) in verts.iter().enumerate() {
                    if cfg.endpoint {
                        consider(*v, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                    let next = verts[(idx + 1) % verts.len()];
                    segments.push((entity.id, *v, next));
                    if cfg.midpoint {
                        consider(v.midpoint(next), SnapKind::Midpoint, 2, Some(entity.id));
                    }
                }
            }
            EntityKind::Spline2D { control_points, .. } => {
                if cfg.endpoint {
                    if let Some(first) = control_points.first() {
                        consider(*first, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                    if let Some(last) = control_points.last() {
                        consider(*last, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                }
            }
            EntityKind::DimensionLinear { p1, p2, .. } => {
                if cfg.endpoint {
                    consider(*p1, SnapKind::Endpoint, 1, Some(entity.id));
                    consider(*p2, SnapKind::Endpoint, 1, Some(entity.id));
                }
            }
            EntityKind::DimensionRadius { center, .. } => {
                if cfg.center {
                    consider(*center, SnapKind::Center, 2, Some(entity.id));
                }
            }
            EntityKind::DimensionAngular { vertex, .. } => {
                if cfg.endpoint {
                    consider(*vertex, SnapKind::Endpoint, 1, Some(entity.id));
                }
            }
            EntityKind::Text2D { position, .. } | EntityKind::BlockRef { position, .. } => {
                if cfg.endpoint {
                    consider(*position, SnapKind::Endpoint, 1, Some(entity.id));
                }
            }
            EntityKind::Leader2D { points, .. } => {
                if cfg.endpoint {
                    if let Some(first) = points.first() {
                        consider(*first, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                }
            }
            EntityKind::Hatch2D { boundary, .. } => {
                if cfg.endpoint {
                    for p in boundary {
                        consider(*p, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                }
            }
        }
    }

    if cfg.intersection {
        for i in 0..segments.len() {
            for j in (i + 1)..segments.len() {
                if segments[i].0 == segments[j].0 {
                    continue;
                }
                if let Some(hit) =
                    intersect_segments(segments[i].1, segments[i].2, segments[j].1, segments[j].2)
                {
                    consider(hit, SnapKind::Intersection, 1, Some(segments[i].0));
                }
            }
        }
    }

    best_priority.map(|(_, _, c)| c)
}
