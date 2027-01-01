//! Pure `f64` CAD modify operations (`offset`, `trim`, `extend`, `fillet`, `chamfer`).
//!
//! Invoked strictly inside `CommandBus::execute` so every result is undoable and audited.

use dc_doc::EntityKind;
use dc_math::{
    intersect_infinite_lines, intersect_segments, is_zero_linear, normalize_angle,
    offset_line_segment, signed_angle_between, Point2, LINEAR_EPS_MM,
};
use std::f64::consts::PI;
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum ModifyError {
    #[error("unsupported entity type for this operation")]
    UnsupportedEntity,
    #[error("entities are parallel or do not intersect")]
    NoIntersection,
    #[error("invalid offset distance: {0}")]
    InvalidDistance(f64),
    #[error("radius/distance too large for selected line lengths")]
    RadiusTooLarge,
}

/// Compute offset geometry for `Line2D`, `Circle2D`, or `Arc2D`.
pub fn compute_offset(
    kind: &EntityKind,
    distance_mm: f64,
    side_point: Point2,
) -> Result<EntityKind, ModifyError> {
    if !distance_mm.is_finite() || distance_mm <= LINEAR_EPS_MM {
        return Err(ModifyError::InvalidDistance(distance_mm));
    }
    match *kind {
        EntityKind::Line2D { start, end } => {
            let (ns, ne) = offset_line_segment(start, end, distance_mm, side_point)
                .ok_or(ModifyError::InvalidDistance(distance_mm))?;
            Ok(EntityKind::Line2D { start: ns, end: ne })
        }
        EntityKind::Circle2D { center, radius_mm } => {
            let d = center.distance_to(side_point);
            let next_r = if d >= radius_mm {
                radius_mm + distance_mm
            } else {
                radius_mm - distance_mm
            };
            if next_r <= LINEAR_EPS_MM {
                return Err(ModifyError::InvalidDistance(distance_mm));
            }
            Ok(EntityKind::Circle2D {
                center,
                radius_mm: next_r,
            })
        }
        EntityKind::Arc2D {
            center,
            radius_mm,
            start_angle_rad,
            end_angle_rad,
        } => {
            let d = center.distance_to(side_point);
            let next_r = if d >= radius_mm {
                radius_mm + distance_mm
            } else {
                radius_mm - distance_mm
            };
            if next_r <= LINEAR_EPS_MM {
                return Err(ModifyError::InvalidDistance(distance_mm));
            }
            Ok(EntityKind::Arc2D {
                center,
                radius_mm: next_r,
                start_angle_rad,
                end_angle_rad,
            })
        }
        _ => Err(ModifyError::UnsupportedEntity),
    }
}

/// Trim the portion of `target` line nearest `click_point` against `cutter` line segment.
pub fn compute_trim_line(
    target: &EntityKind,
    cutter: &EntityKind,
    click_point: Point2,
) -> Result<EntityKind, ModifyError> {
    let (EntityKind::Line2D { start: a1, end: a2 }, EntityKind::Line2D { start: b1, end: b2 }) =
        (target, cutter)
    else {
        return Err(ModifyError::UnsupportedEntity);
    };
    let hit = intersect_segments(*a1, *a2, *b1, *b2).ok_or(ModifyError::NoIntersection)?;
    let d_start = click_point.distance_to(*a1);
    let d_end = click_point.distance_to(*a2);
    let (ns, ne) = if d_start <= d_end {
        (hit, *a2)
    } else {
        (*a1, hit)
    };
    if is_zero_linear(ns.distance_to(ne)) {
        return Err(ModifyError::NoIntersection);
    }
    Ok(EntityKind::Line2D { start: ns, end: ne })
}

/// Extend the endpoint of `target` line nearest `click_point` until it meets `boundary` line.
pub fn compute_extend_line(
    target: &EntityKind,
    boundary: &EntityKind,
    click_point: Point2,
) -> Result<EntityKind, ModifyError> {
    let (EntityKind::Line2D { start: a1, end: a2 }, EntityKind::Line2D { start: b1, end: b2 }) =
        (target, boundary)
    else {
        return Err(ModifyError::UnsupportedEntity);
    };
    let (hit, ta, _tb) =
        intersect_infinite_lines(*a1, *a2, *b1, *b2).ok_or(ModifyError::NoIntersection)?;
    let d_start = click_point.distance_to(*a1);
    let d_end = click_point.distance_to(*a2);
    let (ns, ne) = if d_start <= d_end {
        if ta > 1.0 {
            return Err(ModifyError::NoIntersection);
        }
        (hit, *a2)
    } else {
        if ta < 0.0 {
            return Err(ModifyError::NoIntersection);
        }
        (*a1, hit)
    };
    if is_zero_linear(ns.distance_to(ne)) {
        return Err(ModifyError::NoIntersection);
    }
    Ok(EntityKind::Line2D { start: ns, end: ne })
}

