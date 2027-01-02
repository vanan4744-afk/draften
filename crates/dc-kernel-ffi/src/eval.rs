//! Parametric Document DAG 3D solid evaluator and sketch profile sampler.
//!
//! Evaluates `SolidPrimitive`, `SketchFeature`, `ExtrudeFeature` (`Pad` & `Cut`),
//! `RevolveFeature`, `BooleanFeature` (`Union`, `Subtract`, `Intersect`), and
//! `EdgeModifyFeature` (`Fillet` & `Chamfer`) in topological order while dynamically
//! resolving `SketchPlane::PlanarFace` references through parent `TopoRef` history.

use crate::csg::{add3, dot3, plane_basis_from_normal, scale3, sub3};
use crate::{GeometryKernel, KernelError, ResolvedPlane, SolidData};
use dc_doc::{
    BooleanKind, DagNodeKind, ExtrudeOp, FeatureDag, FeatureNodeId, RevolveAxis, SketchData,
    SketchPlane,
};
use dc_math::tolerance::MERGE_TOL_MM;
use dc_solver::{detect_closed_loops, ClosedLoop, SketchPrimitive2D};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// Output of evaluating all 3D features in a [`FeatureDag`].
#[derive(Debug, Clone, Default)]
pub struct DagEvalOutput {
    /// Solid generated at each solid-producing feature node.
    pub solids: BTreeMap<FeatureNodeId, SolidData>,
    /// Input solid nodes consumed by downstream `Cut`, `Pad`-merge, `Boolean`, or `EdgeModify`.
    pub consumed: BTreeSet<FeatureNodeId>,
    /// Final visible top-level bodies in user DAG order.
    pub active_bodies: Vec<SolidData>,
    /// Resolved world-space plane basis for every `SketchFeature` node.
    pub sketch_planes: BTreeMap<FeatureNodeId, ResolvedPlane>,
}

