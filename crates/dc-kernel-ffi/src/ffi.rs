//! Optional FFI bindings to `native/occt-bridge` (`--features occt`).
//!
//! All `unsafe` C ABI calls are isolated strictly inside this module
//! (`AGENTS.md` §4.7) and checked against `DcOcctStatus` codes (`try/catch`
//! enforced on the C++ side).

use crate::{GeometryKernel, KernelError, MassProperties, SolidData, SolidMesh};
use dc_doc::{FeatureNodeId, HistoryMapping, PrimitiveSpec, TopoRef};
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
            // SAFETY: pointer originated from dc_occt_make_* and is freed once here.
            unsafe { dc_occt_free_shape(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

/// Optional Open CASCADE backend wrapper communicating strictly over C ABI.
#[derive(Debug, Default)]
pub struct OcctKernel;

impl OcctKernel {
    pub fn is_runtime_available() -> bool {
        // SAFETY: side-effect-free query returning 0 or 1.
        unsafe { dc_occt_is_available() == 1 }
    }

    fn build_shape(solid: &SolidData) -> Result<OwnedShape, KernelError> {
        let mut raw: *mut DcOcctShape = ptr::null_mut();
        let o = solid.origin_mm;
        // SAFETY: valid pointers and finite f64 inputs (validated by spec.validate()).
        let rc = unsafe {
            match solid.spec {
                PrimitiveSpec::Box {
                    width_mm,
                    depth_mm,
                    height_mm,
                } => dc_occt_make_box(o.x, o.y, o.z, width_mm, depth_mm, height_mm, &mut raw),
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
        _previous_refs: Option<&[TopoRef]>,
    ) -> Result<SolidData, KernelError> {
        spec.validate()?;
        if !Self::is_runtime_available() {
            return Err(KernelError::UnsupportedBackend("occt"));
        }
        let solid = SolidData {
            feature_id,
            spec: spec.clone(),
            origin_mm,
            color,
            shape_hash: spec.deterministic_hash(),
            topo_refs: Vec::new(),
            history: HistoryMapping::new(),
        };
        // Eagerly validate creation via BRepCheck_Analyzer on the C++ side.
        let _shape = Self::build_shape(&solid)?;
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
        let mut face_ids = vec![0_u32; v_count];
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
                face_ids.as_mut_ptr(),
                face_ids.len(),
                tri_indices.as_mut_ptr(),
                tri_indices.len(),
                edge_indices.as_mut_ptr(),
                edge_indices.len(),
            )
        };
        if rc2 != DC_OCCT_OK {
            return Err(last_bridge_error(rc2));
        }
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
