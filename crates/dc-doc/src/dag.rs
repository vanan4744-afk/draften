//! Parametric Document DAG with cycle rejection and incremental dirty-set recomputation.
//!
//! Mandatory invariant (`AGENTS.md` §4.10): feature trees and cross-feature dependencies
//! are represented as a Directed Acyclic Graph (DAG) so editing a single parameter only
//! recomputes downstream impacted nodes.

use crate::sketch::SketchData;
use crate::topo_ref::TopoRef;
use dc_math::Point3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use thiserror::Error;
use uuid::Uuid;

/// Stable identifier for a node in [`FeatureDag`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FeatureNodeId(pub Uuid);

impl FeatureNodeId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for FeatureNodeId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum DagError {
    #[error("unknown DAG node: {0:?}")]
    UnknownNode(FeatureNodeId),
    #[error("adding dependency would introduce a cycle in the document DAG")]
    CycleDetected,
    #[error("invalid primitive dimension: {0}")]
    InvalidDimension(&'static str),
    #[error("non-finite position coordinate")]
    NonFinitePosition,
}

/// Parametric 3D solid primitive specifications (internal units: `mm`, `f64`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum PrimitiveSpec {
    Box {
        width_mm: f64,
        depth_mm: f64,
        height_mm: f64,
    },
    Cylinder {
        radius_mm: f64,
        height_mm: f64,
        #[serde(default = "default_cyl_segments")]
        segments: u32,
    },
    Sphere {
        radius_mm: f64,
        #[serde(default = "default_sphere_rings")]
        rings: u32,
        #[serde(default = "default_cyl_segments")]
        segments: u32,
    },
    Cone {
        base_radius_mm: f64,
        #[serde(default)]
        top_radius_mm: f64,
        height_mm: f64,
        #[serde(default = "default_cyl_segments")]
        segments: u32,
    },
}

fn default_cyl_segments() -> u32 {
    32
}

fn default_sphere_rings() -> u32 {
    16
}

impl PrimitiveSpec {
    pub fn validate(&self) -> Result<(), DagError> {
        match *self {
            Self::Box {
                width_mm,
                depth_mm,
                height_mm,
            } => {
                if !width_mm.is_finite() || width_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("box width_mm must be > 0"));
                }
                if !depth_mm.is_finite() || depth_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("box depth_mm must be > 0"));
                }
                if !height_mm.is_finite() || height_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("box height_mm must be > 0"));
                }
            }
            Self::Cylinder {
                radius_mm,
                height_mm,
                segments,
            } => {
                if !radius_mm.is_finite() || radius_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("cylinder radius_mm must be > 0"));
                }
                if !height_mm.is_finite() || height_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("cylinder height_mm must be > 0"));
                }
                if segments < 6 {
                    return Err(DagError::InvalidDimension("cylinder segments must be >= 6"));
                }
            }
            Self::Sphere {
                radius_mm,
                rings,
                segments,
            } => {
                if !radius_mm.is_finite() || radius_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("sphere radius_mm must be > 0"));
                }
                if rings < 4 || segments < 6 {
                    return Err(DagError::InvalidDimension("sphere rings>=4, segments>=6"));
                }
            }
            Self::Cone {
                base_radius_mm,
                top_radius_mm,
                height_mm,
                segments,
            } => {
                if !base_radius_mm.is_finite() || base_radius_mm <= 0.0 {
                    return Err(DagError::InvalidDimension(
                        "cone base_radius_mm must be > 0",
                    ));
                }
                if !top_radius_mm.is_finite() || top_radius_mm < 0.0 {
                    return Err(DagError::InvalidDimension(
                        "cone top_radius_mm must be >= 0",
                    ));
                }
                if !height_mm.is_finite() || height_mm <= 0.0 {
                    return Err(DagError::InvalidDimension("cone height_mm must be > 0"));
                }
                if segments < 6 {
                    return Err(DagError::InvalidDimension("cone segments must be >= 6"));
                }
            }
        }
        Ok(())
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Box { .. } => "Box",
            Self::Cylinder { .. } => "Cylinder",
            Self::Sphere { .. } => "Sphere",
            Self::Cone { .. } => "Cone",
        }
    }

    pub fn deterministic_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |bytes: &[u8]| {
            for &b in bytes {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0100_0000_01b3);
            }
        };
        match *self {
            Self::Box {
                width_mm,
                depth_mm,
                height_mm,
            } => {
                mix(b"box");
                mix(&width_mm.to_bits().to_le_bytes());
                mix(&depth_mm.to_bits().to_le_bytes());
                mix(&height_mm.to_bits().to_le_bytes());
            }
            Self::Cylinder {
                radius_mm,
                height_mm,
                segments,
            } => {
                mix(b"cyl");
                mix(&radius_mm.to_bits().to_le_bytes());
                mix(&height_mm.to_bits().to_le_bytes());
                mix(&segments.to_le_bytes());
            }
            Self::Sphere {
                radius_mm,
                rings,
                segments,
            } => {
                mix(b"sph");
                mix(&radius_mm.to_bits().to_le_bytes());
                mix(&rings.to_le_bytes());
                mix(&segments.to_le_bytes());
            }
            Self::Cone {
                base_radius_mm,
                top_radius_mm,
                height_mm,
                segments,
            } => {
                mix(b"con");
                mix(&base_radius_mm.to_bits().to_le_bytes());
                mix(&top_radius_mm.to_bits().to_le_bytes());
                mix(&height_mm.to_bits().to_le_bytes());
                mix(&segments.to_le_bytes());
            }
        }
        h
    }
}

