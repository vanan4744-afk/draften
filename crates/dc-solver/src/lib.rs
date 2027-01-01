//! Clean-room `f64` 2D geometric & dimensional sketch constraint solver.
//!
//! Uses damped Levenberg–Marquardt nonlinear least squares with centralized
//! tolerance `dc_math::tolerance::SKETCH_SOLVER_TOL`. Zero GPL/AGPL code.
//!
//! Explicitly distinguishes 4 solver states:
//! - `UnderConstrained { dof }`
//! - `FullyConstrained`
//! - `OverConstrained { redundant }` (satisfied, but Jacobian rank < equations)
//! - `Conflicting { max_residual, conflicting_constraints }` (final residual > `SKETCH_SOLVER_TOL`)

pub mod profile;
pub use profile::{
    detect_closed_loops, ClosedLoop, LoopWinding, SketchEntityId, SketchPrimitive2D,
};

use dc_math::tolerance::SKETCH_SOLVER_TOL;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub type SketchPointId = u32;
pub type CircleVarId = u32;
pub type ConstraintId = u32;

const MAX_LM_ITERATIONS: usize = 160;
const FINITE_DIFF_STEP: f64 = 1e-7;
const RANK_REL_TOL: f64 = 1e-9;

#[derive(Debug, Error)]
pub enum SolverError {
    #[error("unknown point variable id: {0}")]
    UnknownPoint(SketchPointId),
    #[error("unknown circle variable id: {0}")]
    UnknownCircle(CircleVarId),
    #[error("non-finite coordinate or dimension value")]
    NonFiniteValue,
    #[error("invalid negative or zero dimension: {0}")]
    InvalidDimension(f64),
    #[error("numerical instability detected in solver (NaN/Inf guarded)")]
    NumericalInstability,
}

/// 2D point variable solved in internal millimeters (`f64`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointVar {
    pub id: SketchPointId,
    pub x: f64,
    pub y: f64,
    pub fixed: bool,
}

/// 2D circle radius variable (center refers to a `PointVar`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CircleVar {
    pub id: CircleVarId,
    pub center: SketchPointId,
    pub radius_mm: f64,
    pub fixed_radius: bool,
}

/// Supported clean-room geometric & dimensional 2D constraints (Stage 3A).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Constraint2D {
    FixedPoint {
        id: ConstraintId,
        point: SketchPointId,
        x: f64,
        y: f64,
    },
    Coincident {
        id: ConstraintId,
        a: SketchPointId,
        b: SketchPointId,
    },
    Horizontal {
        id: ConstraintId,
        a: SketchPointId,
        b: SketchPointId,
    },
    Vertical {
        id: ConstraintId,
        a: SketchPointId,
        b: SketchPointId,
    },
    Distance {
        id: ConstraintId,
        a: SketchPointId,
        b: SketchPointId,
        length_mm: f64,
    },
    Parallel {
        id: ConstraintId,
        a1: SketchPointId,
        a2: SketchPointId,
        b1: SketchPointId,
        b2: SketchPointId,
    },
    Perpendicular {
        id: ConstraintId,
        a1: SketchPointId,
        a2: SketchPointId,
        b1: SketchPointId,
        b2: SketchPointId,
    },
    EqualLength {
        id: ConstraintId,
        a1: SketchPointId,
        a2: SketchPointId,
        b1: SketchPointId,
        b2: SketchPointId,
    },
    Radius {
        id: ConstraintId,
        circle: CircleVarId,
        radius_mm: f64,
    },
    Tangent {
        id: ConstraintId,
        line_a: SketchPointId,
        line_b: SketchPointId,
        circle: CircleVarId,
    },
    Concentric {
        id: ConstraintId,
        circle_a: CircleVarId,
        circle_b: CircleVarId,
    },
    Angle {
        id: ConstraintId,
        a1: SketchPointId,
        a2: SketchPointId,
        b1: SketchPointId,
        b2: SketchPointId,
        angle_rad: f64,
    },
    Midpoint {
        id: ConstraintId,
        mid: SketchPointId,
        a: SketchPointId,
        b: SketchPointId,
    },
}

impl Constraint2D {
    pub fn id(&self) -> ConstraintId {
        match self {
            Self::FixedPoint { id, .. }
            | Self::Coincident { id, .. }
            | Self::Horizontal { id, .. }
            | Self::Vertical { id, .. }
            | Self::Distance { id, .. }
            | Self::Parallel { id, .. }
            | Self::Perpendicular { id, .. }
            | Self::EqualLength { id, .. }
            | Self::Radius { id, .. }
            | Self::Tangent { id, .. }
            | Self::Concentric { id, .. }
            | Self::Angle { id, .. }
            | Self::Midpoint { id, .. } => *id,
        }
    }

