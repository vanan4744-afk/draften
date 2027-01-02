//! Pure-Rust `f64` [`AnalyticalKernel`] generating closed, outward-CCW 2-manifold
//! meshes with persistent `TopoRef` face/edge IDs and `HistoryMapping` transitions.

use crate::csg::{
    apply_edge_modify_csg, build_extruded_csg, build_revolved_csg, csg_boolean, csg_solid_to_mesh,
    extract_sharp_convex_edges, mesh_to_csg_solid, CsgSolid, PlanarFaceDef, SolidEdgeDef,
};
use crate::{
    Fnv64, GeometryKernel, KernelError, MassProperties, ResolvedPlane, SolidData, SolidMesh,
    SolidRecipe,
};
use dc_doc::{
    BooleanKind, EdgeModifySpec, FeatureNodeId, HistoryMapping, HistoryTransition, PrimitiveSpec,
    TopoKind, TopoRef, TopoRole,
};
use dc_math::tolerance::MERGE_TOL_MM;
use dc_math::Point3;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::f64::consts::TAU;

/// Default zero-OCCT kernel backend used in unit tests, CI, and Android fallback.
#[derive(Debug, Default)]
pub struct AnalyticalKernel;

impl AnalyticalKernel {
    pub fn new() -> Self {
        Self
    }

    pub(crate) fn csg_for_solid(&self, solid: &SolidData) -> Result<CsgSolid, KernelError> {
        if let Some(csg) = &solid.csg_cache {
            return Ok(csg.clone());
        }
        if let PrimitiveSpec::Box {
            width_mm,
            depth_mm,
            height_mm,
        } = solid.spec
        {
            return Ok(build_box_csg(
                solid.feature_id,
                solid.origin_mm,
                width_mm,
                depth_mm,
                height_mm,
            ));
        }
        let mesh = self.tessellate(solid, 0.1)?;
        Ok(mesh_to_csg_solid(&mesh, solid.feature_id))
    }
}

fn dummy_primitive() -> PrimitiveSpec {
    PrimitiveSpec::Box {
        width_mm: 1.0,
        depth_mm: 1.0,
        height_mm: 1.0,
    }
}

fn zero_origin() -> Point3 {
    Point3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    }
}