/// Compute trimmed lines and tangent fillet arc (or sharp corner when `radius_mm == 0`).
pub fn compute_fillet_lines(
    line_a: &EntityKind,
    line_b: &EntityKind,
    radius_mm: f64,
) -> Result<(EntityKind, EntityKind, Option<EntityKind>), ModifyError> {
    let (EntityKind::Line2D { start: a1, end: a2 }, EntityKind::Line2D { start: b1, end: b2 }) =
        (line_a, line_b)
    else {
        return Err(ModifyError::UnsupportedEntity);
    };
    if !radius_mm.is_finite() || radius_mm < 0.0 {
        return Err(ModifyError::InvalidDistance(radius_mm));
    }

    let (corner, _, _) =
        intersect_infinite_lines(*a1, *a2, *b1, *b2).ok_or(ModifyError::NoIntersection)?;

    // Choose the farther endpoint of each line as the retained "far" end.
    let far_a = if corner.distance_to(*a1) >= corner.distance_to(*a2) {
        *a1
    } else {
        *a2
    };
    let far_b = if corner.distance_to(*b1) >= corner.distance_to(*b2) {
        *b1
    } else {
        *b2
    };
    let len_a = corner.distance_to(far_a);
    let len_b = corner.distance_to(far_b);
    if is_zero_linear(len_a) || is_zero_linear(len_b) {
        return Err(ModifyError::NoIntersection);
    }

    if radius_mm <= LINEAR_EPS_MM {
        return Ok((
            EntityKind::Line2D {
                start: far_a,
                end: corner,
            },
            EntityKind::Line2D {
                start: far_b,
                end: corner,
            },
            None,
        ));
    }

    let ua_x = (far_a.x - corner.x) / len_a;
    let ua_y = (far_a.y - corner.y) / len_a;
    let ub_x = (far_b.x - corner.x) / len_b;
    let ub_y = (far_b.y - corner.y) / len_b;

    let theta = signed_angle_between(ua_x, ua_y, ub_x, ub_y).abs();
    if theta <= LINEAR_EPS_MM || (PI - theta).abs() <= LINEAR_EPS_MM {
        return Err(ModifyError::NoIntersection);
    }

    let half = 0.5 * theta;
    let tangent_dist = radius_mm / half.tan();
    if tangent_dist >= len_a - LINEAR_EPS_MM || tangent_dist >= len_b - LINEAR_EPS_MM {
        return Err(ModifyError::RadiusTooLarge);
    }

    let ta = Point2 {
        x: corner.x + ua_x * tangent_dist,
        y: corner.y + ua_y * tangent_dist,
    };
    let tb = Point2 {
        x: corner.x + ub_x * tangent_dist,
        y: corner.y + ub_y * tangent_dist,
    };

    let bis_x = ua_x + ub_x;
    let bis_y = ua_y + ub_y;
    let bis_len = bis_x.hypot(bis_y);
    if is_zero_linear(bis_len) {
        return Err(ModifyError::NoIntersection);
    }
    let center_dist = radius_mm / half.sin();
    let center = Point2 {
        x: corner.x + (bis_x / bis_len) * center_dist,
        y: corner.y + (bis_y / bis_len) * center_dist,
    };

    let ang_a = normalize_angle((ta.y - center.y).atan2(ta.x - center.x));
    let ang_b = normalize_angle((tb.y - center.y).atan2(tb.x - center.x));
    // Pick the shorter CCW sweep (< PI) for the fillet arc.
    let sweep_ab = (ang_b - ang_a).rem_euclid(std::f64::consts::TAU);
    let (start_angle_rad, end_angle_rad) = if sweep_ab <= PI {
        (ang_a, ang_b)
    } else {
        (ang_b, ang_a)
    };

    Ok((
        EntityKind::Line2D {
            start: far_a,
            end: ta,
        },
        EntityKind::Line2D {
            start: far_b,
            end: tb,
        },
        Some(EntityKind::Arc2D {
            center,
            radius_mm,
            start_angle_rad,
            end_angle_rad,
        }),
    ))
}

/// Compute trimmed lines and bevel segment for chamfering two intersecting lines.
pub fn compute_chamfer_lines(
    line_a: &EntityKind,
    line_b: &EntityKind,
    dist_a_mm: f64,
    dist_b_mm: f64,
) -> Result<(EntityKind, EntityKind, EntityKind), ModifyError> {
    let (EntityKind::Line2D { start: a1, end: a2 }, EntityKind::Line2D { start: b1, end: b2 }) =
        (line_a, line_b)
    else {
        return Err(ModifyError::UnsupportedEntity);
    };
    if !dist_a_mm.is_finite()
        || !dist_b_mm.is_finite()
        || dist_a_mm <= LINEAR_EPS_MM
        || dist_b_mm <= LINEAR_EPS_MM
    {
        return Err(ModifyError::InvalidDistance(dist_a_mm.min(dist_b_mm)));
    }

    let (corner, _, _) =
        intersect_infinite_lines(*a1, *a2, *b1, *b2).ok_or(ModifyError::NoIntersection)?;

    let far_a = if corner.distance_to(*a1) >= corner.distance_to(*a2) {
        *a1
    } else {
        *a2
    };
    let far_b = if corner.distance_to(*b1) >= corner.distance_to(*b2) {
        *b1
    } else {
        *b2
    };
    let len_a = corner.distance_to(far_a);
    let len_b = corner.distance_to(far_b);
    if dist_a_mm >= len_a - LINEAR_EPS_MM || dist_b_mm >= len_b - LINEAR_EPS_MM {
        return Err(ModifyError::RadiusTooLarge);
    }

    let ca = Point2 {
        x: corner.x + ((far_a.x - corner.x) / len_a) * dist_a_mm,
        y: corner.y + ((far_a.y - corner.y) / len_a) * dist_a_mm,
    };
    let cb = Point2 {
        x: corner.x + ((far_b.x - corner.x) / len_b) * dist_b_mm,
        y: corner.y + ((far_b.y - corner.y) / len_b) * dist_b_mm,
    };
    Ok((
        EntityKind::Line2D {
            start: far_a,
            end: ca,
        },
        EntityKind::Line2D {
            start: far_b,
            end: cb,
        },
        EntityKind::Line2D { start: ca, end: cb },
    ))
}