    fn equation_count(&self) -> usize {
        match self {
            Self::FixedPoint { .. }
            | Self::Coincident { .. }
            | Self::Concentric { .. }
            | Self::Midpoint { .. } => 2,
            Self::Horizontal { .. }
            | Self::Vertical { .. }
            | Self::Distance { .. }
            | Self::Parallel { .. }
            | Self::Perpendicular { .. }
            | Self::EqualLength { .. }
            | Self::Radius { .. }
            | Self::Tangent { .. }
            | Self::Angle { .. } => 1,
        }
    }
}

/// Complete constraint-health status reported to UI and Document DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SolveStatus {
    UnderConstrained {
        dof: usize,
    },
    FullyConstrained,
    OverConstrained {
        redundant: usize,
    },
    Conflicting {
        max_residual: f64,
        conflicting_constraints: Vec<ConstraintId>,
    },
}

/// Result returned by [`SketchSystem2D::solve`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolveResult {
    pub status: SolveStatus,
    pub iterations: usize,
    pub max_residual: f64,
    pub variable_count: usize,
    pub equation_count: usize,
    pub rank: usize,
    pub dof: usize,
    pub points: BTreeMap<SketchPointId, (f64, f64)>,
    pub radii: BTreeMap<CircleVarId, f64>,
}

/// Parametric 2D sketch system holding points, circles, and constraints.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SketchSystem2D {
    pub points: BTreeMap<SketchPointId, PointVar>,
    pub circles: BTreeMap<CircleVarId, CircleVar>,
    pub constraints: Vec<Constraint2D>,
}