impl GeometryKernel for AnalyticalKernel {
    fn backend_name(&self) -> &'static str {
        "analytical-f64"
    }

    fn make_primitive(
        &self,
        feature_id: FeatureNodeId,
        spec: &PrimitiveSpec,
        origin_mm: Point3,
        color: [u8; 4],
        previous_refs: Option<&[TopoRef]>,
    ) -> Result<SolidData, KernelError> {
        spec.validate()?;
        let topo_refs = build_primitive_topo_refs(feature_id, spec);
        let planar_faces = build_primitive_planar_faces(feature_id, spec, origin_mm);
        let (sharp_edges, csg_cache) = match *spec {
            PrimitiveSpec::Box {
                width_mm,
                depth_mm,
                height_mm,
            } => {
                let csg = build_box_csg(feature_id, origin_mm, width_mm, depth_mm, height_mm);
                let edges = extract_sharp_convex_edges(&csg, feature_id);
                (edges, Some(csg))
            }
            _ => (Vec::new(), None),
        };

        let mut all_refs = topo_refs;
        for e in &sharp_edges {
            all_refs.push(e.topo_ref.clone());
        }

        let mut history = HistoryMapping::new();
        if let Some(prev) = previous_refs {
            for old_ref in prev {
                if let Some(matching) = all_refs.iter().find(|n| {
                    n.feature_id == old_ref.feature_id
                        && n.kind == old_ref.kind
                        && n.role == old_ref.role
                        && n.local_index == old_ref.local_index
                }) {
                    history.record(
                        old_ref.clone(),
                        HistoryTransition::Modified,
                        vec![matching.clone()],
                    );
                } else {
                    history.record(old_ref.clone(), HistoryTransition::Deleted, Vec::new());
                }
            }
        }

        Ok(SolidData {
            feature_id,
            spec: spec.clone(),
            recipe: SolidRecipe::Primitive(spec.clone()),
            origin_mm,
            color,
            shape_hash: spec.deterministic_hash(),
            topo_refs: all_refs,
            planar_faces,
            sharp_edges,
            history,
            csg_cache,
        })
    }

    fn extrude_loop(
        &self,
        feature_id: FeatureNodeId,
        profile_2d: &[(f64, f64)],
        circle_hint: Option<([f64; 2], f64)>,
        plane: &ResolvedPlane,
        depth_mm: f64,
        color: [u8; 4],
    ) -> Result<SolidData, KernelError> {
        let (csg, mut topo_refs, planar_faces) = build_extruded_csg(
            feature_id,
            profile_2d,
            plane.origin_mm,
            plane.u_axis,
            plane.v_axis,
            plane.normal,
            depth_mm,
        )?;
        let sharp_edges = extract_sharp_convex_edges(&csg, feature_id);
        for e in &sharp_edges {
            topo_refs.push(e.topo_ref.clone());
        }

        let mut h = Fnv64::new();
        h.mix_bytes(b"extrude");
        h.mix_f64(depth_mm);
        for v in plane
            .origin_mm
            .iter()
            .chain(&plane.u_axis)
            .chain(&plane.v_axis)
            .chain(&plane.normal)
        {
            h.mix_f64(*v);
        }
        for &(u, v) in profile_2d {
            h.mix_f64(u);
            h.mix_f64(v);
        }

        let mut history = HistoryMapping::new();
        for tr in &topo_refs {
            history.record(tr.clone(), HistoryTransition::Generated, vec![tr.clone()]);
        }

        Ok(SolidData {
            feature_id,
            spec: dummy_primitive(),
            recipe: SolidRecipe::Extrude {
                profile_2d: profile_2d.to_vec(),
                circle_hint,
                plane: plane.clone(),
                depth_mm,
            },
            origin_mm: zero_origin(),
            color,
            shape_hash: h.finish(),
            topo_refs,
            planar_faces,
            sharp_edges,
            history,
            csg_cache: Some(csg),
        })
    }

    fn revolve_loop(
        &self,
        feature_id: FeatureNodeId,
        profile_2d: &[(f64, f64)],
        circle_hint: Option<([f64; 2], f64)>,
        plane: &ResolvedPlane,
        axis_origin: [f64; 3],
        axis_dir: [f64; 3],
        angle_rad: f64,
        color: [u8; 4],
    ) -> Result<SolidData, KernelError> {
        let (csg, mut topo_refs, planar_faces) = build_revolved_csg(
            feature_id,
            profile_2d,
            plane.origin_mm,
            plane.u_axis,
            plane.v_axis,
            axis_origin,
            axis_dir,
            angle_rad,
        )?;
        let sharp_edges = extract_sharp_convex_edges(&csg, feature_id);
        for e in &sharp_edges {
            topo_refs.push(e.topo_ref.clone());
        }

        let mut h = Fnv64::new();
        h.mix_bytes(b"revolve");
        h.mix_f64(angle_rad);
        for v in plane
            .origin_mm
            .iter()
            .chain(&plane.u_axis)
            .chain(&plane.v_axis)
            .chain(&axis_origin)
            .chain(&axis_dir)
        {
            h.mix_f64(*v);
        }
        for &(u, v) in profile_2d {
            h.mix_f64(u);
            h.mix_f64(v);
        }

        let mut history = HistoryMapping::new();
        for tr in &topo_refs {
            history.record(tr.clone(), HistoryTransition::Generated, vec![tr.clone()]);
        }

        Ok(SolidData {
            feature_id,
            spec: dummy_primitive(),
            recipe: SolidRecipe::Revolve {
                profile_2d: profile_2d.to_vec(),
                circle_hint,
                plane: plane.clone(),
                axis_origin,
                axis_dir,
                angle_rad,
            },
            origin_mm: zero_origin(),
            color,
            shape_hash: h.finish(),
            topo_refs,
            planar_faces,
            sharp_edges,
            history,
            csg_cache: Some(csg),
        })
    }

    fn boolean_op(
        &self,
        feature_id: FeatureNodeId,
        kind: BooleanKind,
        base: &SolidData,
        tool: &SolidData,
        color: [u8; 4],
    ) -> Result<SolidData, KernelError> {
        let base_csg = self.csg_for_solid(base)?;
        let tool_csg = self.csg_for_solid(tool)?;
        let res_csg = csg_boolean(kind, &base_csg, &tool_csg)?;

        let surviving_face_ids: BTreeSet<u32> = res_csg.polys.iter().map(|p| p.face_id).collect();
        let mut topo_refs: Vec<TopoRef> = Vec::new();
        let mut seen_face_ids: BTreeSet<u32> = BTreeSet::new();
        for poly in &res_csg.polys {
            if seen_face_ids.insert(poly.face_id) {
                topo_refs.push(poly.topo_ref.clone());
            }
        }

        let sharp_edges = extract_sharp_convex_edges(&res_csg, feature_id);
        for e in &sharp_edges {
            topo_refs.push(e.topo_ref.clone());
        }

        // Preserve planar faces whose TopoRef survived the Boolean operation.
        let mut planar_faces = Vec::new();
        for pf in base.planar_faces.iter().chain(tool.planar_faces.iter()) {
            if surviving_face_ids.contains(&pf.topo_ref.gpu_face_id()) {
                planar_faces.push(pf.clone());
            }
        }

        // Record Anti-TNP HistoryMapping transitions (`Modified` vs `Deleted`).
        let mut history = HistoryMapping::new();
        for old_ref in base.topo_refs.iter().chain(tool.topo_refs.iter()) {
            if old_ref.kind == TopoKind::Face {
                if surviving_face_ids.contains(&old_ref.gpu_face_id()) {
                    history.record(
                        old_ref.clone(),
                        HistoryTransition::Modified,
                        vec![old_ref.clone()],
                    );
                } else {
                    history.record(old_ref.clone(), HistoryTransition::Deleted, Vec::new());
                }
            }
        }

        let mut h = Fnv64::new();
        h.mix_bytes(match kind {
            BooleanKind::Union => b"bool_union",
            BooleanKind::Subtract => b"bool_sub",
            BooleanKind::Intersect => b"bool_int",
        });
        h.mix_u64(base.shape_hash);
        h.mix_u64(tool.shape_hash);
        for v in [
            base.origin_mm.x,
            base.origin_mm.y,
            base.origin_mm.z,
            tool.origin_mm.x,
            tool.origin_mm.y,
            tool.origin_mm.z,
        ] {
            h.mix_f64(v);
        }

        // Verify 2-manifoldness immediately so invalid Booleans never silently corrupt the DAG.
        let mesh = csg_solid_to_mesh(&res_csg, h.0);
        let report = verify_manifold(&mesh);
        if !report.is_manifold {
            return Err(KernelError::InvalidSolid(format!(
                "boolean result failed 2-manifold check (unmatched={}, euler={})",
                report.unmatched_half_edges, report.euler_characteristic
            )));
        }

        Ok(SolidData {
            feature_id,
            spec: dummy_primitive(),
            recipe: SolidRecipe::Boolean {
                kind,
                base: Box::new(base.clone()),
                tool: Box::new(tool.clone()),
            },
            origin_mm: zero_origin(),
            color,
            shape_hash: h.finish(),
            topo_refs,
            planar_faces,
            sharp_edges,
            history,
            csg_cache: Some(res_csg),
        })
    }

    fn modify_edges(
        &self,
        feature_id: FeatureNodeId,
        base: &SolidData,
        target_edges: &[TopoRef],
        spec: &EdgeModifySpec,
        color: [u8; 4],
    ) -> Result<SolidData, KernelError> {
        spec.validate()?;
        let base_csg = self.csg_for_solid(base)?;
        let available_edges = if !base.sharp_edges.is_empty() {
            base.sharp_edges.clone()
        } else {
            extract_sharp_convex_edges(&base_csg, base.feature_id)
        };
        if available_edges.is_empty() {
            return Err(KernelError::InvalidSolid(
                "target solid has no sharp convex edges for fillet/chamfer".into(),
            ));
        }

        let selected: Vec<SolidEdgeDef> = if target_edges.is_empty() {
            // Default when no edge TopoRef specified: top-most canonical sharp edge.
            vec![available_edges[0].clone()]
        } else {
            let mut picked = Vec::new();
            for req in target_edges {
                if let Some(exact) = available_edges.iter().find(|e| {
                    e.topo_ref == *req
                        || (e.topo_ref.role == req.role
                            && e.topo_ref.local_index == req.local_index)
                }) {
                    picked.push(exact.clone());
                } else if let Some(by_idx) = available_edges.get(req.local_index as usize) {
                    picked.push(by_idx.clone());
                }
            }
            if picked.is_empty() {
                return Err(KernelError::InvalidSolid(
                    "requested target_edges TopoRef could not be resolved on solid".into(),
                ));
            }
            picked
        };

        let (res_csg, generated_refs) =
            apply_edge_modify_csg(feature_id, &base_csg, &selected, spec)?;

        let surviving_face_ids: BTreeSet<u32> = res_csg.polys.iter().map(|p| p.face_id).collect();
        let mut topo_refs: Vec<TopoRef> = Vec::new();
        let mut seen_fids: BTreeSet<u32> = BTreeSet::new();
        for poly in &res_csg.polys {
            if seen_fids.insert(poly.face_id) {
                topo_refs.push(poly.topo_ref.clone());
            }
        }
        let sharp_edges = extract_sharp_convex_edges(&res_csg, feature_id);
        for e in &sharp_edges {
            topo_refs.push(e.topo_ref.clone());
        }

        let planar_faces: Vec<PlanarFaceDef> = base
            .planar_faces
            .iter()
            .filter(|pf| surviving_face_ids.contains(&pf.topo_ref.gpu_face_id()))
            .cloned()
            .collect();

        let mut history = HistoryMapping::new();
        for old_ref in &base.topo_refs {
            if old_ref.kind == TopoKind::Face {
                if surviving_face_ids.contains(&old_ref.gpu_face_id()) {
                    history.record(
                        old_ref.clone(),
                        HistoryTransition::Modified,
                        vec![old_ref.clone()],
                    );
                } else {
                    history.record(old_ref.clone(), HistoryTransition::Deleted, Vec::new());
                }
            }
        }
        for (sel_edge, gen_face) in selected.iter().zip(generated_refs.iter()) {
            history.record(
                sel_edge.topo_ref.clone(),
                HistoryTransition::Generated,
                vec![gen_face.clone()],
            );
        }

        let mut h = Fnv64::new();
        h.mix_bytes(b"edge_mod");
        h.mix_u64(base.shape_hash);
        match *spec {
            EdgeModifySpec::Fillet {
                radius_mm,
                segments,
            } => {
                h.mix_bytes(b"fillet");
                h.mix_f64(radius_mm);
                h.mix_u64(u64::from(segments));
            }
            EdgeModifySpec::Chamfer { distance_mm } => {
                h.mix_bytes(b"chamfer");
                h.mix_f64(distance_mm);
            }
        }
        for se in &selected {
            for v in se.p0.iter().chain(&se.p1) {
                h.mix_f64(*v);
            }
        }

        let mesh = csg_solid_to_mesh(&res_csg, h.0);
        let report = verify_manifold(&mesh);
        if !report.is_manifold {
            return Err(KernelError::InvalidSolid(format!(
                "fillet/chamfer result failed 2-manifold check (unmatched={}, euler={})",
                report.unmatched_half_edges, report.euler_characteristic
            )));
        }

        Ok(SolidData {
            feature_id,
            spec: dummy_primitive(),
            recipe: SolidRecipe::EdgeModify {
                base: Box::new(base.clone()),
                edges: selected,
                spec: spec.clone(),
            },
            origin_mm: zero_origin(),
            color,
            shape_hash: h.finish(),
            topo_refs,
            planar_faces,
            sharp_edges,
            history,
            csg_cache: Some(res_csg),
        })
    }

    fn mass_properties(&self, solid: &SolidData) -> Result<MassProperties, KernelError> {
        let mesh = self.tessellate(solid, 0.1)?;
        let report = verify_manifold(&mesh);
        let (vol, area, bb_min, bb_max) = compute_mesh_properties(&mesh);
        Ok(MassProperties {
            volume_mm3: vol,
            surface_area_mm2: area,
            bbox_min: bb_min,
            bbox_max: bb_max,
            is_manifold: report.is_manifold,
            euler_characteristic: report.euler_characteristic,
        })
    }

    fn tessellate(&self, solid: &SolidData, _deflection_mm: f64) -> Result<SolidMesh, KernelError> {
        if !matches!(solid.recipe, SolidRecipe::Primitive(_)) {
            if let Some(csg) = &solid.csg_cache {
                return Ok(csg_solid_to_mesh(csg, solid.shape_hash));
            }
        }
        let o = solid.origin_mm;
        let mut b = MeshBuilder::new(solid.shape_hash, solid.topo_refs.clone());
        match solid.spec {
            PrimitiveSpec::Box {
                width_mm,
                depth_mm,
                height_mm,
            } => build_box(&mut b, solid.feature_id, o, width_mm, depth_mm, height_mm),
            PrimitiveSpec::Cylinder {
                radius_mm,
                height_mm,
                segments,
            } => build_cylinder(&mut b, solid.feature_id, o, radius_mm, height_mm, segments),
            PrimitiveSpec::Sphere {
                radius_mm,
                rings,
                segments,
            } => build_sphere(&mut b, solid.feature_id, o, radius_mm, rings, segments),
            PrimitiveSpec::Cone {
                base_radius_mm,
                top_radius_mm,
                height_mm,
                segments,
            } => build_cone(
                &mut b,
                solid.feature_id,
                o,
                base_radius_mm,
                top_radius_mm,
                height_mm,
                segments,
            ),
        }
        Ok(b.finish())
    }
}