/// Evaluate all parametric 3D nodes in `dag` using `kernel`, honoring `rollback_index` and `suppressed`.
pub fn evaluate_dag_solids(
    dag: &FeatureDag,
    kernel: &dyn GeometryKernel,
) -> Result<DagEvalOutput, KernelError> {
    let topo = dag.topo_order()?;
    let mut out = DagEvalOutput::default();
    let mut passthru: BTreeMap<FeatureNodeId, FeatureNodeId> = BTreeMap::new();

    let resolve_id = |mut id: FeatureNodeId, map: &BTreeMap<FeatureNodeId, FeatureNodeId>| {
        let mut guard = 0usize;
        while let Some(&next) = map.get(&id) {
            if next == id || guard > 64 {
                break;
            }
            id = next;
            guard += 1;
        }
        id
    };

    for node_id in topo {
        if dag.is_rolled_back(node_id) {
            continue;
        }
        let Some(node) = dag.nodes.get(&node_id) else {
            continue;
        };
        if node.suppressed {
            match &node.kind {
                DagNodeKind::ExtrudeFeature {
                    target_solid: Some(target),
                    ..
                } => {
                    passthru.insert(node_id, resolve_id(*target, &passthru));
                }
                DagNodeKind::EdgeModifyFeature { target_solid, .. } => {
                    passthru.insert(node_id, resolve_id(*target_solid, &passthru));
                }
                DagNodeKind::BooleanFeature { base_solid, .. } => {
                    passthru.insert(node_id, resolve_id(*base_solid, &passthru));
                }
                _ => {}
            }
            continue;
        }

        match &node.kind {
            DagNodeKind::Parameter { .. } | DagNodeKind::ReferenceFeature { .. } => {}
            DagNodeKind::SketchFeature { sketch } => {
                if let Ok(resolved) = resolve_sketch_plane(&sketch.plane, &out.solids) {
                    out.sketch_planes.insert(node_id, resolved);
                }
            }
            DagNodeKind::SolidPrimitive {
                primitive,
                origin_mm,
                color,
            } => {
                let solid = kernel.make_primitive(node_id, primitive, *origin_mm, *color, None)?;
                out.solids.insert(node_id, solid);
            }
            DagNodeKind::ExtrudeFeature {
                sketch_node,
                loop_index,
                depth_mm,
                op,
                target_solid,
                color,
            } => {
                if dag.is_rolled_back(*sketch_node)
                    || dag
                        .nodes
                        .get(sketch_node)
                        .map(|n| n.suppressed)
                        .unwrap_or(true)
                {
                    if let Some(target) = target_solid {
                        passthru.insert(node_id, resolve_id(*target, &passthru));
                    }
                    continue;
                }
                let (sketch, plane) = get_sketch_and_plane(dag, *sketch_node, &out)?;
                let (profile_2d, circle_hint) = sample_sketch_loop(sketch, *loop_index)?;

                match op {
                    ExtrudeOp::Pad => {
                        let pad = kernel.extrude_loop(
                            node_id,
                            &profile_2d,
                            circle_hint,
                            &plane,
                            *depth_mm,
                            *color,
                        )?;
                        if let Some(raw_target) = target_solid {
                            let eff_target = resolve_id(*raw_target, &passthru);
                            if let Some(base) = out.solids.get(&eff_target) {
                                let merged = kernel.boolean_op(
                                    node_id,
                                    BooleanKind::Union,
                                    base,
                                    &pad,
                                    *color,
                                )?;
                                out.consumed.insert(eff_target);
                                out.solids.insert(node_id, merged);
                            } else {
                                out.solids.insert(node_id, pad);
                            }
                        } else {
                            out.solids.insert(node_id, pad);
                        }
                    }
                    ExtrudeOp::Cut => {
                        let raw_target = target_solid.ok_or_else(|| {
                            KernelError::InvalidSolid("extrude cut requires target_solid".into())
                        })?;
                        let eff_target = resolve_id(raw_target, &passthru);
                        let Some(base) = out.solids.get(&eff_target) else {
                            continue;
                        };
                        let cut_plane = orient_cut_plane(&plane, *depth_mm, base, kernel)?;
                        let tool = kernel.extrude_loop(
                            node_id,
                            &profile_2d,
                            circle_hint,
                            &cut_plane,
                            *depth_mm + 0.05,
                            *color,
                        )?;
                        let cut_res = kernel.boolean_op(
                            node_id,
                            BooleanKind::Subtract,
                            base,
                            &tool,
                            base.color,
                        )?;
                        out.consumed.insert(eff_target);
                        out.solids.insert(node_id, cut_res);
                    }
                }
            }
            DagNodeKind::RevolveFeature {
                sketch_node,
                loop_index,
                axis,
                angle_rad,
                color,
            } => {
                if dag.is_rolled_back(*sketch_node)
                    || dag
                        .nodes
                        .get(sketch_node)
                        .map(|n| n.suppressed)
                        .unwrap_or(true)
                {
                    continue;
                }
                let (sketch, plane) = get_sketch_and_plane(dag, *sketch_node, &out)?;
                let (profile_2d, circle_hint) = sample_sketch_loop(sketch, *loop_index)?;
                let (axis_origin, axis_dir) = match axis {
                    RevolveAxis::SketchY => (plane.origin_mm, plane.v_axis),
                    RevolveAxis::SketchX => (plane.origin_mm, plane.u_axis),
                    RevolveAxis::Custom {
                        origin_mm,
                        direction,
                    } => ([origin_mm.x, origin_mm.y, origin_mm.z], *direction),
                };
                let rev = kernel.revolve_loop(
                    node_id,
                    &profile_2d,
                    circle_hint,
                    &plane,
                    axis_origin,
                    axis_dir,
                    *angle_rad,
                    *color,
                )?;
                out.solids.insert(node_id, rev);
            }
            DagNodeKind::BooleanFeature {
                kind,
                base_solid,
                tool_solid,
                color,
            } => {
                let eff_base = resolve_id(*base_solid, &passthru);
                let eff_tool = resolve_id(*tool_solid, &passthru);
                let Some(base) = out.solids.get(&eff_base) else {
                    continue;
                };
                let Some(tool) = out.solids.get(&eff_tool) else {
                    passthru.insert(node_id, eff_base);
                    continue;
                };
                let res = kernel.boolean_op(node_id, *kind, base, tool, *color)?;
                out.consumed.insert(eff_base);
                out.consumed.insert(eff_tool);
                out.solids.insert(node_id, res);
            }
            DagNodeKind::EdgeModifyFeature {
                target_solid,
                target_edges,
                spec,
                color,
            } => {
                let eff_target = resolve_id(*target_solid, &passthru);
                let Some(base) = out.solids.get(&eff_target) else {
                    continue;
                };
                let res = kernel.modify_edges(node_id, base, target_edges, spec, *color)?;
                out.consumed.insert(eff_target);
                out.solids.insert(node_id, res);
            }
        }
    }

    let limit = dag.rollback_index.unwrap_or(dag.order.len());
    for id in dag.order.iter().take(limit) {
        let is_vis = dag
            .nodes
            .get(id)
            .map(|n| n.visible && !n.suppressed)
            .unwrap_or(false);
        if is_vis && !out.consumed.contains(id) {
            if let Some(solid) = out.solids.get(id) {
                out.active_bodies.push(solid.clone());
            }
        }
    }

    Ok(out)
}

