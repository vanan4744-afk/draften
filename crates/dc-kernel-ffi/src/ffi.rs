//! Optional FFI bindings to `native/occt-bridge` (`--features occt`).
//!
//! All `unsafe` C ABI calls are isolated strictly inside this module
//! (`AGENTS.md` §4.7) and checked against `DcOcctStatus` codes (`try/catch`
//! + `BRepCheck_Analyzer` + `BRepTools_History` enforced on the C++ side).

#![allow(unsafe_code)]

use crate::{
    AnalyticalKernel, GeometryKernel, KernelError, MassProperties, ResolvedPlane, SolidData,
    SolidEdgeDef, SolidMesh, SolidRecipe,
};
use dc_doc::{BooleanKind, EdgeModifySpec, FeatureNodeId, PrimitiveSpec, TopoRef};
use dc_math::Point3;
use std::ffi::{c_char, CStr};
use std::ptr;

#[repr(C)]
struct DcOcctShape {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct DcOcctMassProps {
    volume_mm3: f64,
    surface_area_mm2: f64,
    bbox_min: [f64; 3],
    bbox_max: [f64; 3],
    is_valid_brep: i32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct DcOcctMeshCounts {
    vertex_count: u32,
    tri_index_count: u32,
    edge_index_count: u32,
}

const DC_OCCT_OK: i32 = 0;

extern "C" {
    fn dc_occt_is_available() -> i32;
    fn dc_occt_last_error() -> *const c_char;
    fn dc_occt_make_box(
        ox: f64,
        oy: f64,
        oz: f64,
        width_mm: f64,
        depth_mm: f64,
        height_mm: f64,
        out_shape: *mut *mut DcOcctShape,
    ) -> i32;
    fn dc_occt_make_cylinder(
        ox: f64,
        oy: f64,
        oz: f64,
        radius_mm: f64,
        height_mm: f64,
        out_shape: *mut *mut DcOcctShape,
    ) -> i32;
    fn dc_occt_make_sphere(
        ox: f64,
        oy: f64,
        oz: f64,
        radius_mm: f64,
        out_shape: *mut *mut DcOcctShape,
    ) -> i32;
    fn dc_occt_make_cone(
        ox: f64,
        oy: f64,
        oz: f64,
        base_radius_mm: f64,
        top_radius_mm: f64,
        height_mm: f64,
        out_shape: *mut *mut DcOcctShape,
    ) -> i32;
    fn dc_occt_extrude_profile(
        uv_pairs: *const f64,
        point_count: usize,
        is_circle: i32,
        circle_cx: f64,
        circle_cy: f64,
        circle_radius_mm: f64,
        plane_origin: *const f64,
        u_axis: *const f64,
        v_axis: *const f64,
        normal: *const f64,
        depth_mm: f64,
        out_shape: *mut *mut DcOcctShape,
    ) -> i32;
    fn dc_occt_revolve_profile(
        uv_pairs: *const f64,
        point_count: usize,
        is_circle: i32,
        circle_cx: f64,
        circle_cy: f64,
        circle_radius_mm: f64,
        plane_origin: *const f64,
        u_axis: *const f64,
        v_axis: *const f64,
        axis_origin: *const f64,
        axis_dir: *const f64,
        angle_rad: f64,
        out_shape: *mut *mut DcOcctShape,
    ) -> i32;
    fn dc_occt_boolean(
        op_kind: i32,
        base_shape: *const DcOcctShape,
        tool_shape: *const DcOcctShape,
        out_shape: *mut *mut DcOcctShape,
        out_modified_faces: *mut u32,
        out_deleted_faces: *mut u32,
    ) -> i32;
    fn dc_occt_fillet_edges(
        base_shape: *const DcOcctShape,
        edge_midpoints_xyz: *const f64,
        edge_count: usize,
        radius_mm: f64,
        out_shape: *mut *mut DcOcctShape,
        out_generated_faces: *mut u32,
    ) -> i32;
    fn dc_occt_chamfer_edges(
        base_shape: *const DcOcctShape,
        edge_midpoints_xyz: *const f64,
        edge_count: usize,
        distance_mm: f64,
        out_shape: *mut *mut DcOcctShape,
        out_generated_faces: *mut u32,
    ) -> i32;
    fn dc_occt_mass_properties(shape: *const DcOcctShape, out_props: *mut DcOcctMassProps) -> i32;
    fn dc_occt_tessellate_counts(
        shape: *const DcOcctShape,
        linear_deflection_mm: f64,
        out_counts: *mut DcOcctMeshCounts,
    ) -> i32;
    fn dc_occt_tessellate_fill(
        shape: *const DcOcctShape,
        linear_deflection_mm: f64,
        out_positions: *mut f64,
        positions_len: usize,
        out_normals: *mut f64,
        normals_len: usize,
        out_face_indices: *mut u32,
        face_indices_len: usize,
        out_tri_indices: *mut u32,
        tri_indices_len: usize,
        out_edge_indices: *mut u32,
        edge_indices_len: usize,
    ) -> i32;
    fn dc_occt_free_shape(shape: *mut DcOcctShape);
}

fn last_bridge_error(code: i32) -> KernelError {
    // SAFETY: dc_occt_last_error returns a valid NUL-terminated thread-local C string.
    let msg = unsafe {
        let ptr = dc_occt_last_error();
        if ptr.is_null() {
            format!("status code {code}")
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    };
    KernelError::BridgeFailure(msg)
}

struct OwnedShape(*mut DcOcctShape);

impl Drop for OwnedShape {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: pointer originated from dc_occt_* and is freed once here.
            unsafe { dc_occt_free_shape(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

fn flatten_uv(pts: &[(f64, f64)]) -> Vec<f64> {
    let mut flat = Vec::with_capacity(pts.len() * 2);
    for &(u, v) in pts {
        flat.push(u);
        flat.push(v);
    }
    flat
}

fn edge_midpoints(edges: &[SolidEdgeDef]) -> Vec<f64> {
    let mut flat = Vec::with_capacity(edges.len() * 3);
    for e in edges {
        flat.push(0.5 * (e.p0[0] + e.p1[0]));
        flat.push(0.5 * (e.p0[1] + e.p1[1]));
        flat.push(0.5 * (e.p0[2] + e.p1[2]));
    }
    flat
}

/// Optional Open CASCADE backend wrapper communicating strictly over C ABI.
#[derive(Debug, Default)]
pub struct OcctKernel;

impl OcctKernel {
    pub fn new() -> Self {
        Self
    }

    pub fn is_runtime_available() -> bool {
        // SAFETY: side-effect-free query returning 0 or 1.
        unsafe { dc_occt_is_available() == 1 }
    }

    fn ensure_available() -> Result<(), KernelError> {
        if !Self::is_runtime_available() {
            Err(KernelError::UnsupportedBackend("occt"))
        } else {
            Ok(())
        }
    }

    fn build_shape(solid: &SolidData) -> Result<OwnedShape, KernelError> {
        Self::ensure_available()?;
        let mut raw: *mut DcOcctShape = ptr::null_mut();
        let o = solid.origin_mm;

        let rc = match &solid.recipe {
            SolidRecipe::Primitive(spec) => {
                // SAFETY: valid pointers and finite f64 inputs validated by spec.validate().
                unsafe {
                    match *spec {
                        PrimitiveSpec::Box {
                            width_mm,
                            depth_mm,
                            height_mm,
                        } => {
                            dc_occt_make_box(o.x, o.y, o.z, width_mm, depth_mm, height_mm, &mut raw)
                        }
                        PrimitiveSpec::Cylinder {
                            radius_mm,
                            height_mm,
                            ..
                        } => dc_occt_make_cylinder(o.x, o.y, o.z, radius_mm, height_mm, &mut raw),
                        PrimitiveSpec::Sphere { radius_mm, .. } => {
                            dc_occt_make_sphere(o.x, o.y, o.z, radius_mm, &mut raw)
                        }
                        PrimitiveSpec::Cone {
                            base_radius_mm,
                            top_radius_mm,
                            height_mm,
                            ..
                        } => dc_occt_make_cone(
                            o.x,
                            o.y,
                            o.z,
                            base_radius_mm,
                            top_radius_mm,
                            height_mm,
                            &mut raw,
                        ),
                    }
                }
            }
            SolidRecipe::Extrude {
                profile_2d,
                circle_hint,
                plane,
                depth_mm,
            } => {
                let uv = flatten_uv(profile_2d);
                let (is_c, cx, cy, cr) = match *circle_hint {
                    Some(([x, y], r)) => (1, x, y, r),
                    None => (0, 0.0, 0.0, 0.0),
                };
                // SAFETY: slices live across the FFI call and lengths match.
                unsafe {
                    dc_occt_extrude_profile(
                        uv.as_ptr(),
                        profile_2d.len(),
                        is_c,
                        cx,
                        cy,
                        cr,
                        plane.origin_mm.as_ptr(),
                        plane.u_axis.as_ptr(),
                        plane.v_axis.as_ptr(),
                        plane.normal.as_ptr(),
                        *depth_mm,
                        &mut raw,
                    )
                }
            }
            SolidRecipe::Revolve {
                profile_2d,
                circle_hint,
                plane,
                axis_origin,
                axis_dir,
                angle_rad,
            } => {
                let uv = flatten_uv(profile_2d);
                let (is_c, cx, cy, cr) = match *circle_hint {
                    Some(([x, y], r)) => (1, x, y, r),
                    None => (0, 0.0, 0.0, 0.0),
                };
                // SAFETY: slices live across the FFI call and lengths match.
                unsafe {
                    dc_occt_revolve_profile(
                        uv.as_ptr(),
                        profile_2d.len(),
                        is_c,
                        cx,
                        cy,
                        cr,
                        plane.origin_mm.as_ptr(),
                        plane.u_axis.as_ptr(),
                        plane.v_axis.as_ptr(),
                        axis_origin.as_ptr(),
                        axis_dir.as_ptr(),
                        *angle_rad,
                        &mut raw,
                    )
                }
            }
            SolidRecipe::Boolean { kind, base, tool } => {
                let base_sh = Self::build_shape(base)?;
                let tool_sh = Self::build_shape(tool)?;
                let op_code = match kind {
                    BooleanKind::Union => 0,
                    BooleanKind::Subtract => 1,
                    BooleanKind::Intersect => 2,
                };
                let mut mod_cnt = 0u32;
                let mut del_cnt = 0u32;
                // SAFETY: base_sh and tool_sh are valid non-null OCCT handles.
                unsafe {
                    dc_occt_boolean(
                        op_code,
                        base_sh.0,
                        tool_sh.0,
                        &mut raw,
                        &mut mod_cnt,
                        &mut del_cnt,
                    )
                }
            }
            SolidRecipe::EdgeModify { base, edges, spec } => {
                let base_sh = Self::build_shape(base)?;
                let mids = edge_midpoints(edges);
                let mut gen_cnt = 0u32;
                // SAFETY: base_sh is valid and mids has 3 * edges.len() finite doubles.
                unsafe {
                    match *spec {
                        EdgeModifySpec::Fillet { radius_mm, .. } => dc_occt_fillet_edges(
                            base_sh.0,
                            mids.as_ptr(),
                            edges.len(),
                            radius_mm,
                            &mut raw,
                            &mut gen_cnt,
                        ),
                        EdgeModifySpec::Chamfer { distance_mm } => dc_occt_chamfer_edges(
                            base_sh.0,
                            mids.as_ptr(),
                            edges.len(),
                            distance_mm,
                            &mut raw,
                            &mut gen_cnt,
                        ),
                    }
                }
            }
        };

        if rc != DC_OCCT_OK || raw.is_null() {
            return Err(last_bridge_error(rc));
        }
        Ok(OwnedShape(raw))
    }
}

impl GeometryKernel for OcctKernel {
    fn backend_name(&self) -> &'static str {
        "occt-dynamic-ffi"
    }

    fn make_primitive(
        &self,
        feature_id: FeatureNodeId,
        spec: &PrimitiveSpec,
        origin_mm: Point3,
        color: [u8; 4],
        previous_refs: Option<&[TopoRef]>,
    ) -> Result<SolidData, KernelError> {
        Self::ensure_available()?;
        let solid =
            AnalyticalKernel.make_primitive(feature_id, spec, origin_mm, color, previous_refs)?;
        let _verified = Self::build_shape(&solid)?;
        Ok(solid)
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
        Self::ensure_available()?;
        let solid = AnalyticalKernel.extrude_loop(
            feature_id,
            profile_2d,
            circle_hint,
            plane,
            depth_mm,
            color,
        )?;
        let _verified = Self::build_shape(&solid)?;
        Ok(solid)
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
        Self::ensure_available()?;
        let solid = AnalyticalKernel.revolve_loop(
            feature_id,
            profile_2d,
            circle_hint,
            plane,
            axis_origin,
            axis_dir,
            angle_rad,
            color,
        )?;
        let _verified = Self::build_shape(&solid)?;
        Ok(solid)
    }

    fn boolean_op(
        &self,
        feature_id: FeatureNodeId,
        kind: BooleanKind,
        base: &SolidData,
        tool: &SolidData,
        color: [u8; 4],
    ) -> Result<SolidData, KernelError> {
        Self::ensure_available()?;
        let solid = AnalyticalKernel.boolean_op(feature_id, kind, base, tool, color)?;
        let _verified = Self::build_shape(&solid)?;
        Ok(solid)
    }

    fn modify_edges(
        &self,
        feature_id: FeatureNodeId,
        base: &SolidData,
        target_edges: &[TopoRef],
        spec: &EdgeModifySpec,
        color: [u8; 4],
    ) -> Result<SolidData, KernelError> {
        Self::ensure_available()?;
        let solid = AnalyticalKernel.modify_edges(feature_id, base, target_edges, spec, color)?;
        let _verified = Self::build_shape(&solid)?;
        Ok(solid)
    }

    fn mass_properties(&self, solid: &SolidData) -> Result<MassProperties, KernelError> {
        let shape = Self::build_shape(solid)?;
        let mut props = DcOcctMassProps::default();
        // SAFETY: valid opaque handle and mutable stack struct.
        let rc = unsafe { dc_occt_mass_properties(shape.0, &mut props) };
        if rc != DC_OCCT_OK {
            return Err(last_bridge_error(rc));
        }
        Ok(MassProperties {
            volume_mm3: props.volume_mm3,
            surface_area_mm2: props.surface_area_mm2,
            bbox_min: Point3 {
                x: props.bbox_min[0],
                y: props.bbox_min[1],
                z: props.bbox_min[2],
            },
            bbox_max: Point3 {
                x: props.bbox_max[0],
                y: props.bbox_max[1],
                z: props.bbox_max[2],
            },
            is_manifold: props.is_valid_brep == 1,
            euler_characteristic: 2,
        })
    }

    fn tessellate(&self, solid: &SolidData, deflection_mm: f64) -> Result<SolidMesh, KernelError> {
        let shape = Self::build_shape(solid)?;
        let mut counts = DcOcctMeshCounts::default();
        // SAFETY: valid opaque handle and mutable stack struct.
        let rc = unsafe { dc_occt_tessellate_counts(shape.0, deflection_mm, &mut counts) };
        if rc != DC_OCCT_OK {
            return Err(last_bridge_error(rc));
        }
        let v_count = counts.vertex_count as usize;
        let mut positions_f64 = vec![0.0_f64; v_count * 3];
        let mut normals_f64 = vec![0.0_f64; v_count * 3];
        let mut raw_face_indices = vec![0_u32; v_count];
        let mut tri_indices = vec![0_u32; counts.tri_index_count as usize];
        let mut edge_indices = vec![0_u32; counts.edge_index_count as usize];
        // SAFETY: all slices match the lengths reported immediately above.
        let rc2 = unsafe {
            dc_occt_tessellate_fill(
                shape.0,
                deflection_mm,
                positions_f64.as_mut_ptr(),
                positions_f64.len(),
                normals_f64.as_mut_ptr(),
                normals_f64.len(),
                raw_face_indices.as_mut_ptr(),
                raw_face_indices.len(),
                tri_indices.as_mut_ptr(),
                tri_indices.len(),
                edge_indices.as_mut_ptr(),
                edge_indices.len(),
            )
        };
        if rc2 != DC_OCCT_OK {
            return Err(last_bridge_error(rc2));
        }
        let face_refs: Vec<TopoRef> = solid
            .topo_refs
            .iter()
            .filter(|r| r.kind == dc_doc::TopoKind::Face)
            .cloned()
            .collect();
        let face_ids: Vec<u32> = raw_face_indices
            .into_iter()
            .map(|fi| {
                face_refs
                    .get(fi as usize)
                    .map(TopoRef::gpu_face_id)
                    .unwrap_or(fi.wrapping_add(1))
            })
            .collect();

        Ok(SolidMesh {
            shape_hash: solid.shape_hash,
            positions_f64,
            normals_f64,
            face_ids,
            tri_indices,
            edge_indices,
            topo_refs: solid.topo_refs.clone(),
        })
    }
}