fn build_box_csg(fid: FeatureNodeId, o: Point3, w: f64, d: f64, h: f64) -> CsgSolid {
    use crate::csg::CsgPoly;
    let x0 = o.x - w * 0.5;
    let x1 = o.x + w * 0.5;
    let y0 = o.y - d * 0.5;
    let y1 = o.y + d * 0.5;
    let z0 = o.z;
    let z1 = o.z + h;
    let id = fid.0;

    let quads = [
        (
            vec![[x0, y1, z0], [x1, y1, z0], [x1, y0, z0], [x0, y0, z0]],
            TopoRef::new(id, TopoKind::Face, TopoRole::BottomCap, 0),
        ),
        (
            vec![[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            TopoRef::new(id, TopoKind::Face, TopoRole::TopCap, 1),
        ),
        (
            vec![[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            TopoRef::new(id, TopoKind::Face, TopoRole::SideFace, 0),
        ),
        (
            vec![[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            TopoRef::new(id, TopoKind::Face, TopoRole::SideFace, 1),
        ),
        (
            vec![[x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1]],
            TopoRef::new(id, TopoKind::Face, TopoRole::SideFace, 2),
        ),
        (
            vec![[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
            TopoRef::new(id, TopoKind::Face, TopoRole::SideFace, 3),
        ),
    ];

    let mut polys = Vec::with_capacity(6);
    for (verts, tref) in quads {
        if let Some(cp) = CsgPoly::from_verts(verts, tref) {
            polys.push(cp);
        }
    }
    CsgSolid { polys }
}

fn build_primitive_planar_faces(
    feature_id: FeatureNodeId,
    spec: &PrimitiveSpec,
    o: Point3,
) -> Vec<PlanarFaceDef> {
    let fid = feature_id.0;
    match *spec {
        PrimitiveSpec::Box {
            width_mm,
            depth_mm,
            height_mm,
        } => vec![
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1),
                origin_mm: [o.x, o.y, o.z + height_mm],
                normal: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
            },
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0),
                origin_mm: [o.x, o.y, o.z],
                normal: [0.0, 0.0, -1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, -1.0, 0.0],
            },
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0),
                origin_mm: [o.x, o.y - depth_mm * 0.5, o.z],
                normal: [0.0, -1.0, 0.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 0.0, 1.0],
            },
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 1),
                origin_mm: [o.x + width_mm * 0.5, o.y, o.z],
                normal: [1.0, 0.0, 0.0],
                u_axis: [0.0, 1.0, 0.0],
                v_axis: [0.0, 0.0, 1.0],
            },
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 2),
                origin_mm: [o.x, o.y + depth_mm * 0.5, o.z],
                normal: [0.0, 1.0, 0.0],
                u_axis: [-1.0, 0.0, 0.0],
                v_axis: [0.0, 0.0, 1.0],
            },
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 3),
                origin_mm: [o.x - width_mm * 0.5, o.y, o.z],
                normal: [-1.0, 0.0, 0.0],
                u_axis: [0.0, -1.0, 0.0],
                v_axis: [0.0, 0.0, 1.0],
            },
        ],
        PrimitiveSpec::Cylinder { height_mm, .. } => vec![
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1),
                origin_mm: [o.x, o.y, o.z + height_mm],
                normal: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
            },
            PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0),
                origin_mm: [o.x, o.y, o.z],
                normal: [0.0, 0.0, -1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, -1.0, 0.0],
            },
        ],
        PrimitiveSpec::Cone {
            top_radius_mm,
            height_mm,
            ..
        } => {
            let mut v = vec![PlanarFaceDef {
                topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0),
                origin_mm: [o.x, o.y, o.z],
                normal: [0.0, 0.0, -1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, -1.0, 0.0],
            }];
            if top_radius_mm > 0.0 {
                v.push(PlanarFaceDef {
                    topo_ref: TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1),
                    origin_mm: [o.x, o.y, o.z + height_mm],
                    normal: [0.0, 0.0, 1.0],
                    u_axis: [1.0, 0.0, 0.0],
                    v_axis: [0.0, 1.0, 0.0],
                });
            }
            v
        }
        PrimitiveSpec::Sphere { .. } => Vec::new(),
    }
}

