//! Persistent Topological Naming (`TopoRef`) + `BRepTools_History` mapping model.
//!
//! Mandatory invariant (`AGENTS.md` §4.9): every parametric 3D edge/face/vertex
//! reference must survive dimension changes instead of relying on raw transient array indices.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopoKind {
    Vertex,
    Edge,
    Face,
    Solid,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopoRole {
    TopCap,
    BottomCap,
    SideFace,
    CornerEdge,
    SeamEdge,
    Apex,
    Custom(String),
}

/// Persistent reference to a topological sub-shape produced by a parametric feature.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TopoRef {
    pub feature_id: Uuid,
    pub kind: TopoKind,
    pub role: TopoRole,
    pub local_index: u32,
    /// Deterministic 64-bit FNV-1a signature over `(feature_id, kind, role, local_index)`.
    pub signature_hash: u64,
}

impl TopoRef {
    pub fn new(feature_id: Uuid, kind: TopoKind, role: TopoRole, local_index: u32) -> Self {
        let signature_hash = compute_topo_signature(feature_id, kind, &role, local_index);
        Self {
            feature_id,
            kind,
            role,
            local_index,
            signature_hash,
        }
    }

    /// Compact 32-bit face ID suitable for GPU vertex attributes & BVH picking.
    pub fn gpu_face_id(&self) -> u32 {
        (self.signature_hash ^ (self.signature_hash >> 32)) as u32
    }
}

/// Deterministic FNV-1a 64-bit hash (stable across platforms and Rust versions).
pub fn compute_topo_signature(
    feature_id: Uuid,
    kind: TopoKind,
    role: &TopoRole,
    local_index: u32,
) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    mix(feature_id.as_bytes());
    mix(&[match kind {
        TopoKind::Vertex => 1,
        TopoKind::Edge => 2,
        TopoKind::Face => 3,
        TopoKind::Solid => 4,
    }]);
    match role {
        TopoRole::TopCap => mix(b"top_cap"),
        TopoRole::BottomCap => mix(b"bottom_cap"),
        TopoRole::SideFace => mix(b"side_face"),
        TopoRole::CornerEdge => mix(b"corner_edge"),
        TopoRole::SeamEdge => mix(b"seam_edge"),
        TopoRole::Apex => mix(b"apex"),
        TopoRole::Custom(s) => mix(s.as_bytes()),
    }
    mix(&local_index.to_le_bytes());
    h
}

/// Transition kind emitted by Open CASCADE `BRepTools_History` (or analytical kernel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryTransition {
    Modified,
    Generated,
    Deleted,
}

/// One history record mapping a source `TopoRef` into zero or more successor `TopoRef`s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub from_ref: TopoRef,
    pub transition: HistoryTransition,
    pub to_refs: Vec<TopoRef>,
}

/// History table recording `BRepTools_History` transitions for a single feature rebuild.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryMapping {
    pub entries: Vec<HistoryEntry>,
}

impl HistoryMapping {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(
        &mut self,
        from_ref: TopoRef,
        transition: HistoryTransition,
        to_refs: Vec<TopoRef>,
    ) {
        self.entries.push(HistoryEntry {
            from_ref,
            transition,
            to_refs,
        });
    }

    /// Resolve a persistent `TopoRef` after a rebuild:
    /// 1. Exact `BRepTools_History` entry (`Modified`/`Generated`) match by signature hash.
    /// 2. If marked `Deleted`, returns `None` explicitly (never silently rebinds).
    /// 3. Role + kind + local_index fallback match among available shapes of the same feature.
    pub fn resolve<'a>(
        &'a self,
        target: &TopoRef,
        current_shapes: &'a [TopoRef],
    ) -> Option<&'a TopoRef> {
        for entry in self.entries.iter().rev() {
            if entry.from_ref.signature_hash == target.signature_hash {
                if entry.transition == HistoryTransition::Deleted {
                    return None;
                }
                if let Some(first_to) = entry.to_refs.first() {
                    if let Some(found) = current_shapes
                        .iter()
                        .find(|s| s.signature_hash == first_to.signature_hash)
                    {
                        return Some(found);
                    }
                }
            }
        }
        // Fallback: exact semantic identity (feature_id + kind + role + local_index)
        current_shapes.iter().find(|s| {
            s.feature_id == target.feature_id
                && s.kind == target.kind
                && s.role == target.role
                && s.local_index == target.local_index
        })
    }
}
