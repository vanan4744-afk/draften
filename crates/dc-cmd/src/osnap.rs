//! Pure `f64` Object Snap (OSNAP) query engine for Draften (`Endpoint`, `Midpoint`,
//! `Center`, `Quadrant`, `Intersection`, `Perpendicular`, `Tangent`, `Nearest`).

use dc_doc::{Document, EntityId, EntityKind};
use dc_math::{
    ccw_sweep_rad, closest_point_on_circle, closest_point_on_segment, intersect_segments,
    regular_polygon_vertices, Point2,
};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapKind {
    Endpoint,
    Midpoint,
    Center,
    Quadrant,
    Intersection,
    Perpendicular,
    Tangent,
    Nearest,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnapCandidate {
    pub point: Point2,
    pub kind: SnapKind,
    pub entity_id: Option<EntityId>,
}

fn default_true() -> bool {
    true
}

/// Bitflag/config options for active OSNAP modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsnapConfig {
    pub endpoint: bool,
    pub midpoint: bool,
    pub center: bool,
    pub quadrant: bool,
    pub intersection: bool,
    #[serde(default = "default_true")]
    pub perpendicular: bool,
    #[serde(default = "default_true")]
    pub tangent: bool,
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
            perpendicular: true,
            tangent: true,
            nearest: false,
        }
    }
}

#[derive(Clone, Copy)]
enum LinePrim {
    Segment(EntityId, Point2, Point2),
    Ray(EntityId, Point2, Point2),
    Xline(EntityId, Point2, Point2),
}

fn angle_on_arc(angle: f64, start: f64, end: f64) -> bool {
    let sweep = ccw_sweep_rad(start, end);
    let mut rel = (angle - start).rem_euclid(TAU);
    if rel < 0.0 {
        rel += TAU;
    }
    rel <= sweep + 1e-7
}

fn foot_on_line_prim(anchor: Point2, prim: LinePrim) -> Option<(EntityId, Point2)> {
    match prim {
        LinePrim::Segment(id, a, b) => {
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let len2 = dx * dx + dy * dy;
            if len2 <= 1e-12 {
                return None;
            }
            let t = ((anchor.x - a.x) * dx + (anchor.y - a.y) * dy) / len2;
            if !(0.0..=1.0).contains(&t) {
                return None;
            }
            Some((
                id,
                Point2 {
                    x: a.x + t * dx,
                    y: a.y + t * dy,
                },
            ))
        }
        LinePrim::Ray(id, origin, dir) => {
            let len2 = dir.x * dir.x + dir.y * dir.y;
            if len2 <= 1e-12 {
                return None;
            }
            let t = ((anchor.x - origin.x) * dir.x + (anchor.y - origin.y) * dir.y) / len2;
            if t < 0.0 {
                return None;
            }
            Some((
                id,
                Point2 {
                    x: origin.x + t * dir.x,
                    y: origin.y + t * dir.y,
                },
            ))
        }
        LinePrim::Xline(id, origin, dir) => {
            let len2 = dir.x * dir.x + dir.y * dir.y;
            if len2 <= 1e-12 {
                return None;
            }
            let t = ((anchor.x - origin.x) * dir.x + (anchor.y - origin.y) * dir.y) / len2;
            Some((
                id,
                Point2 {
                    x: origin.x + t * dir.x,
                    y: origin.y + t * dir.y,
                },
            ))
        }
    }
}

fn intersect_line_prims(a: LinePrim, b: LinePrim) -> Option<(EntityId, Point2)> {
    match (a, b) {
        (LinePrim::Segment(id_a, a1, a2), LinePrim::Segment(id_b, b1, b2)) => {
            if id_a == id_b {
                return None;
            }
            intersect_segments(a1, a2, b1, b2).map(|p| (id_a, p))
        }
        _ => {
            let (id_a, p, r, t_min, t_max) = match a {
                LinePrim::Segment(id, s, e) => (
                    id,
                    s,
                    Point2 {
                        x: e.x - s.x,
                        y: e.y - s.y,
                    },
                    0.0,
                    1.0,
                ),
                LinePrim::Ray(id, o, d) => (id, o, d, 0.0, f64::INFINITY),
                LinePrim::Xline(id, o, d) => (id, o, d, f64::NEG_INFINITY, f64::INFINITY),
            };
            let (id_b, q, s, u_min, u_max) = match b {
                LinePrim::Segment(id, s0, e0) => (
                    id,
                    s0,
                    Point2 {
                        x: e0.x - s0.x,
                        y: e0.y - s0.y,
                    },
                    0.0,
                    1.0,
                ),
                LinePrim::Ray(id, o, d) => (id, o, d, 0.0, f64::INFINITY),
                LinePrim::Xline(id, o, d) => (id, o, d, f64::NEG_INFINITY, f64::INFINITY),
            };
            if id_a == id_b {
                return None;
            }
            let rxs = r.x * s.y - r.y * s.x;
            if rxs.abs() <= 1e-12 {
                return None;
            }
            let qmp = Point2 {
                x: q.x - p.x,
                y: q.y - p.y,
            };
            let t = (qmp.x * s.y - qmp.y * s.x) / rxs;
            let u = (qmp.x * r.y - qmp.y * r.x) / rxs;
            if t >= t_min - 1e-9 && t <= t_max + 1e-9 && u >= u_min - 1e-9 && u <= u_max + 1e-9 {
                Some((
                    id_a,
                    Point2 {
                        x: p.x + t * r.x,
                        y: p.y + t * r.y,
                    },
                ))
            } else {
                None
            }
        }
    }
}