/// Kind of parametric node inside [`FeatureDag`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "node_type", rename_all = "snake_case")]
pub enum DagNodeKind {
    Parameter {
        value_mm: f64,
    },
    SolidPrimitive {
        primitive: PrimitiveSpec,
        #[serde(default)]
        origin_mm: Point3,
        #[serde(default)]
        color: [u8; 4],
    },
    ReferenceFeature {
        target: TopoRef,
    },
    SketchFeature {
        sketch: SketchData,
    },
}

/// Single feature node stored inside the Document DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FeatureNode {
    pub id: FeatureNodeId,
    pub name: String,
    pub kind: DagNodeKind,
    #[serde(default)]
    pub depends_on: Vec<FeatureNodeId>,
    #[serde(default)]
    pub visible: bool,
    #[serde(default = "default_true")]
    pub dirty: bool,
    #[serde(default)]
    pub eval_count: u64,
}

fn default_true() -> bool {
    true
}

/// Document DAG managing feature dependencies and incremental dirty-set evaluation.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FeatureDag {
    #[serde(default)]
    pub nodes: BTreeMap<FeatureNodeId, FeatureNode>,
    #[serde(default)]
    pub order: Vec<FeatureNodeId>,
    #[serde(default)]
    pub total_recomputes: u64,
}

impl FeatureDag {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(
        &mut self,
        id: FeatureNodeId,
        name: impl Into<String>,
        kind: DagNodeKind,
        depends_on: Vec<FeatureNodeId>,
    ) -> Result<(), DagError> {
        for dep in &depends_on {
            if !self.nodes.contains_key(dep) {
                return Err(DagError::UnknownNode(*dep));
            }
        }
        if let DagNodeKind::SolidPrimitive {
            primitive,
            origin_mm,
            ..
        } = &kind
        {
            primitive.validate()?;
            if !origin_mm.x.is_finite() || !origin_mm.y.is_finite() || !origin_mm.z.is_finite() {
                return Err(DagError::NonFinitePosition);
            }
        }

        let node = FeatureNode {
            id,
            name: name.into(),
            kind,
            depends_on,
            visible: true,
            dirty: true,
            eval_count: 0,
        };
        self.nodes.insert(id, node);
        if !self.order.contains(&id) {
            self.order.push(id);
        }
        if let Err(err) = self.topo_order() {
            self.nodes.remove(&id);
            self.order.retain(|x| *x != id);
            return Err(err);
        }
        Ok(())
    }

    pub fn add_dependency(
        &mut self,
        node_id: FeatureNodeId,
        depends_on: FeatureNodeId,
    ) -> Result<(), DagError> {
        if !self.nodes.contains_key(&node_id) {
            return Err(DagError::UnknownNode(node_id));
        }
        if !self.nodes.contains_key(&depends_on) {
            return Err(DagError::UnknownNode(depends_on));
        }
        if node_id == depends_on {
            return Err(DagError::CycleDetected);
        }
        if let Some(node) = self.nodes.get_mut(&node_id) {
            if !node.depends_on.contains(&depends_on) {
                node.depends_on.push(depends_on);
            }
        }
        if let Err(err) = self.topo_order() {
            if let Some(node) = self.nodes.get_mut(&node_id) {
                node.depends_on.retain(|d| *d != depends_on);
            }
            return Err(err);
        }
        self.mark_dirty_with_dependents(node_id);
        Ok(())
    }

    pub fn remove_node(&mut self, id: FeatureNodeId) -> Option<FeatureNode> {
        let removed = self.nodes.remove(&id)?;
        self.order.retain(|x| *x != id);
        for node in self.nodes.values_mut() {
            if node.depends_on.contains(&id) {
                node.depends_on.retain(|d| *d != id);
                node.dirty = true;
            }
        }
        Some(removed)
    }

    pub fn mark_dirty_with_dependents(&mut self, root: FeatureNodeId) {
        let mut queue = VecDeque::new();
        let mut visited = BTreeSet::new();
        queue.push_back(root);
        visited.insert(root);
        while let Some(cur) = queue.pop_front() {
            if let Some(n) = self.nodes.get_mut(&cur) {
                n.dirty = true;
            }
            let children: Vec<FeatureNodeId> = self
                .nodes
                .values()
                .filter(|n| n.depends_on.contains(&cur))
                .map(|n| n.id)
                .collect();
            for ch in children {
                if visited.insert(ch) {
                    queue.push_back(ch);
                }
            }
        }
    }