pub(crate) fn build_primitive_topo_refs(
    feature_id: FeatureNodeId,
    spec: &PrimitiveSpec,
) -> Vec<TopoRef> {
    let fid = feature_id.0;
    match spec {
        PrimitiveSpec::Box { .. } => vec![
            TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0),
            TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1),
            TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0),
            TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 1),
            TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 2),
            TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 3),
        ],
        PrimitiveSpec::Cylinder { .. } => vec![
            TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0),
            TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1),
            TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0),
        ],
        PrimitiveSpec::Sphere { .. } => {
            vec![TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0)]
        }
        PrimitiveSpec::Cone { top_radius_mm, .. } => {
            let mut refs = vec![
                TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0),
                TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0),
            ];
            if *top_radius_mm > 0.0 {
                refs.push(TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1));
            } else {
                refs.push(TopoRef::new(fid, TopoKind::Vertex, TopoRole::Apex, 0));
            }
            refs
        }
    }
}

struct MeshBuilder {
    shape_hash: u64,
    positions: Vec<f64>,
    normals: Vec<f64>,
    face_ids: Vec<u32>,
    tri_indices: Vec<u32>,
    edge_indices: Vec<u32>,
    topo_refs: Vec<TopoRef>,
}

impl MeshBuilder {
    fn new(shape_hash: u64, topo_refs: Vec<TopoRef>) -> Self {
        Self {
            shape_hash,
            positions: Vec::new(),
            normals: Vec::new(),
            face_ids: Vec::new(),
            tri_indices: Vec::new(),
            edge_indices: Vec::new(),
            topo_refs,
        }
    }