impl SketchSystem2D {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_point(
        &mut self,
        id: SketchPointId,
        x: f64,
        y: f64,
        fixed: bool,
    ) -> Result<(), SolverError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(SolverError::NonFiniteValue);
        }
        self.points.insert(id, PointVar { id, x, y, fixed });
        Ok(())
    }

    pub fn add_circle(
        &mut self,
        id: CircleVarId,
        center: SketchPointId,
        radius_mm: f64,
        fixed_radius: bool,
    ) -> Result<(), SolverError> {
        if !self.points.contains_key(&center) {
            return Err(SolverError::UnknownPoint(center));
        }
        if !radius_mm.is_finite() || radius_mm <= 0.0 {
            return Err(SolverError::InvalidDimension(radius_mm));
        }
        self.circles.insert(
            id,
            CircleVar {
                id,
                center,
                radius_mm,
                fixed_radius,
            },
        );
        Ok(())
    }

    pub fn add_constraint(&mut self, constraint: Constraint2D) -> Result<(), SolverError> {
        match &constraint {
            Constraint2D::FixedPoint { point, x, y, .. } => {
                if !self.points.contains_key(point) {
                    return Err(SolverError::UnknownPoint(*point));
                }
                if !x.is_finite() || !y.is_finite() {
                    return Err(SolverError::NonFiniteValue);
                }
            }
            Constraint2D::Coincident { a, b, .. }
            | Constraint2D::Horizontal { a, b, .. }
            | Constraint2D::Vertical { a, b, .. } => {
                self.ensure_point(*a)?;
                self.ensure_point(*b)?;
            }
            Constraint2D::Distance {
                a, b, length_mm, ..
            } => {
                self.ensure_point(*a)?;
                self.ensure_point(*b)?;
                if !length_mm.is_finite() || *length_mm < 0.0 {
                    return Err(SolverError::InvalidDimension(*length_mm));
                }
            }
            Constraint2D::Parallel { a1, a2, b1, b2, .. }
            | Constraint2D::Perpendicular { a1, a2, b1, b2, .. }
            | Constraint2D::EqualLength { a1, a2, b1, b2, .. } => {
                self.ensure_point(*a1)?;
                self.ensure_point(*a2)?;
                self.ensure_point(*b1)?;
                self.ensure_point(*b2)?;
            }
            Constraint2D::Radius {
                circle, radius_mm, ..
            } => {
                if !self.circles.contains_key(circle) {
                    return Err(SolverError::UnknownCircle(*circle));
                }
                if !radius_mm.is_finite() || *radius_mm <= 0.0 {
                    return Err(SolverError::InvalidDimension(*radius_mm));
                }
            }
            Constraint2D::Tangent {
                line_a,
                line_b,
                circle,
                ..
            } => {
                self.ensure_point(*line_a)?;
                self.ensure_point(*line_b)?;
                if !self.circles.contains_key(circle) {
                    return Err(SolverError::UnknownCircle(*circle));
                }
            }
            Constraint2D::Concentric {
                circle_a, circle_b, ..
            } => {
                if !self.circles.contains_key(circle_a) {
                    return Err(SolverError::UnknownCircle(*circle_a));
                }
                if !self.circles.contains_key(circle_b) {
                    return Err(SolverError::UnknownCircle(*circle_b));
                }
            }
            Constraint2D::Angle {
                a1,
                a2,
                b1,
                b2,
                angle_rad,
                ..
            } => {
                self.ensure_point(*a1)?;
                self.ensure_point(*a2)?;
                self.ensure_point(*b1)?;
                self.ensure_point(*b2)?;
                if !angle_rad.is_finite() {
                    return Err(SolverError::NonFiniteValue);
                }
            }
            Constraint2D::Midpoint { mid, a, b, .. } => {
                self.ensure_point(*mid)?;
                self.ensure_point(*a)?;
                self.ensure_point(*b)?;
            }
        }
        self.constraints.push(constraint);
        Ok(())
    }

    fn ensure_point(&self, id: SketchPointId) -> Result<(), SolverError> {
        if self.points.contains_key(&id) {
            Ok(())
        } else {
            Err(SolverError::UnknownPoint(id))
        }
    }

    /// Solve the constraint system via damped Levenberg–Marquardt (`f64`).
    pub fn solve(&mut self) -> Result<SolveResult, SolverError> {
        let mut pt_map: BTreeMap<SketchPointId, (Option<usize>, Option<usize>)> = BTreeMap::new();
        let mut cir_map: BTreeMap<CircleVarId, Option<usize>> = BTreeMap::new();
        let mut x_vec: Vec<f64> = Vec::new();

        for (id, pt) in &self.points {
            if pt.fixed {
                pt_map.insert(*id, (None, None));
            } else {
                let ix = x_vec.len();
                x_vec.push(pt.x);
                let iy = x_vec.len();
                x_vec.push(pt.y);
                pt_map.insert(*id, (Some(ix), Some(iy)));
            }
        }
        for (id, c) in &self.circles {
            if c.fixed_radius {
                cir_map.insert(*id, None);
            } else {
                let ir = x_vec.len();
                x_vec.push(c.radius_mm);
                cir_map.insert(*id, Some(ir));
            }
        }

        let n = x_vec.len();
        let m: usize = self.constraints.iter().map(|c| c.equation_count()).sum();
        let mut lambda = 1e-4_f64;
        let mut iterations = 0usize;

        let mut r = self.eval_residuals(&x_vec, &pt_map, &cir_map)?;
        let mut cost = dot(&r, &r) * 0.5;
        let mut max_res = max_abs(&r);

        if m > 0 && n > 0 && max_res > SKETCH_SOLVER_TOL {
            for iter in 1..=MAX_LM_ITERATIONS {
                iterations = iter;
                let j = self.numerical_jacobian(&x_vec, &r, &pt_map, &cir_map)?;
                let mut a = vec![0.0_f64; n * n];
                let mut g = vec![0.0_f64; n];

                // Build normal equations: A = J^T * J + lambda * diag(J^T*J + 1), g = -J^T * r
                for row in 0..m {
                    let jrow = &j[row * n..(row + 1) * n];
                    for col in 0..n {
                        let jrc = jrow[col];
                        if jrc == 0.0 {
                            continue;
                        }
                        g[col] -= jrc * r[row];
                        for col2 in 0..n {
                            a[col * n + col2] += jrc * jrow[col2];
                        }
                    }
                }
                for col in 0..n {
                    let diag = a[col * n + col].max(1.0);
                    a[col * n + col] += lambda * diag;
                }

                let Some(delta) = solve_linear_system(n, &a, &g) else {
                    lambda *= 10.0;
                    if lambda > 1e12 {
                        break;
                    }
                    continue;
                };

                let step_norm = max_abs(&delta);
                let mut cand = x_vec.clone();
                for i in 0..n {
                    cand[i] += delta[i];
                }
                // Keep circle radii strictly positive
                for ir in cir_map.values().flatten() {
                    if cand[*ir] <= SKETCH_SOLVER_TOL {
                        cand[*ir] = SKETCH_SOLVER_TOL * 10.0;
                    }
                }

                let cand_r = self.eval_residuals(&cand, &pt_map, &cir_map)?;
                let cand_cost = dot(&cand_r, &cand_r) * 0.5;
                if cand_cost.is_finite() && cand_cost < cost {
                    x_vec = cand;
                    r = cand_r;
                    cost = cand_cost;
                    max_res = max_abs(&r);
                    lambda = (lambda * 0.3).max(1e-12);
                    if max_res <= SKETCH_SOLVER_TOL {
                        break;
                    }
                } else {
                    lambda *= 5.0;
                    if lambda > 1e12 || step_norm < 1e-15 {
                        break;
                    }
                }
            }
        }

        // Write solved values back into the sketch model
        for (id, (ix, iy)) in &pt_map {
            if let Some(pt) = self.points.get_mut(id) {
                if let Some(idx) = ix {
                    pt.x = x_vec[*idx];
                }
                if let Some(idx) = iy {
                    pt.y = x_vec[*idx];
                }
            }
        }
        for (id, ir) in &cir_map {
            if let (Some(c), Some(idx)) = (self.circles.get_mut(id), ir) {
                c.radius_mm = x_vec[*idx];
            }
        }

        // Compute numerical Jacobian rank at solution for DOF / redundancy analysis
        let final_j = if m > 0 && n > 0 {
            self.numerical_jacobian(&x_vec, &r, &pt_map, &cir_map)?
        } else {
            Vec::new()
        };
        let rank = if m > 0 && n > 0 {
            matrix_rank(m, n, &final_j)
        } else {
            0
        };
        let dof = n.saturating_sub(rank);

        // Classify solver health — explicitly distinguish `Conflicting` when residual > SKETCH_SOLVER_TOL
        let status = if max_res > SKETCH_SOLVER_TOL {
            let mut conflicting = Vec::new();
            let mut offset = 0usize;
            for c in &self.constraints {
                let eqs = c.equation_count();
                let mut c_max = 0.0_f64;
                for k in 0..eqs {
                    if let Some(val) = r.get(offset + k) {
                        c_max = c_max.max(val.abs());
                    }
                }
                if c_max > SKETCH_SOLVER_TOL {
                    conflicting.push(c.id());
                }
                offset += eqs;
            }
            SolveStatus::Conflicting {
                max_residual: max_res,
                conflicting_constraints: conflicting,
            }
        } else if m > rank {
            SolveStatus::OverConstrained {
                redundant: m - rank,
            }
        } else if dof > 0 {
            SolveStatus::UnderConstrained { dof }
        } else {
            SolveStatus::FullyConstrained
        };

        Ok(SolveResult {
            status,
            iterations,
            max_residual: max_res,
            variable_count: n,
            equation_count: m,
            rank,
            dof,
            points: self.points.iter().map(|(k, p)| (*k, (p.x, p.y))).collect(),
            radii: self
                .circles
                .iter()
                .map(|(k, c)| (*k, c.radius_mm))
                .collect(),
        })
    }

    fn point_xy(
        &self,
        id: SketchPointId,
        x_vec: &[f64],
        pt_map: &BTreeMap<SketchPointId, (Option<usize>, Option<usize>)>,
    ) -> Result<(f64, f64), SolverError> {
        let pt = self.points.get(&id).ok_or(SolverError::UnknownPoint(id))?;
        let (ix, iy) = pt_map.get(&id).copied().unwrap_or((None, None));
        Ok((
            ix.map(|i| x_vec[i]).unwrap_or(pt.x),
            iy.map(|i| x_vec[i]).unwrap_or(pt.y),
        ))
    }

    fn eval_residuals(
        &self,
        x_vec: &[f64],
        pt_map: &BTreeMap<SketchPointId, (Option<usize>, Option<usize>)>,
        cir_map: &BTreeMap<CircleVarId, Option<usize>>,
    ) -> Result<Vec<f64>, SolverError> {
        let mut r = Vec::new();
        for c in &self.constraints {
            match c {
                Constraint2D::FixedPoint { point, x, y, .. } => {
                    let (px, py) = self.point_xy(*point, x_vec, pt_map)?;
                    r.push(px - x);
                    r.push(py - y);
                }
                Constraint2D::Coincident { a, b, .. } => {
                    let (ax, ay) = self.point_xy(*a, x_vec, pt_map)?;
                    let (bx, by) = self.point_xy(*b, x_vec, pt_map)?;
                    r.push(ax - bx);
                    r.push(ay - by);
                }
                Constraint2D::Horizontal { a, b, .. } => {
                    let (_, ay) = self.point_xy(*a, x_vec, pt_map)?;
                    let (_, by) = self.point_xy(*b, x_vec, pt_map)?;
                    r.push(ay - by);
                }
                Constraint2D::Vertical { a, b, .. } => {
                    let (ax, _) = self.point_xy(*a, x_vec, pt_map)?;
                    let (bx, _) = self.point_xy(*b, x_vec, pt_map)?;
                    r.push(ax - bx);
                }
                Constraint2D::Distance {
                    a, b, length_mm, ..
                } => {
                    let (ax, ay) = self.point_xy(*a, x_vec, pt_map)?;
                    let (bx, by) = self.point_xy(*b, x_vec, pt_map)?;
                    r.push((bx - ax).hypot(by - ay) - length_mm);
                }
                Constraint2D::Parallel { a1, a2, b1, b2, .. } => {
                    let (x1, y1) = self.point_xy(*a1, x_vec, pt_map)?;
                    let (x2, y2) = self.point_xy(*a2, x_vec, pt_map)?;
                    let (x3, y3) = self.point_xy(*b1, x_vec, pt_map)?;
                    let (x4, y4) = self.point_xy(*b2, x_vec, pt_map)?;
                    let ux = x2 - x1;
                    let uy = y2 - y1;
                    let vx = x4 - x3;
                    let vy = y4 - y3;
                    let denom = (ux.hypot(uy) * vx.hypot(vy)).max(1e-12);
                    r.push((ux * vy - uy * vx) / denom);
                }
                Constraint2D::Perpendicular { a1, a2, b1, b2, .. } => {
                    let (x1, y1) = self.point_xy(*a1, x_vec, pt_map)?;
                    let (x2, y2) = self.point_xy(*a2, x_vec, pt_map)?;
                    let (x3, y3) = self.point_xy(*b1, x_vec, pt_map)?;
                    let (x4, y4) = self.point_xy(*b2, x_vec, pt_map)?;
                    let ux = x2 - x1;
                    let uy = y2 - y1;
                    let vx = x4 - x3;
                    let vy = y4 - y3;
                    let denom = (ux.hypot(uy) * vx.hypot(vy)).max(1e-12);
                    r.push((ux * vx + uy * vy) / denom);
                }
                Constraint2D::EqualLength { a1, a2, b1, b2, .. } => {
                    let (x1, y1) = self.point_xy(*a1, x_vec, pt_map)?;
                    let (x2, y2) = self.point_xy(*a2, x_vec, pt_map)?;
                    let (x3, y3) = self.point_xy(*b1, x_vec, pt_map)?;
                    let (x4, y4) = self.point_xy(*b2, x_vec, pt_map)?;
                    r.push((x2 - x1).hypot(y2 - y1) - (x4 - x3).hypot(y4 - y3));
                }
                Constraint2D::Radius {
                    circle, radius_mm, ..
                } => {
                    let cv = self
                        .circles
                        .get(circle)
                        .ok_or(SolverError::UnknownCircle(*circle))?;
                    let cur = cir_map
                        .get(circle)
                        .and_then(|o| o.map(|i| x_vec[i]))
                        .unwrap_or(cv.radius_mm);
                    r.push(cur - radius_mm);
                }
                Constraint2D::Tangent {
                    line_a,
                    line_b,
                    circle,
                    ..
                } => {
                    let (x1, y1) = self.point_xy(*line_a, x_vec, pt_map)?;
                    let (x2, y2) = self.point_xy(*line_b, x_vec, pt_map)?;
                    let cv = self
                        .circles
                        .get(circle)
                        .ok_or(SolverError::UnknownCircle(*circle))?;
                    let (cx, cy) = self.point_xy(cv.center, x_vec, pt_map)?;
                    let rad = cir_map
                        .get(circle)
                        .and_then(|o| o.map(|i| x_vec[i]))
                        .unwrap_or(cv.radius_mm);
                    let dx = x2 - x1;
                    let dy = y2 - y1;
                    let len = dx.hypot(dy);
                    if len < 1e-12 {
                        r.push(0.0);
                    } else {
                        let signed_dist = (dx * (cy - y1) - dy * (cx - x1)) / len;
                        r.push(signed_dist.abs() - rad);
                    }
                }
                Constraint2D::Concentric {
                    circle_a, circle_b, ..
                } => {
                    let ca = self
                        .circles
                        .get(circle_a)
                        .ok_or(SolverError::UnknownCircle(*circle_a))?;
                    let cb = self
                        .circles
                        .get(circle_b)
                        .ok_or(SolverError::UnknownCircle(*circle_b))?;
                    let (ax, ay) = self.point_xy(ca.center, x_vec, pt_map)?;
                    let (bx, by) = self.point_xy(cb.center, x_vec, pt_map)?;
                    r.push(ax - bx);
                    r.push(ay - by);
                }
                Constraint2D::Angle {
                    a1,
                    a2,
                    b1,
                    b2,
                    angle_rad,
                    ..
                } => {
                    let (x1, y1) = self.point_xy(*a1, x_vec, pt_map)?;
                    let (x2, y2) = self.point_xy(*a2, x_vec, pt_map)?;
                    let (x3, y3) = self.point_xy(*b1, x_vec, pt_map)?;
                    let (x4, y4) = self.point_xy(*b2, x_vec, pt_map)?;
                    let ux = x2 - x1;
                    let uy = y2 - y1;
                    let vx = x4 - x3;
                    let vy = y4 - y3;
                    let denom = ux.hypot(uy) * vx.hypot(vy);
                    if denom < 1e-12 {
                        r.push(0.0);
                    } else {
                        let (sa, ca) = angle_rad.sin_cos();
                        let cross = (ux * vy - uy * vx) / denom;
                        let dot_p = (ux * vx + uy * vy) / denom;
                        // sin(theta)*cos(actual) - cos(theta)*sin(actual) = sin(theta - actual)
                        r.push(sa * dot_p - ca * cross);
                    }
                }
                Constraint2D::Midpoint { mid, a, b, .. } => {
                    let (mx, my) = self.point_xy(*mid, x_vec, pt_map)?;
                    let (ax, ay) = self.point_xy(*a, x_vec, pt_map)?;
                    let (bx, by) = self.point_xy(*b, x_vec, pt_map)?;
                    r.push(mx - 0.5 * (ax + bx));
                    r.push(my - 0.5 * (ay + by));
                }
            }
        }
        // Guard against any NaN/Inf propagating into LM normal equations
        for val in &mut r {
            if !val.is_finite() {
                return Err(SolverError::NumericalInstability);
            }
        }
        Ok(r)
    }

    fn numerical_jacobian(
        &self,
        x_vec: &[f64],
        base_r: &[f64],
        pt_map: &BTreeMap<SketchPointId, (Option<usize>, Option<usize>)>,
        cir_map: &BTreeMap<CircleVarId, Option<usize>>,
    ) -> Result<Vec<f64>, SolverError> {
        let m = base_r.len();
        let n = x_vec.len();
        let mut j = vec![0.0_f64; m * n];
        let mut perturbed = x_vec.to_vec();
        for col in 0..n {
            let h = FINITE_DIFF_STEP * (1.0 + x_vec[col].abs());
            perturbed[col] = x_vec[col] + h;
            let rp = self.eval_residuals(&perturbed, pt_map, cir_map)?;
            perturbed[col] = x_vec[col];
            for row in 0..m {
                let deriv = (rp[row] - base_r[row]) / h;
                j[row * n + col] = if deriv.is_finite() { deriv } else { 0.0 };
            }
        }
        Ok(j)
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0_f64, |acc, x| acc.max(x.abs()))
}

