//! Centralized geometry tolerances for Draften.
//!
//! Mandatory invariant (`AGENTS.md` §4.3): ALL geometric tolerance constants
//! live exclusively in this module. Other crates MUST import from here rather
//! than defining local epsilons.

/// Linear coincidence tolerance in internal units (millimeters).
pub const LINEAR_EPS_MM: f64 = 1e-6;

/// Angular coincidence tolerance in radians.
pub const ANGULAR_EPS_RAD: f64 = 1e-9;

/// Vertex/segment merge tolerance during import cleanup or topology healing (mm).
pub const MERGE_TOL_MM: f64 = 1e-4;

/// Residual convergence threshold for 2D/3D sketch constraint solvers.
pub const SKETCH_SOLVER_TOL: f64 = 1e-8;

/// Degenerate area tolerance in square millimeters.
pub const AREA_EPS_MM2: f64 = 1e-9;

/// Plane classification epsilon for pure-Rust `f64` CSG polygon splitting (mm).
pub const CSG_PLANE_EPS_MM: f64 = 1e-5;

/// Default distance threshold (mm) before recentering the floating origin.
pub const FLOATING_ORIGIN_RECENTER_MM: f64 = 1_000_000.0;

/// Returns true when `|a - b| <= LINEAR_EPS_MM`.
#[inline]
pub fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= LINEAR_EPS_MM
}

/// Returns true when `|a - b| <= tol`.
#[inline]
pub fn approx_eq_tol(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

/// Returns true when two angles (radians) agree within `ANGULAR_EPS_RAD`.
#[inline]
pub fn approx_eq_angle(a_rad: f64, b_rad: f64) -> bool {
    (a_rad - b_rad).abs() <= ANGULAR_EPS_RAD
}

/// Returns true when `|v| <= LINEAR_EPS_MM`.
#[inline]
pub fn is_zero_linear(v: f64) -> bool {
    v.abs() <= LINEAR_EPS_MM
}