    fn push_vertex(&mut self, p: [f64; 3], n: [f64; 3], face_id: u32) -> u32 {
        let idx = (self.positions.len() / 3) as u32;
        self.positions.extend_from_slice(&p);
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
        self.normals
            .extend_from_slice(&[n[0] / len, n[1] / len, n[2] / len]);
        self.face_ids.push(face_id);
        idx
    }

    fn push_tri(&mut self, a: u32, b: u32, c: u32) {
        self.tri_indices.extend_from_slice(&[a, b, c]);
    }

    fn push_edge(&mut self, a: u32, b: u32) {
        self.edge_indices.extend_from_slice(&[a, b]);
    }

    fn push_flat_quad(&mut self, p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3], fid: u32) {
        let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let i0 = self.push_vertex(p0, n, fid);
        let i1 = self.push_vertex(p1, n, fid);
        let i2 = self.push_vertex(p2, n, fid);
        let i3 = self.push_vertex(p3, n, fid);
        self.push_tri(i0, i1, i2);
        self.push_tri(i0, i2, i3);
        self.push_edge(i0, i1);
        self.push_edge(i1, i2);
        self.push_edge(i2, i3);
        self.push_edge(i3, i0);
    }

    fn finish(self) -> SolidMesh {
        SolidMesh {
            shape_hash: self.shape_hash,
            positions_f64: self.positions,
            normals_f64: self.normals,
            face_ids: self.face_ids,
            tri_indices: self.tri_indices,
            edge_indices: self.edge_indices,
            topo_refs: self.topo_refs,
        }
    }
}

fn build_box(b: &mut MeshBuilder, fid: FeatureNodeId, o: Point3, w: f64, d: f64, h: f64) {
    let x0 = o.x - w * 0.5;
    let x1 = o.x + w * 0.5;
    let y0 = o.y - d * 0.5;
    let y1 = o.y + d * 0.5;
    let z0 = o.z;
    let z1 = o.z + h;

    let f_bot = TopoRef::new(fid.0, TopoKind::Face, TopoRole::BottomCap, 0).gpu_face_id();
    let f_top = TopoRef::new(fid.0, TopoKind::Face, TopoRole::TopCap, 1).gpu_face_id();
    let f_s0 = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 0).gpu_face_id();
    let f_s1 = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 1).gpu_face_id();
    let f_s2 = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 2).gpu_face_id();
    let f_s3 = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 3).gpu_face_id();

    // All faces wound CCW looking from outside (Z-up)
    b.push_flat_quad(
        [x0, y1, z0],
        [x1, y1, z0],
        [x1, y0, z0],
        [x0, y0, z0],
        f_bot,
    );
    b.push_flat_quad(
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
        f_top,
    );
    b.push_flat_quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], f_s0); // -Y
    b.push_flat_quad([x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1], f_s1); // +X
    b.push_flat_quad([x1, y1, z0], [x0, y1, z0], [x0, y1, z1], [x1, y1, z1], f_s2); // +Y
    b.push_flat_quad([x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1], f_s3);
    // -X
}

