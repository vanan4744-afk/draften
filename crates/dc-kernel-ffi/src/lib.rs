//! Isolated 3D B-Rep / solid geometry kernel abstraction (`AGENTS.md` §4.7).
//!
//! Default builds use [`AnalyticalKernel`] (100% safe pure Rust, `f64`, zero OCCT
//! dependency) so core tests and Android stay lightweight and fast.
//! Enabling `--features occt` activates the dynamic C ABI bridge to
//! `native/occt-bridge` (LGPL-2.1, `try/catch` boundary, `BRepCheck_Analyzer`).

#![cfg_attr(not(feature = "occt"), forbid(unsafe_code))]

pub mod analytical;
#[cfg(feature = "occt")]
pub mod ffi;

pub use analytical::{compute_mesh_properties, verify_manifold, AnalyticalKernel, ManifoldReport};

use dc_doc::{FeatureNodeId, HistoryMapping, PrimitiveSpec, TopoRef};
use dc_math::Point3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("invalid primitive specification: {0}")]
    InvalidSpec(#[from] dc_doc::DagError),
    #[error("operation requires OCCT backend (--features occt), unavailable on current build")]
    UnsupportedBackend(&'static str),
    #[error("OCCT bridge failed: {0}")]
    BridgeFailure(String),
    #[error("geometry check failed (BRepCheck / manifoldness): {0}")]
    InvalidSolid(String),
}

/// Verified solid mass & topological properties computed in `f64` (`mm`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MassProperties {
    pub volume_mm3: f64,
    pub surface_area_mm2: f64,
    pub bbox_min: Point3,
    pub bbox_max: Point3,
    pub is_manifold: bool,
    pub euler_characteristic: i64,
}

/// Solid handle carrying persistent `TopoRef` metadata & history mapping.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidData {
    pub feature_id: FeatureNodeId,
    pub spec: PrimitiveSpec,
    pub origin_mm: Point3,
    pub color: [u8; 4],
    pub shape_hash: u64,
    pub topo_refs: Vec<TopoRef>,
    pub history: HistoryMapping,
}

/// World-space `f64` triangle + sharp-edge mesh emitted by a [`GeometryKernel`].
#[derive(Debug, Clone, PartialEq)]
pub struct SolidMesh {
    pub shape_hash: u64,
    /// Flat `[x0, y0, z0, x1, y1, z1, ...]` in `f64` millimeters.
    pub positions_f64: Vec<f64>,
    /// Flat `[nx0, ny0, nz0, ...]` unit outward normals in `f64`.
    pub normals_f64: Vec<f64>,
    /// Persistent GPU face ID per vertex (derived from `TopoRef::gpu_face_id()`).
    pub face_ids: Vec<u32>,
    /// Triangle index triplets (`len % 3 == 0`).
    pub tri_indices: Vec<u32>,
    /// Sharp feature / silhouette line-segment index pairs (`len % 2 == 0`).
    pub edge_indices: Vec<u32>,
    /// Solid `TopoRef`s backing this mesh.
    pub topo_refs: Vec<TopoRef>,
}

impl SolidMesh {
    pub fn vertex_count(&self) -> usize {
        self.positions_f64.len() / 3
    }

    pub fn triangle_count(&self) -> usize {
        self.tri_indices.len() / 3
    }
}

/// Unified trait isolating every 3D geometry kernel backend.
pub trait GeometryKernel: Send + Sync {
    fn backend_name(&self) -> &'static str;

    fn make_primitive(
        &self,
        feature_id: FeatureNodeId,
        spec: &PrimitiveSpec,
        origin_mm: Point3,
        color: [u8; 4],
        previous_refs: Option<&[TopoRef]>,
    ) -> Result<SolidData, KernelError>;

    fn mass_properties(&self, solid: &SolidData) -> Result<MassProperties, KernelError>;

    fn tessellate(&self, solid: &SolidData, deflection_mm: f64) -> Result<SolidMesh, KernelError>;
}

/// Thread-safe tessellation cache keyed by deterministic shape hash (`(shape_hash, feature_id)`).
#[derive(Debug, Default)]
pub struct TessellationCache {
    inner: Mutex<CacheState>,
}

#[derive(Debug, Default)]
struct CacheState {
    entries: HashMap<u64, Arc<SolidMesh>>,
    hits: u64,
    misses: u64,
}

impl TessellationCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get_or_tessellate(
        &self,
        kernel: &dyn GeometryKernel,
        solid: &SolidData,
        deflection_mm: f64,
    ) -> Result<Arc<SolidMesh>, KernelError> {
        let key = combine_cache_key(solid.shape_hash, solid.feature_id, solid.origin_mm);
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(hit) = guard.entries.get(&key).cloned() {
                guard.hits += 1;
                return Ok(hit);
            }
        }
        let mesh = Arc::new(kernel.tessellate(solid, deflection_mm)?);
        if let Ok(mut guard) = self.inner.lock() {
            guard.misses += 1;
            // Simple bounded cap to prevent unbounded RAM growth on long sessions
            if guard.entries.len() >= 256 {
                guard.entries.clear();
            }
            guard.entries.insert(key, Arc::clone(&mesh));
        }
        Ok(mesh)
    }

    pub fn stats(&self) -> (u64, u64, usize) {
        self.inner
            .lock()
            .map(|g| (g.hits, g.misses, g.entries.len()))
            .unwrap_or((0, 0, 0))
    }
}

fn combine_cache_key(shape_hash: u64, feature_id: FeatureNodeId, origin: Point3) -> u64 {
    let mut h = shape_hash ^ 0x9e37_79b9_7f4a_7c15;
    for b in feature_id.0.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    for v in [origin.x, origin.y, origin.z] {
        for b in v.to_bits().to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}