    /// Update a primitive spec and mark only it + downstream dependents dirty.
    pub fn update_primitive(
        &mut self,
        id: FeatureNodeId,
        new_spec: PrimitiveSpec,
        new_origin: Option<Point3>,
    ) -> Result<(), DagError> {
        new_spec.validate()?;
        if let Some(o) = new_origin {
            if !o.x.is_finite() || !o.y.is_finite() || !o.z.is_finite() {
                return Err(DagError::NonFinitePosition);
            }
        }
        let node = self.nodes.get_mut(&id).ok_or(DagError::UnknownNode(id))?;
        if let DagNodeKind::SolidPrimitive {
            primitive,
            origin_mm,
            ..
        } = &mut node.kind
        {
            *primitive = new_spec;
            if let Some(o) = new_origin {
                *origin_mm = o;
            }
        }
        self.mark_dirty_with_dependents(id);
        Ok(())
    }

    /// Update a parameter value and mark only downstream dependents dirty.
    pub fn set_parameter(&mut self, id: FeatureNodeId, value_mm: f64) -> Result<(), DagError> {
        if !value_mm.is_finite() {
            return Err(DagError::NonFinitePosition);
        }
        let node = self.nodes.get_mut(&id).ok_or(DagError::UnknownNode(id))?;
        if let DagNodeKind::Parameter { value_mm: v } = &mut node.kind {
            *v = value_mm;
        }
        self.mark_dirty_with_dependents(id);
        Ok(())
    }

    /// Update a parametric sketch feature and mark only it + downstream dependents dirty.
    pub fn update_sketch(
        &mut self,
        id: FeatureNodeId,
        new_sketch: SketchData,
    ) -> Result<(), DagError> {
        let node = self.nodes.get_mut(&id).ok_or(DagError::UnknownNode(id))?;
        if let DagNodeKind::SketchFeature { sketch } = &mut node.kind {
            *sketch = new_sketch;
        }
        self.mark_dirty_with_dependents(id);
        Ok(())
    }

    /// Deterministic topological order (Kahn's algorithm); returns `CycleDetected` on cycles.
    pub fn topo_order(&self) -> Result<Vec<FeatureNodeId>, DagError> {
        let mut indegree: BTreeMap<FeatureNodeId, usize> = BTreeMap::new();
        let mut children: BTreeMap<FeatureNodeId, Vec<FeatureNodeId>> = BTreeMap::new();

        for id in self.nodes.keys() {
            indegree.insert(*id, 0);
            children.insert(*id, Vec::new());
        }
        for node in self.nodes.values() {
            for dep in &node.depends_on {
                if self.nodes.contains_key(dep) {
                    if let Some(d) = indegree.get_mut(&node.id) {
                        *d += 1;
                    }
                    if let Some(ch) = children.get_mut(dep) {
                        ch.push(node.id);
                    }
                }
            }
        }

        let mut ready: VecDeque<FeatureNodeId> = indegree
            .iter()
            .filter_map(|(id, deg)| (*deg == 0).then_some(*id))
            .collect();
        let mut sorted = Vec::with_capacity(self.nodes.len());

        while let Some(id) = ready.pop_front() {
            sorted.push(id);
            if let Some(ch_list) = children.get(&id) {
                for ch in ch_list {
                    if let Some(d) = indegree.get_mut(ch) {
                        *d = d.saturating_sub(1);
                        if *d == 0 {
                            ready.push_back(*ch);
                        }
                    }
                }
            }
        }

        if sorted.len() != self.nodes.len() {
            return Err(DagError::CycleDetected);
        }
        Ok(sorted)
    }

    /// Incrementally recompute ONLY dirty nodes in topological order.
    pub fn recompute_dirty(&mut self) -> Result<Vec<FeatureNodeId>, DagError> {
        let sorted = self.topo_order()?;
        let mut evaluated = Vec::new();
        for id in sorted {
            let is_dirty = self.nodes.get(&id).map(|n| n.dirty).unwrap_or(false);
            if is_dirty {
                if let Some(n) = self.nodes.get_mut(&id) {
                    n.dirty = false;
                    n.eval_count += 1;
                }
                self.total_recomputes += 1;
                evaluated.push(id);
            }
        }
        Ok(evaluated)
    }

    pub fn visible_primitives(&self) -> Vec<&FeatureNode> {
        self.order
            .iter()
            .filter_map(|id| self.nodes.get(id))
            .filter(|n| n.visible && matches!(n.kind, DagNodeKind::SolidPrimitive { .. }))
            .collect()
    }
}
