//! Parametric 2D Sketch model stored inside `FeatureDag` (`AGENTS.md` §4.8, §4.10).
//!
//! Reuses `dc-solver` types directly so there is zero schema drift between
//! persisted `.drf` sketches, live solver previews, and Stage 3C `Extrude`/`Revolve`.

use crate::topo_ref::TopoRef;
use dc_math::tolerance::MERGE_TOL_MM;
use dc_math::Point3;
use dc_solver::{
    detect_closed_loops, CircleVar, ClosedLoop, Constraint2D, PointVar, SketchEntityId,
    SketchPrimitive2D, SketchSystem2D, SolveResult, SolveStatus, SolverError,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Reference plane supporting a parametric 2D sketch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "plane_type", rename_all = "snake_case")]
pub enum SketchPlane {
    #[default]
    Xy,
    Xz,
    Yz,
    PlanarFace {
        target: TopoRef,
        #[serde(default)]
        origin_mm: Point3,
        #[serde(default = "default_z_normal")]
        normal: [f64; 3],
    },
}

fn default_z_normal() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

impl SketchPlane {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Xy => "XY",
            Self::Xz => "XZ",
            Self::Yz => "YZ",
            Self::PlanarFace { .. } => "Face",
        }
    }
}

/// Complete persisted parametric sketch stored on a `FeatureDag` node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SketchData {
    #[serde(default)]
    pub plane: SketchPlane,
    #[serde(default)]
    pub points: Vec<PointVar>,
    #[serde(default)]
    pub circles: Vec<CircleVar>,
    #[serde(default)]
    pub entities: Vec<SketchPrimitive2D>,
    #[serde(default)]
    pub constraints: Vec<Constraint2D>,
    #[serde(default)]
    pub last_status: Option<SolveStatus>,
    #[serde(default)]
    pub closed_loops: Vec<ClosedLoop>,
}

/// Detailed live solve report returned by [`SketchData::solve_and_update`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SketchSolveReport {
    pub sketch: SketchData,
    pub result: SolveResult,
    pub closed_loops: Vec<ClosedLoop>,
}

impl SketchData {
    /// Solve all constraints in `f64`, write converged coordinates back onto `self`,
    /// update `last_status`, and run the closed-loop profile detector.
    pub fn solve_and_update(&mut self) -> Result<SketchSolveReport, SolverError> {
        let mut sys = SketchSystem2D::new();
        for p in &self.points {
            sys.add_point(p.id, p.x, p.y, p.fixed)?;
        }
        for c in &self.circles {
            sys.add_circle(c.id, c.center, c.radius_mm, c.fixed_radius)?;
        }
        for con in &self.constraints {
            sys.add_constraint(con.clone())?;
        }
        let result = sys.solve()?;

        for p in &mut self.points {
            if let Some(&(nx, ny)) = result.points.get(&p.id) {
                p.x = nx;
                p.y = ny;
            }
        }
        for c in &mut self.circles {
            if let Some(&nr) = result.radii.get(&c.id) {
                c.radius_mm = nr;
            }
        }
        for ent in &mut self.entities {
            match ent {
                SketchPrimitive2D::Circle {
                    circle_var,
                    radius_mm,
                    ..
                }
                | SketchPrimitive2D::Arc {
                    circle_var,
                    radius_mm,
                    ..
                } => {
                    if let Some(&nr) = result.radii.get(circle_var) {
                        *radius_mm = nr;
                    }
                }
                SketchPrimitive2D::Line { .. } => {}
            }
        }

        let pt_map: BTreeMap<u32, (f64, f64)> =
            self.points.iter().map(|p| (p.id, (p.x, p.y))).collect();
        let loops = detect_closed_loops(&pt_map, &self.entities, MERGE_TOL_MM * 100.0);
        self.last_status = Some(result.status.clone());
        self.closed_loops = loops.clone();

        Ok(SketchSolveReport {
            sketch: self.clone(),
            result,
            closed_loops: loops,
        })
    }

    /// Return the next free entity ID inside this sketch.
    pub fn next_entity_id(&self) -> SketchEntityId {
        self.entities
            .iter()
            .map(|e| match e {
                SketchPrimitive2D::Line { id, .. }
                | SketchPrimitive2D::Circle { id, .. }
                | SketchPrimitive2D::Arc { id, .. } => *id,
            })
            .max()
            .unwrap_or(0)
            + 1
    }
}