fn build_cylinder(b: &mut MeshBuilder, fid: FeatureNodeId, o: Point3, r: f64, h: f64, segs: u32) {
    let f_bot = TopoRef::new(fid.0, TopoKind::Face, TopoRole::BottomCap, 0).gpu_face_id();
    let f_top = TopoRef::new(fid.0, TopoKind::Face, TopoRole::TopCap, 1).gpu_face_id();
    let f_side = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 0).gpu_face_id();
    let n = segs as usize;

    let bot_c = b.push_vertex([o.x, o.y, o.z], [0.0, 0.0, -1.0], f_bot);
    let top_c = b.push_vertex([o.x, o.y, o.z + h], [0.0, 0.0, 1.0], f_top);

    let mut bot_cap = Vec::with_capacity(n);
    let mut top_cap = Vec::with_capacity(n);
    let mut side_bot = Vec::with_capacity(n);
    let mut side_top = Vec::with_capacity(n);

    for i in 0..n {
        let ang = TAU * (i as f64) / (n as f64);
        let (sa, ca) = ang.sin_cos();
        let px = o.x + r * ca;
        let py = o.y + r * sa;
        bot_cap.push(b.push_vertex([px, py, o.z], [0.0, 0.0, -1.0], f_bot));
        top_cap.push(b.push_vertex([px, py, o.z + h], [0.0, 0.0, 1.0], f_top));
        side_bot.push(b.push_vertex([px, py, o.z], [ca, sa, 0.0], f_side));
        side_top.push(b.push_vertex([px, py, o.z + h], [ca, sa, 0.0], f_side));
    }

    for i in 0..n {
        let j = (i + 1) % n;
        // Bottom cap (normal -Z)
        b.push_tri(bot_c, bot_cap[j], bot_cap[i]);
        b.push_edge(bot_cap[i], bot_cap[j]);
        // Top cap (normal +Z)
        b.push_tri(top_c, top_cap[i], top_cap[j]);
        b.push_edge(top_cap[i], top_cap[j]);
        // Side wall (outward CCW)
        b.push_tri(side_bot[i], side_bot[j], side_top[j]);
        b.push_tri(side_bot[i], side_top[j], side_top[i]);
    }
}

fn build_sphere(b: &mut MeshBuilder, fid: FeatureNodeId, o: Point3, r: f64, rings: u32, segs: u32) {
    let f_sph = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 0).gpu_face_id();
    let nr = rings as usize;
    let ns = segs as usize;
    let cz = o.z + r;

    let south = b.push_vertex([o.x, o.y, cz - r], [0.0, 0.0, -1.0], f_sph);
    let north = b.push_vertex([o.x, o.y, cz + r], [0.0, 0.0, 1.0], f_sph);

    let mut ring_verts: Vec<Vec<u32>> = Vec::with_capacity(nr - 1);
    for ir in 1..nr {
        let phi = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * (ir as f64) / (nr as f64);
        let (sp, cp) = phi.sin_cos();
        let mut row = Vec::with_capacity(ns);
        for is in 0..ns {
            let theta = TAU * (is as f64) / (ns as f64);
            let (st, ct) = theta.sin_cos();
            let nx = cp * ct;
            let ny = cp * st;
            let nz = sp;
            row.push(b.push_vertex(
                [o.x + r * nx, o.y + r * ny, cz + r * nz],
                [nx, ny, nz],
                f_sph,
            ));
        }
        ring_verts.push(row);
    }

    // Bottom cap fan
    let first = &ring_verts[0];
    for is in 0..ns {
        let j = (is + 1) % ns;
        b.push_tri(south, first[j], first[is]);
    }

    // Middle bands
    for ir in 0..(ring_verts.len() - 1) {
        let lo = &ring_verts[ir];
        let hi = &ring_verts[ir + 1];
        for is in 0..ns {
            let j = (is + 1) % ns;
            b.push_tri(lo[is], lo[j], hi[j]);
            b.push_tri(lo[is], hi[j], hi[is]);
        }
    }

    // Top cap fan
    let last = &ring_verts[ring_verts.len() - 1];
    for is in 0..ns {
        let j = (is + 1) % ns;
        b.push_tri(north, last[is], last[j]);
    }

    // Equator silhouette edge loop
    let eq = &ring_verts[ring_verts.len() / 2];
    for is in 0..ns {
        b.push_edge(eq[is], eq[(is + 1) % ns]);
    }
}