/// Gaussian elimination with partial pivoting for dense `n × n` linear system `Ax = b`.
fn solve_linear_system(n: usize, a_in: &[f64], b_in: &[f64]) -> Option<Vec<f64>> {
    let mut a = a_in.to_vec();
    let mut b = b_in.to_vec();

    for col in 0..n {
        let mut pivot_row = col;
        let mut pivot_abs = a[col * n + col].abs();
        for row in (col + 1)..n {
            let val = a[row * n + col].abs();
            if val > pivot_abs {
                pivot_abs = val;
                pivot_row = row;
            }
        }
        if pivot_abs < 1e-18 || !pivot_abs.is_finite() {
            return None;
        }
        if pivot_row != col {
            for k in col..n {
                a.swap(col * n + k, pivot_row * n + k);
            }
            b.swap(col, pivot_row);
        }
        let piv = a[col * n + col];
        for row in (col + 1)..n {
            let factor = a[row * n + col] / piv;
            a[row * n + col] = 0.0;
            for k in (col + 1)..n {
                a[row * n + k] -= factor * a[col * n + k];
            }
            b[row] -= factor * b[col];
        }
    }

    let mut x = vec![0.0_f64; n];
    for row in (0..n).rev() {
        let mut sum = b[row];
        for k in (row + 1)..n {
            sum -= a[row * n + k] * x[k];
        }
        let diag = a[row * n + row];
        if diag.abs() < 1e-18 || !diag.is_finite() {
            return None;
        }
        x[row] = sum / diag;
    }
    Some(x)
}

