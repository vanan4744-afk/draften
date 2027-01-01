//! Pure `f64` 2D computational geometry helpers for Draften Stage 2A.
//!
//! Covers rigid transforms, line/circle intersections, offsets, fillet/chamfer
//! math, regular polygons, Catmull-Rom cubic splines, and ortho/polar tracking.
//! All tolerances come exclusively from `crate::tolerance`.

use crate::tolerance::{is_zero_linear, ANGULAR_EPS_RAD, LINEAR_EPS_MM};
use crate::vec::{Point2, Vec2};
use std::f64::consts::{FRAC_PI_4, PI, TAU};

/// Translate a 2D point by `(dx, dy)` mm.
#[inline]
pub fn translate_point(p: Point2, dx: f64, dy: f64) -> Point2 {
    Point2 {
        x: p.x + dx,
        y: p.y + dy,
    }
}

/// Rotate a 2D point around `pivot` by `angle_rad` (CCW positive).
#[inline]
pub fn rotate_point(p: Point2, pivot: Point2, angle_rad: f64) -> Point2 {
    let (s, c) = angle_rad.sin_cos();
    let rx = p.x - pivot.x;
    let ry = p.y - pivot.y;
    Point2 {
        x: pivot.x + rx * c - ry * s,
        y: pivot.y + rx * s + ry * c,
    }
}

/// Scale a 2D point uniformly relative to `pivot`.
#[inline]
pub fn scale_point(p: Point2, pivot: Point2, factor: f64) -> Point2 {
    Point2 {
        x: pivot.x + (p.x - pivot.x) * factor,
        y: pivot.y + (p.y - pivot.y) * factor,
    }
}

/// Mirror a 2D point across the infinite line passing through `a` and `b`.
/// Returns `None` if `a` and `b` coincide within linear tolerance.
pub fn mirror_point(p: Point2, a: Point2, b: Point2) -> Option<Point2> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= LINEAR_EPS_MM * LINEAR_EPS_MM {
        return None;
    }
    let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq;
    let foot_x = a.x + t * dx;
    let foot_y = a.y + t * dy;
    Some(Point2 {
        x: 2.0 * foot_x - p.x,
        y: 2.0 * foot_y - p.y,
    })
}

/// Closest point on segment `[a, b]` to `p`.
pub fn closest_point_on_segment(p: Point2, a: Point2, b: Point2) -> Point2 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= LINEAR_EPS_MM * LINEAR_EPS_MM {
        return a;
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    Point2 {
        x: a.x + t * dx,
        y: a.y + t * dy,
    }
}

/// Closest point on a circle perimeter to `p`.
pub fn closest_point_on_circle(p: Point2, center: Point2, radius_mm: f64) -> Point2 {
    let dx = p.x - center.x;
    let dy = p.y - center.y;
    let dist = dx.hypot(dy);
    if is_zero_linear(dist) {
        return Point2 {
            x: center.x + radius_mm,
            y: center.y,
        };
    }
    Point2 {
        x: center.x + (dx / dist) * radius_mm,
        y: center.y + (dy / dist) * radius_mm,
    }
}

/// Intersect two infinite lines `(a1, a2)` and `(b1, b2)`.
/// Returns `(point, t_a, t_b)` where `point = a1 + t_a*(a2-a1) = b1 + t_b*(b2-b1)`.
pub fn intersect_infinite_lines(
    a1: Point2,
    a2: Point2,
    b1: Point2,
    b2: Point2,
) -> Option<(Point2, f64, f64)> {
    let da = Vec2 {
        x: a2.x - a1.x,
        y: a2.y - a1.y,
    };
    let db = Vec2 {
        x: b2.x - b1.x,
        y: b2.y - b1.y,
    };
    let denom = da.cross(db);
    if denom.abs() <= ANGULAR_EPS_RAD * da.length().max(1.0) * db.length().max(1.0) {
        return None;
    }
    let ab = Vec2 {
        x: b1.x - a1.x,
        y: b1.y - a1.y,
    };
    let t_a = ab.cross(db) / denom;
    let t_b = ab.cross(da) / denom;
    Some((
        Point2 {
            x: a1.x + t_a * da.x,
            y: a1.y + t_a * da.y,
        },
        t_a,
        t_b,
    ))
}

/// Intersect two closed line segments `[a1, a2]` and `[b1, b2]`.
pub fn intersect_segments(a1: Point2, a2: Point2, b1: Point2, b2: Point2) -> Option<Point2> {
    let (pt, ta, tb) = intersect_infinite_lines(a1, a2, b1, b2)?;
    let eps = LINEAR_EPS_MM;
    if (-eps..=1.0 + eps).contains(&ta) && (-eps..=1.0 + eps).contains(&tb) {
        Some(pt)
    } else {
        None
    }
}