fn build_cone(
    b: &mut MeshBuilder,
    fid: FeatureNodeId,
    o: Point3,
    r_base: f64,
    r_top: f64,
    h: f64,
    segs: u32,
) {
    let f_bot = TopoRef::new(fid.0, TopoKind::Face, TopoRole::BottomCap, 0).gpu_face_id();
    let f_side = TopoRef::new(fid.0, TopoKind::Face, TopoRole::SideFace, 0).gpu_face_id();
    let f_top = TopoRef::new(fid.0, TopoKind::Face, TopoRole::TopCap, 1).gpu_face_id();
    let n = segs as usize;

    let slope = (r_base - r_top) / h;
    let bot_c = b.push_vertex([o.x, o.y, o.z], [0.0, 0.0, -1.0], f_bot);
    let mut bot_cap = Vec::with_capacity(n);
    let mut side_bot = Vec::with_capacity(n);
    for i in 0..n {
        let ang = TAU * (i as f64) / (n as f64);
        let (sa, ca) = ang.sin_cos();
        bot_cap.push(b.push_vertex(
            [o.x + r_base * ca, o.y + r_base * sa, o.z],
            [0.0, 0.0, -1.0],
            f_bot,
        ));
        side_bot.push(b.push_vertex(
            [o.x + r_base * ca, o.y + r_base * sa, o.z],
            [ca, sa, slope],
            f_side,
        ));
    }

    if r_top <= 0.0 {
        // Pure cone sharing a single topological apex position for each side triangle
        for i in 0..n {
            let j = (i + 1) % n;
            b.push_tri(bot_c, bot_cap[j], bot_cap[i]);
            b.push_edge(bot_cap[i], bot_cap[j]);
            let mid_ang = TAU * ((i as f64) + 0.5) / (n as f64);
            let (ms, mc) = mid_ang.sin_cos();
            let apex = b.push_vertex([o.x, o.y, o.z + h], [mc, ms, slope], f_side);
            b.push_tri(side_bot[i], side_bot[j], apex);
        }
    } else {
        // Frustum
        let top_c = b.push_vertex([o.x, o.y, o.z + h], [0.0, 0.0, 1.0], f_top);
        let mut top_cap = Vec::with_capacity(n);
        let mut side_top = Vec::with_capacity(n);
        for i in 0..n {
            let ang = TAU * (i as f64) / (n as f64);
            let (sa, ca) = ang.sin_cos();
            top_cap.push(b.push_vertex(
                [o.x + r_top * ca, o.y + r_top * sa, o.z + h],
                [0.0, 0.0, 1.0],
                f_top,
            ));
            side_top.push(b.push_vertex(
                [o.x + r_top * ca, o.y + r_top * sa, o.z + h],
                [ca, sa, slope],
                f_side,
            ));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            b.push_tri(bot_c, bot_cap[j], bot_cap[i]);
            b.push_edge(bot_cap[i], bot_cap[j]);
            b.push_tri(top_c, top_cap[i], top_cap[j]);
            b.push_edge(top_cap[i], top_cap[j]);
            b.push_tri(side_bot[i], side_bot[j], side_top[j]);
            b.push_tri(side_bot[i], side_top[j], side_top[i]);
        }
    }
}

/// Topological manifold verification result using position-welded half-edges.
#[derive(Debug, Clone, PartialEq)]
pub struct ManifoldReport {
    pub is_manifold: bool,
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
    pub euler_characteristic: i64,
    pub unmatched_half_edges: usize,
}

/// Verify that a mesh forms a closed orientable 2-manifold of arbitrary genus `g >= 0`:
/// 1. Every directed half-edge `(u, v)` appears once with exactly one opposite `(v, u)` (watertight).
/// 2. Every active vertex has a single umbrella fan cycle of incident faces (no pinch vertices).
/// 3. Every connected component has even Euler characteristic `V_c - E_c + F_c = 2 - 2*g_c <= 2`.
pub fn verify_manifold(mesh: &SolidMesh) -> ManifoldReport {
    let inv_cell = 1.0 / MERGE_TOL_MM;
    let mut unique_pts: Vec<[f64; 3]> = Vec::new();
    let mut grid: BTreeMap<(i64, i64, i64), Vec<u32>> = BTreeMap::new();
    let mut welded: Vec<u32> = Vec::with_capacity(mesh.vertex_count());

    for i in 0..mesh.vertex_count() {
        let p = [
            mesh.positions_f64[i * 3],
            mesh.positions_f64[i * 3 + 1],
            mesh.positions_f64[i * 3 + 2],
        ];
        let cx = (p[0] * inv_cell).round() as i64;
        let cy = (p[1] * inv_cell).round() as i64;
        let cz = (p[2] * inv_cell).round() as i64;
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &id in bucket {
                            let q = unique_pts[id as usize];
                            let d2 = (p[0] - q[0]) * (p[0] - q[0])
                                + (p[1] - q[1]) * (p[1] - q[1])
                                + (p[2] - q[2]) * (p[2] - q[2]);
                            if d2 <= MERGE_TOL_MM * MERGE_TOL_MM {
                                found = Some(id);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        let wid = match found {
            Some(id) => id,
            None => {
                let id = unique_pts.len() as u32;
                unique_pts.push(p);
                grid.entry((cx, cy, cz)).or_default().push(id);
                id
            }
        };
        welded.push(wid);
    }

    let mut half_edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut undirected: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut valid_tris: Vec<[u32; 3]> = Vec::with_capacity(mesh.triangle_count());
    let mut active_verts: BTreeSet<u32> = BTreeSet::new();

    for tri in mesh.tri_indices.chunks_exact(3) {
        let a = welded[tri[0] as usize];
        let b = welded[tri[1] as usize];
        let c = welded[tri[2] as usize];
        if a == b || b == c || c == a {
            continue;
        }
        valid_tris.push([a, b, c]);
        active_verts.insert(a);
        active_verts.insert(b);
        active_verts.insert(c);
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *half_edges.entry((u, v)).or_insert(0) += 1;
            undirected.insert(if u < v { (u, v) } else { (v, u) });
        }
    }

    let face_count = valid_tris.len();
    let mut unmatched = 0usize;
    for (&(u, v), &count) in &half_edges {
        if count != 1 || half_edges.get(&(v, u)).copied().unwrap_or(0) != 1 {
            unmatched += 1;
        }
    }

    // Check vertex-umbrella single-cycle condition (detects non-manifold pinch vertices)
    // and connected-component Euler characteristic `2 - 2g <= 2`.
    let mut pinch_or_bad_euler = false;
    if face_count > 0 && unmatched == 0 {
        // Around vertex `v`, each incident triangle `(v, p, q)` transitions spoke `p -> q`.
        let mut fan_next: BTreeMap<u32, BTreeMap<u32, u32>> = BTreeMap::new();
        let mut edge_to_tris: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        for (ti, &[a, b, c]) in valid_tris.iter().enumerate() {
            if fan_next.entry(a).or_default().insert(b, c).is_some()
                || fan_next.entry(b).or_default().insert(c, a).is_some()
                || fan_next.entry(c).or_default().insert(a, b).is_some()
            {
                pinch_or_bad_euler = true;
            }
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                edge_to_tris.entry(key).or_default().push(ti);
            }
        }
        if !pinch_or_bad_euler {
            for map in fan_next.values() {
                if let Some((&start, _)) = map.iter().next() {
                    let mut cur = start;
                    let mut steps = 0usize;
                    while steps < map.len() {
                        let Some(&nxt) = map.get(&cur) else {
                            pinch_or_bad_euler = true;
                            break;
                        };
                        cur = nxt;
                        steps += 1;
                        if cur == start {
                            break;
                        }
                    }
                    if steps != map.len() || cur != start {
                        pinch_or_bad_euler = true;
                        break;
                    }
                }
            }
        }
        if !pinch_or_bad_euler {
            let mut visited_tri = vec![false; face_count];
            for start_t in 0..face_count {
                if visited_tri[start_t] {
                    continue;
                }
                let mut q = VecDeque::new();
                q.push_back(start_t);
                visited_tri[start_t] = true;
                let mut comp_v = BTreeSet::new();
                let mut comp_e = BTreeSet::new();
                let mut comp_f = 0i64;
                while let Some(ti) = q.pop_front() {
                    comp_f += 1;
                    let [a, b, c] = valid_tris[ti];
                    comp_v.insert(a);
                    comp_v.insert(b);
                    comp_v.insert(c);
                    for (u, v) in [(a, b), (b, c), (c, a)] {
                        let key = if u < v { (u, v) } else { (v, u) };
                        comp_e.insert(key);
                        if let Some(nbrs) = edge_to_tris.get(&key) {
                            for &nt in nbrs {
                                if !visited_tri[nt] {
                                    visited_tri[nt] = true;
                                    q.push_back(nt);
                                }
                            }
                        }
                    }
                }
                let chi = (comp_v.len() as i64) - (comp_e.len() as i64) + comp_f;
                if chi > 2 || chi.rem_euclid(2) != 0 {
                    pinch_or_bad_euler = true;
                    break;
                }
            }
        }
    }

    let v = active_verts.len() as i64;
    let e = undirected.len() as i64;
    let f = face_count as i64;
    let euler = v - e + f;

    ManifoldReport {
        is_manifold: face_count > 0 && unmatched == 0 && !pinch_or_bad_euler,
        vertex_count: active_verts.len(),
        edge_count: undirected.len(),
        face_count,
        euler_characteristic: euler,
        unmatched_half_edges: unmatched,
    }
}