fn get_sketch_and_plane<'a>(
    dag: &'a FeatureDag,
    sketch_node: FeatureNodeId,
    out: &DagEvalOutput,
) -> Result<(&'a SketchData, ResolvedPlane), KernelError> {
    let sk_node = dag
        .nodes
        .get(&sketch_node)
        .ok_or(dc_doc::DagError::UnknownNode(sketch_node))?;
    let DagNodeKind::SketchFeature { sketch } = &sk_node.kind else {
        return Err(KernelError::InvalidSolid(
            "referenced sketch_node is not a SketchFeature".into(),
        ));
    };
    let plane = match out.sketch_planes.get(&sketch_node) {
        Some(p) => p.clone(),
        None => resolve_sketch_plane(&sketch.plane, &out.solids)?,
    };
    Ok((sketch, plane))
}

/// Resolve a [`SketchPlane`] into an orthonormal world-space [`ResolvedPlane`], tracking `TopoRef`
/// through `HistoryMapping` when mounted on a parent solid's `PlanarFace`.
pub fn resolve_sketch_plane(
    plane: &SketchPlane,
    solids: &BTreeMap<FeatureNodeId, SolidData>,
) -> Result<ResolvedPlane, KernelError> {
    match plane {
        SketchPlane::Xy => Ok(ResolvedPlane {
            origin_mm: [0.0, 0.0, 0.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            normal: [0.0, 0.0, 1.0],
        }),
        SketchPlane::Xz => Ok(ResolvedPlane {
            origin_mm: [0.0, 0.0, 0.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
            normal: [0.0, -1.0, 0.0],
        }),
        SketchPlane::Yz => Ok(ResolvedPlane {
            origin_mm: [0.0, 0.0, 0.0],
            u_axis: [0.0, 1.0, 0.0],
            v_axis: [0.0, 0.0, 1.0],
            normal: [1.0, 0.0, 0.0],
        }),
        SketchPlane::PlanarFace {
            target,
            origin_mm,
            normal,
        } => {
            let owner_id = FeatureNodeId(target.feature_id);
            if let Some(parent) = solids.get(&owner_id) {
                if let Some(found) = find_planar_face_on_solid(parent, target) {
                    return Ok(found);
                }
            }
            for solid in solids.values() {
                if let Some(found) = find_planar_face_on_solid(solid, target) {
                    return Ok(found);
                }
            }
            let (u, v, n) = plane_basis_from_normal(*normal)
                .ok_or_else(|| KernelError::InvalidSolid("planar face normal is zero".into()))?;
            Ok(ResolvedPlane {
                origin_mm: [origin_mm.x, origin_mm.y, origin_mm.z],
                u_axis: u,
                v_axis: v,
                normal: n,
            })
        }
    }
}

fn find_planar_face_on_solid(solid: &SolidData, target: &dc_doc::TopoRef) -> Option<ResolvedPlane> {
    let resolved = solid.history.resolve(target, &solid.topo_refs);
    for pf in &solid.planar_faces {
        let semantic_match = pf.topo_ref.feature_id == target.feature_id
            && pf.topo_ref.kind == target.kind
            && pf.topo_ref.role == target.role
            && pf.topo_ref.local_index == target.local_index;
        if &pf.topo_ref == target || semantic_match || resolved == Some(&pf.topo_ref) {
            return Some(ResolvedPlane {
                origin_mm: pf.origin_mm,
                u_axis: pf.u_axis,
                v_axis: pf.v_axis,
                normal: pf.normal,
            });
        }
    }
    None
}

/// Orient the cut prism start plane & normal so `ExtrudeOp::Cut` always cuts INTO `base`,
/// extending `0.05 mm` outside the entry surface while ending at exact `depth_mm` depth.
fn orient_cut_plane(
    plane: &ResolvedPlane,
    _depth_mm: f64,
    base: &SolidData,
    kernel: &dyn GeometryKernel,
) -> Result<ResolvedPlane, KernelError> {
    let props = kernel.mass_properties(base)?;
    let corners = [
        [props.bbox_min.x, props.bbox_min.y, props.bbox_min.z],
        [props.bbox_max.x, props.bbox_min.y, props.bbox_min.z],
        [props.bbox_min.x, props.bbox_max.y, props.bbox_min.z],
        [props.bbox_max.x, props.bbox_max.y, props.bbox_min.z],
        [props.bbox_min.x, props.bbox_min.y, props.bbox_max.z],
        [props.bbox_max.x, props.bbox_min.y, props.bbox_max.z],
        [props.bbox_min.x, props.bbox_max.y, props.bbox_max.z],
        [props.bbox_max.x, props.bbox_max.y, props.bbox_max.z],
    ];
    let mut d_min = f64::INFINITY;
    let mut d_max = f64::NEG_INFINITY;
    for c in corners {
        let d = dot3(sub3(c, plane.origin_mm), plane.normal);
        d_min = d_min.min(d);
        d_max = d_max.max(d);
    }

    // Default CAD convention: a PlanarFace outward normal points away from the solid, so the solid
    // lies on the `-normal` side (`-d_min >= d_max`), and we cut along `-normal`.
    // If the sketch sits on a datum plane below the solid (`d_max > -d_min`), cut along `+normal`.
    if d_max > -d_min + MERGE_TOL_MM {
        Ok(ResolvedPlane {
            origin_mm: sub3(plane.origin_mm, scale3(plane.normal, 0.05)),
            u_axis: plane.u_axis,
            v_axis: plane.v_axis,
            normal: plane.normal,
        })
    } else {
        // Flip v_axis & normal together so (u_axis × -v_axis = -normal) stays right-handed,
        // while keeping the exact 2D (u, v) coordinates of the sketch points!
        // Wait: point P = origin + x*u + y*v MUST stay at the exact same 3D world position!
        // So we keep `u_axis` and `v_axis` unchanged for 2D->3D point mapping in `build_extruded_csg`?
        // Careful! In `build_extruded_csg`, `to_3d(x, y)` uses `x * u_axis + y * v_axis` AND assumes
        // `u_axis × v_axis == normal`! If `normal` is negated without negating `u` or `v`, then
        // `u × v = -cut_normal`, which would invert cap/wall triangle normals!
        // Fix: let `extrude_loop` always compute `n_rh = u × v` or orient outward via signed volume,
        // OR pass `cut_dir = -plane.normal` cleanly by shifting `origin_mm = plane.origin_mm - depth_mm * plane.normal`
        // and extruding along `+plane.normal` by `depth_mm + 0.05`!!
        // LOOK AT THAT IDENTITY:
        // A prism from `origin - depth * n` extruded along `+n` by `depth + 0.05` spans the EXACT
        // interval `[origin - depth * n, origin + 0.05 * n]`, keeps `(u, v, +n)` 100% right-handed,
        // AND keeps `to_3d(x, y)` at exact `x * u + y * v`!
        Ok(ResolvedPlane {
            origin_mm: sub3(plane.origin_mm, scale3(plane.normal, _depth_mm)),
            u_axis: plane.u_axis,
            v_axis: plane.v_axis,
            normal: plane.normal,
        })
    }
}

/// Sampled 2D CCW polygon ring plus optional exact `(center_uv, radius_mm)` circle hint.
pub type SampledLoop2D = (Vec<(f64, f64)>, Option<([f64; 2], f64)>);

/// Sample loop `loop_index` of `sketch` into a 2D polygon ring (plus optional exact circle metadata).
pub fn sample_sketch_loop(
    sketch: &SketchData,
    loop_index: usize,
) -> Result<SampledLoop2D, KernelError> {
    let pt_map: BTreeMap<u32, (f64, f64)> =
        sketch.points.iter().map(|p| (p.id, (p.x, p.y))).collect();
    let computed: Vec<ClosedLoop>;
    let loops: &[ClosedLoop] = if !sketch.closed_loops.is_empty() {
        &sketch.closed_loops
    } else {
        computed = detect_closed_loops(&pt_map, &sketch.entities, MERGE_TOL_MM * 100.0);
        &computed
    };

    let lp = loops.get(loop_index).ok_or_else(|| {
        KernelError::InvalidSolid(format!(
            "sketch has {} closed loop(s); requested loop_index={loop_index}",
            loops.len()
        ))
    })?;

    if lp.is_circle {
        let seg_id = lp.segment_ids.first().copied().unwrap_or(0);
        let (center_id, radius_mm) = sketch
            .entities
            .iter()
            .find_map(|e| match e {
                SketchPrimitive2D::Circle {
                    id,
                    center,
                    radius_mm,
                    ..
                } if *id == seg_id => Some((*center, *radius_mm)),
                _ => None,
            })
            .ok_or_else(|| {
                KernelError::InvalidSolid("circle loop missing SketchPrimitive2D::Circle".into())
            })?;
        let &(cx, cy) = pt_map.get(&center_id).ok_or_else(|| {
            KernelError::InvalidSolid("circle center point missing from sketch".into())
        })?;
        let n = 96usize;
        let mut ring = Vec::with_capacity(n);
        for i in 0..n {
            let ang = TAU * (i as f64) / (n as f64);
            let (s, c) = ang.sin_cos();
            ring.push((cx + radius_mm * c, cy + radius_mm * s));
        }
        return Ok((ring, Some(([cx, cy], radius_mm))));
    }

    let m = lp.point_ids.len();
    if m < 3 {
        return Err(KernelError::InvalidSolid(
            "non-circular closed loop has fewer than 3 vertices".into(),
        ));
    }

    let mut pts = Vec::with_capacity(m * 2);
    for i in 0..m {
        let pid_a = lp.point_ids[i];
        let pid_b = lp.point_ids[(i + 1) % m];
        let &(ax, ay) = pt_map
            .get(&pid_a)
            .ok_or_else(|| KernelError::InvalidSolid("loop vertex missing".into()))?;
        let &(bx, by) = pt_map
            .get(&pid_b)
            .ok_or_else(|| KernelError::InvalidSolid("loop next vertex missing".into()))?;

        let seg_id = lp.segment_ids.get(i).copied();
        let arc_opt = seg_id.and_then(|sid| {
            sketch.entities.iter().find_map(|e| match e {
                SketchPrimitive2D::Arc {
                    id, center, a, b, ..
                } if *id == sid => Some((*center, *a, *b)),
                _ => None,
            })
        });

        if let Some((cid, arc_a, _arc_b)) = arc_opt {
            if let Some(&(cx, cy)) = pt_map.get(&cid) {
                let r = (ax - cx).hypot(ay - cy);
                if r > MERGE_TOL_MM {
                    let ang0 = (ay - cy).atan2(ax - cx);
                    let ang1 = (by - cy).atan2(bx - cx);
                    let forward = pid_a == arc_a;
                    let mut sweep = if forward { ang1 - ang0 } else { ang0 - ang1 };
                    while sweep <= 0.0 {
                        sweep += TAU;
                    }
                    while sweep > TAU {
                        sweep -= TAU;
                    }
                    let sub = ((sweep / TAU * 48.0).ceil() as usize).clamp(4, 32);
                    for s in 0..sub {
                        let t = (s as f64) / (sub as f64);
                        let ang = if forward {
                            ang0 + sweep * t
                        } else {
                            ang0 - sweep * t
                        };
                        pts.push((cx + r * ang.cos(), cy + r * ang.sin()));
                    }
                    continue;
                }
            }
        }
        pts.push((ax, ay));
    }

    Ok((add_or_clean_ring(pts), None))
}

fn add_or_clean_ring(pts: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let _ = add3([0.0; 3], [0.0; 3]);
    crate::csg::ensure_ccw_2d(&pts)
}