/// Offset a line segment `(a, b)` perpendicularly by `distance_mm` toward `side_point`.
pub fn offset_line_segment(
    a: Point2,
    b: Point2,
    distance_mm: f64,
    side_point: Point2,
) -> Option<(Point2, Point2)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if is_zero_linear(len) || distance_mm <= LINEAR_EPS_MM {
        return None;
    }
    // Left-hand unit normal
    let nx = -dy / len;
    let ny = dx / len;
    let side_dot = (side_point.x - a.x) * nx + (side_point.y - a.y) * ny;
    let sign = if side_dot >= 0.0 { 1.0 } else { -1.0 };
    let ox = nx * distance_mm * sign;
    let oy = ny * distance_mm * sign;
    Some((
        Point2 {
            x: a.x + ox,
            y: a.y + oy,
        },
        Point2 {
            x: b.x + ox,
            y: b.y + oy,
        },
    ))
}

/// Normalize an angle into `[0, TAU)`.
#[inline]
pub fn normalize_angle(rad: f64) -> f64 {
    let m = rad.rem_euclid(TAU);
    if (m - TAU).abs() <= ANGULAR_EPS_RAD {
        0.0
    } else {
        m
    }
}

/// Compute CCW sweep angle from `start_rad` to `end_rad` in `(0, TAU]`.
#[inline]
pub fn ccw_sweep_rad(start_rad: f64, end_rad: f64) -> f64 {
    let s = normalize_angle(start_rad);
    let e = normalize_angle(end_rad);
    let diff = (e - s).rem_euclid(TAU);
    if diff <= ANGULAR_EPS_RAD {
        TAU
    } else {
        diff
    }
}

/// Compute vertices of a regular N-gon centered at `center`.
pub fn regular_polygon_vertices(
    center: Point2,
    radius_mm: f64,
    sides: u32,
    rotation_rad: f64,
) -> Vec<Point2> {
    let n = sides.max(3) as usize;
    let mut verts = Vec::with_capacity(n);
    for i in 0..n {
        let ang = rotation_rad + (i as f64) * TAU / (n as f64);
        verts.push(Point2 {
            x: center.x + radius_mm * ang.cos(),
            y: center.y + radius_mm * ang.sin(),
        });
    }
    verts
}

/// Evaluate a smooth cubic Catmull-Rom spline passing through `control_points`.
pub fn sample_catmull_rom_spline(
    control_points: &[Point2],
    closed: bool,
    samples_per_segment: usize,
) -> Vec<Point2> {
    let n = control_points.len();
    if n < 2 {
        return control_points.to_vec();
    }
    if n == 2 {
        return control_points.to_vec();
    }
    let steps = samples_per_segment.max(6);
    let seg_count = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(seg_count * steps + 1);

    let pt_at = |idx: isize| -> Point2 {
        if closed {
            let m = idx.rem_euclid(n as isize) as usize;
            control_points[m]
        } else if idx < 0 {
            control_points[0]
        } else if idx >= n as isize {
            control_points[n - 1]
        } else {
            control_points[idx as usize]
        }
    };

    for i in 0..seg_count {
        let p0 = pt_at(i as isize - 1);
        let p1 = pt_at(i as isize);
        let p2 = pt_at(i as isize + 1);
        let p3 = pt_at(i as isize + 2);

        for s in 0..steps {
            let t = (s as f64) / (steps as f64);
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1.x)
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Point2 { x, y });
        }
    }
    if closed {
        out.push(control_points[0]);
    } else {
        out.push(control_points[n - 1]);
    }
    out
}

/// Apply orthogonal constraint (`F8`): locks `target` to horizontal or vertical from `anchor`.
pub fn constrain_ortho(anchor: Point2, target: Point2) -> Point2 {
    if (target.x - anchor.x).abs() >= (target.y - anchor.y).abs() {
        Point2 {
            x: target.x,
            y: anchor.y,
        }
    } else {
        Point2 {
            x: anchor.x,
            y: target.y,
        }
    }
}

/// Apply polar angle tracking (`F10`): snaps direction vector to nearest multiple of `step_rad`
/// (default 45° / `FRAC_PI_4`) when within `tolerance_rad`.
pub fn constrain_polar(
    anchor: Point2,
    target: Point2,
    step_rad: f64,
    tolerance_rad: f64,
) -> Point2 {
    let dx = target.x - anchor.x;
    let dy = target.y - anchor.y;
    let len = dx.hypot(dy);
    if is_zero_linear(len) {
        return target;
    }
    let step = if step_rad > ANGULAR_EPS_RAD {
        step_rad
    } else {
        FRAC_PI_4
    };
    let ang = dy.atan2(dx);
    let snapped_idx = (ang / step).round();
    let snapped = snapped_idx * step;
    let diff = (ang - snapped).abs();
    let wrapped_diff = diff.min((TAU - diff).abs());
    if wrapped_diff <= tolerance_rad {
        Point2 {
            x: anchor.x + len * snapped.cos(),
            y: anchor.y + len * snapped.sin(),
        }
    } else {
        target
    }
}

/// Signed angle between two unit vectors `(u, v)` in `[-PI, PI]`.
pub fn signed_angle_between(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dot = (ax * bx + ay * by).clamp(-1.0, 1.0);
    let cross = ax * by - ay * bx;
    cross.atan2(dot).clamp(-PI, PI)
}