/// Exact signed-tetrahedra volume (`mm^3`), surface area (`mm^2`), and AABB from `f64` mesh.
pub fn compute_mesh_properties(mesh: &SolidMesh) -> (f64, f64, Point3, Point3) {
    let mut signed_vol6 = 0.0_f64;
    let mut area = 0.0_f64;
    let mut min_p = [f64::INFINITY; 3];
    let mut max_p = [f64::NEG_INFINITY; 3];

    for v in mesh.positions_f64.chunks_exact(3) {
        for k in 0..3 {
            min_p[k] = min_p[k].min(v[k]);
            max_p[k] = max_p[k].max(v[k]);
        }
    }
    if !min_p[0].is_finite() {
        let z = Point3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        return (0.0, 0.0, z, z);
    }

    for tri in mesh.tri_indices.chunks_exact(3) {
        let ia = (tri[0] as usize) * 3;
        let ib = (tri[1] as usize) * 3;
        let ic = (tri[2] as usize) * 3;
        let a = [
            mesh.positions_f64[ia],
            mesh.positions_f64[ia + 1],
            mesh.positions_f64[ia + 2],
        ];
        let b = [
            mesh.positions_f64[ib],
            mesh.positions_f64[ib + 1],
            mesh.positions_f64[ib + 2],
        ];
        let c = [
            mesh.positions_f64[ic],
            mesh.positions_f64[ic + 1],
            mesh.positions_f64[ic + 2],
        ];

        // v_i = a · (b × c)
        let bx = b[1] * c[2] - b[2] * c[1];
        let by = b[2] * c[0] - b[0] * c[2];
        let bz = b[0] * c[1] - b[1] * c[0];
        signed_vol6 += a[0] * bx + a[1] * by + a[2] * bz;

        // area_i = 0.5 * |(b - a) × (c - a)|
        let ux = b[0] - a[0];
        let uy = b[1] - a[1];
        let uz = b[2] - a[2];
        let vx = c[0] - a[0];
        let vy = c[1] - a[1];
        let vz = c[2] - a[2];
        let cx = uy * vz - uz * vy;
        let cy = uz * vx - ux * vz;
        let cz = ux * vy - uy * vx;
        area += 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();
    }

    (
        (signed_vol6 / 6.0).abs(),
        area,
        Point3 {
            x: min_p[0],
            y: min_p[1],
            z: min_p[2],
        },
        Point3 {
            x: max_p[0],
            y: max_p[1],
            z: max_p[2],
        },
    )
}