/// Find the highest-priority OSNAP candidate within `radius_mm` of `cursor` without an active anchor.
pub fn find_osnap(
    doc: &Document,
    cursor: Point2,
    radius_mm: f64,
    cfg: OsnapConfig,
) -> Option<SnapCandidate> {
    find_osnap_with_anchor(doc, cursor, None, radius_mm, cfg)
}

/// Find the highest-priority OSNAP candidate within `radius_mm` of `cursor`, using `anchor`
/// (if present) for exact `Perpendicular` and `Tangent` computations.
pub fn find_osnap_with_anchor(
    doc: &Document,
    cursor: Point2,
    anchor: Option<Point2>,
    radius_mm: f64,
    cfg: OsnapConfig,
) -> Option<SnapCandidate> {
    let mut best_priority: Option<(u8, f64, SnapCandidate)> = None;
    let mut line_prims: Vec<LinePrim> = Vec::new();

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
                line_prims.push(LinePrim::Segment(entity.id, *start, *end));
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
            EntityKind::Xline2D { origin, direction } => {
                line_prims.push(LinePrim::Xline(entity.id, *origin, *direction));
                if cfg.endpoint {
                    consider(*origin, SnapKind::Endpoint, 1, Some(entity.id));
                }
                if cfg.nearest {
                    if let Some((_, foot)) =
                        foot_on_line_prim(cursor, LinePrim::Xline(entity.id, *origin, *direction))
                    {
                        consider(foot, SnapKind::Nearest, 5, Some(entity.id));
                    }
                }
            }
            EntityKind::Ray2D { origin, direction } => {
                line_prims.push(LinePrim::Ray(entity.id, *origin, *direction));
                if cfg.endpoint {
                    consider(*origin, SnapKind::Endpoint, 1, Some(entity.id));
                }
                if cfg.nearest {
                    if let Some((_, foot)) =
                        foot_on_line_prim(cursor, LinePrim::Ray(entity.id, *origin, *direction))
                    {
                        consider(foot, SnapKind::Nearest, 5, Some(entity.id));
                    }
                }
            }
            EntityKind::Polyline2D { points, closed } => {
                if cfg.endpoint {
                    for p in points {
                        consider(*p, SnapKind::Endpoint, 1, Some(entity.id));
                    }
                }
                for w in points.windows(2) {
                    line_prims.push(LinePrim::Segment(entity.id, w[0], w[1]));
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
                    line_prims.push(LinePrim::Segment(entity.id, a, b));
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
                if let Some(anc) = anchor {
                    let dx = anc.x - center.x;
                    let dy = anc.y - center.y;
                    let d = dx.hypot(dy);
                    if cfg.tangent && d > *r + 1e-6 {
                        let base_a = dy.atan2(dx);
                        let delta = (*r / d).clamp(-1.0, 1.0).acos();
                        for a in [base_a + delta, base_a - delta] {
                            consider(
                                Point2 {
                                    x: center.x + r * a.cos(),
                                    y: center.y + r * a.sin(),
                                },
                                SnapKind::Tangent,
                                2,
                                Some(entity.id),
                            );
                        }
                    }
                    if cfg.perpendicular && d > 1e-6 {
                        let ux = dx / d;
                        let uy = dy / d;
                        for sgn in [1.0, -1.0] {
                            consider(
                                Point2 {
                                    x: center.x + sgn * r * ux,
                                    y: center.y + sgn * r * uy,
                                },
                                SnapKind::Perpendicular,
                                2,
                                Some(entity.id),
                            );
                        }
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
                    let sweep = ccw_sweep_rad(*start_angle_rad, *end_angle_rad);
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
                if let Some(anc) = anchor {
                    let dx = anc.x - center.x;
                    let dy = anc.y - center.y;
                    let d = dx.hypot(dy);
                    if cfg.tangent && d > *r + 1e-6 {
                        let base_a = dy.atan2(dx);
                        let delta = (*r / d).clamp(-1.0, 1.0).acos();
                        for a in [base_a + delta, base_a - delta] {
                            if angle_on_arc(a, *start_angle_rad, *end_angle_rad) {
                                consider(
                                    Point2 {
                                        x: center.x + r * a.cos(),
                                        y: center.y + r * a.sin(),
                                    },
                                    SnapKind::Tangent,
                                    2,
                                    Some(entity.id),
                                );
                            }
                        }
                    }
                    if cfg.perpendicular && d > 1e-6 {
                        let base_a = dy.atan2(dx);
                        for a in [base_a, base_a + std::f64::consts::PI] {
                            if angle_on_arc(a, *start_angle_rad, *end_angle_rad) {
                                consider(
                                    Point2 {
                                        x: center.x + r * a.cos(),
                                        y: center.y + r * a.sin(),
                                    },
                                    SnapKind::Perpendicular,
                                    2,
                                    Some(entity.id),
                                );
                            }
                        }
                    }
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
                    line_prims.push(LinePrim::Segment(entity.id, *v, next));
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

    if cfg.perpendicular {
        if let Some(anc) = anchor {
            for &prim in &line_prims {
                if let Some((id, foot)) = foot_on_line_prim(anc, prim) {
                    consider(foot, SnapKind::Perpendicular, 2, Some(id));
                }
            }
        }
    }

    if cfg.intersection {
        for i in 0..line_prims.len() {
            for j in (i + 1)..line_prims.len() {
                if let Some((id, hit)) = intersect_line_prims(line_prims[i], line_prims[j]) {
                    consider(hit, SnapKind::Intersection, 1, Some(id));
                }
            }
        }
    }

    best_priority.map(|(_, _, c)| c)
}