/// Numerical rank via Gaussian elimination with partial pivoting.
fn matrix_rank(m: usize, n: usize, mat_in: &[f64]) -> usize {
    let mut a = mat_in.to_vec();
    let scale = a.iter().fold(0.0_f64, |acc, v| acc.max(v.abs())).max(1.0);
    let tol = RANK_REL_TOL * scale;
    let mut rank = 0usize;

    for col in 0..n {
        if rank >= m {
            break;
        }
        let mut pivot_row = rank;
        let mut pivot_abs = a[rank * n + col].abs();
        for row in (rank + 1)..m {
            let v = a[row * n + col].abs();
            if v > pivot_abs {
                pivot_abs = v;
                pivot_row = row;
            }
        }
        if pivot_abs <= tol {
            continue;
        }
        if pivot_row != rank {
            for k in col..n {
                a.swap(rank * n + k, pivot_row * n + k);
            }
        }
        let piv = a[rank * n + col];
        for row in (rank + 1)..m {
            let factor = a[row * n + col] / piv;
            a[row * n + col] = 0.0;
            for k in (col + 1)..n {
                a[row * n + k] -= factor * a[rank * n + k];
            }
        }
        rank += 1;
    }
    rank
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangle_solves_fully_constrained_within_solver_tol(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?; // fixed origin
        sys.add_point(2, 82.0, 4.0, false)?;
        sys.add_point(3, 85.0, 45.0, false)?;
        sys.add_point(4, -3.0, 42.0, false)?;

        sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })?;
        sys.add_constraint(Constraint2D::Distance {
            id: 2,
            a: 1,
            b: 2,
            length_mm: 100.0,
        })?;
        sys.add_constraint(Constraint2D::Vertical { id: 3, a: 2, b: 3 })?;
        sys.add_constraint(Constraint2D::Distance {
            id: 4,
            a: 2,
            b: 3,
            length_mm: 50.0,
        })?;
        sys.add_constraint(Constraint2D::Horizontal { id: 5, a: 4, b: 3 })?;
        sys.add_constraint(Constraint2D::Vertical { id: 6, a: 1, b: 4 })?;

        let res = sys.solve()?;
        assert_eq!(res.status, SolveStatus::FullyConstrained);
        assert!(res.max_residual <= SKETCH_SOLVER_TOL);
        let p3 = res.points.get(&3).ok_or("missing p3")?;
        assert!((p3.0 - 100.0).abs() <= SKETCH_SOLVER_TOL);
        assert!((p3.1 - 50.0).abs() <= SKETCH_SOLVER_TOL);
        Ok(())
    }

    #[test]
    fn free_line_reports_under_constrained_with_exact_dof() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 12.0, 5.0, false)?;
        sys.add_constraint(Constraint2D::Distance {
            id: 1,
            a: 1,
            b: 2,
            length_mm: 20.0,
        })?;

        let res = sys.solve()?;
        assert_eq!(res.status, SolveStatus::UnderConstrained { dof: 1 });
        assert!(res.max_residual <= SKETCH_SOLVER_TOL);
        Ok(())
    }

    #[test]
    fn duplicate_consistent_constraint_reports_over_constrained(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 9.0, 1.0, false)?;
        sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })?;
        sys.add_constraint(Constraint2D::Distance {
            id: 2,
            a: 1,
            b: 2,
            length_mm: 10.0,
        })?;
        // Redundant but consistent distance = 10 mm
        sys.add_constraint(Constraint2D::Distance {
            id: 3,
            a: 1,
            b: 2,
            length_mm: 10.0,
        })?;

        let res = sys.solve()?;
        assert_eq!(res.status, SolveStatus::OverConstrained { redundant: 1 });
        assert!(res.max_residual <= SKETCH_SOLVER_TOL);
        Ok(())
    }

    #[test]
    fn conflicting_lengths_10mm_and_20mm_report_conflicting(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 15.0, 0.0, false)?;
        sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })?;
        sys.add_constraint(Constraint2D::Distance {
            id: 2,
            a: 1,
            b: 2,
            length_mm: 10.0,
        })?;
        sys.add_constraint(Constraint2D::Distance {
            id: 3,
            a: 1,
            b: 2,
            length_mm: 20.0,
        })?;

        let res = sys.solve()?;
        match res.status {
            SolveStatus::Conflicting {
                max_residual,
                conflicting_constraints,
            } => {
                assert!(max_residual > SKETCH_SOLVER_TOL);
                assert!(
                    max_residual >= 4.9,
                    "expected ~5 mm conflict, got {max_residual}"
                );
                assert!(conflicting_constraints.contains(&2));
                assert!(conflicting_constraints.contains(&3));
            }
            other => return Err(format!("expected Conflicting, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn circle_radius_parallel_perpendicular_and_equal_length_solve(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 25.0, 3.0, false)?;
        sys.add_point(3, 0.0, 0.0, true)?;
        sys.add_point(4, 2.0, 18.0, false)?;
        sys.add_circle(1, 1, 12.0, false)?;

        sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })?;
        sys.add_constraint(Constraint2D::Distance {
            id: 2,
            a: 1,
            b: 2,
            length_mm: 30.0,
        })?;
        sys.add_constraint(Constraint2D::Perpendicular {
            id: 3,
            a1: 1,
            a2: 2,
            b1: 3,
            b2: 4,
        })?;
        sys.add_constraint(Constraint2D::EqualLength {
            id: 4,
            a1: 1,
            a2: 2,
            b1: 3,
            b2: 4,
        })?;
        sys.add_constraint(Constraint2D::Radius {
            id: 5,
            circle: 1,
            radius_mm: 15.0,
        })?;

        let res = sys.solve()?;
        assert_eq!(res.status, SolveStatus::FullyConstrained);
        let p4 = res.points.get(&4).ok_or("missing p4")?;
        assert!(p4.0.abs() <= SKETCH_SOLVER_TOL);
        assert!((p4.1.abs() - 30.0).abs() <= SKETCH_SOLVER_TOL);
        let r1 = res.radii.get(&1).copied().ok_or("missing r1")?;
        assert!((r1 - 15.0).abs() <= SKETCH_SOLVER_TOL);
        Ok(())
    }

    #[test]
    fn tangent_line_to_circle_converges_from_far_guess() -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 50.0, 0.0, true)?; // horizontal baseline y = 0
        sys.add_point(3, 25.0, 38.0, false)?; // wild guess far from tangent
        sys.add_circle(1, 3, 12.0, true)?;

        sys.add_constraint(Constraint2D::Tangent {
            id: 1,
            line_a: 1,
            line_b: 2,
            circle: 1,
        })?;
        let res = sys.solve()?;
        assert!(
            res.max_residual <= SKETCH_SOLVER_TOL,
            "res={}",
            res.max_residual
        );
        let c = res.points.get(&3).ok_or("missing center")?;
        assert!((c.1.abs() - 12.0).abs() <= SKETCH_SOLVER_TOL);
        Ok(())
    }

    #[test]
    fn concentric_and_midpoint_solve_accurately() -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 40.0, 20.0, true)?;
        sys.add_point(3, 5.0, 45.0, false)?; // circle A center
        sys.add_point(4, 33.0, -9.0, false)?; // circle B center
        sys.add_circle(1, 3, 8.0, true)?;
        sys.add_circle(2, 4, 14.0, true)?;

        sys.add_constraint(Constraint2D::Midpoint {
            id: 1,
            mid: 3,
            a: 1,
            b: 2,
        })?;
        sys.add_constraint(Constraint2D::Concentric {
            id: 2,
            circle_a: 1,
            circle_b: 2,
        })?;

        let res = sys.solve()?;
        assert_eq!(res.status, SolveStatus::FullyConstrained);
        let a = res.points.get(&3).ok_or("missing p3")?;
        let b = res.points.get(&4).ok_or("missing p4")?;
        assert!((a.0 - 20.0).abs() <= SKETCH_SOLVER_TOL);
        assert!((a.1 - 10.0).abs() <= SKETCH_SOLVER_TOL);
        assert!((b.0 - 20.0).abs() <= SKETCH_SOLVER_TOL);
        assert!((b.1 - 10.0).abs() <= SKETCH_SOLVER_TOL);
        Ok(())
    }

    #[test]
    fn angle_constraint_converges_from_perturbed_guess() -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 0.0, 0.0, true)?;
        sys.add_point(2, 50.0, 0.0, true)?;
        sys.add_point(3, 42.0, 6.0, false)?; // perturbed guess near 8°, target 60°

        sys.add_constraint(Constraint2D::Distance {
            id: 1,
            a: 1,
            b: 3,
            length_mm: 50.0,
        })?;
        sys.add_constraint(Constraint2D::Angle {
            id: 2,
            a1: 1,
            a2: 2,
            b1: 1,
            b2: 3,
            angle_rad: std::f64::consts::FRAC_PI_3, // 60°
        })?;

        let res = sys.solve()?;
        assert_eq!(res.status, SolveStatus::FullyConstrained);
        let p3 = res.points.get(&3).ok_or("missing p3")?;
        let actual_deg = p3.1.atan2(p3.0).to_degrees();
        assert!((actual_deg - 60.0).abs() < 1e-4, "got {actual_deg}°");
        Ok(())
    }

    #[test]
    fn degenerate_zero_length_segment_never_produces_nan_or_inf(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut sys = SketchSystem2D::new();
        sys.add_point(1, 10.0, 10.0, true)?;
        sys.add_point(2, 10.0, 10.0, false)?; // coincident = zero-length!
        sys.add_point(3, 20.0, 10.0, true)?;
        sys.add_circle(1, 3, 5.0, true)?;
        sys.add_constraint(Constraint2D::Angle {
            id: 1,
            a1: 1,
            a2: 2,
            b1: 1,
            b2: 3,
            angle_rad: 0.7,
        })?;
        sys.add_constraint(Constraint2D::Tangent {
            id: 2,
            line_a: 1,
            line_b: 2,
            circle: 1,
        })?;
        let res = sys.solve()?;
        assert!(res.max_residual.is_finite());
        for (x, y) in res.points.values() {
            assert!(x.is_finite() && y.is_finite());
        }
        Ok(())
    }
}
