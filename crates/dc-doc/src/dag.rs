//! Parametric Document DAG with cycle rejection and incremental dirty-set recomputation.
//!
//! Mandatory invariant (`AGENTS.md` §4.10): feature trees and cross-feature dependencies
//! are represented as a Directed Acyclic Graph (DAG) so editing a single parameter only
//! recomputes downstream impacted nodes.

use crate::sketch::{SketchData, SketchPlane};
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
    #[error("invalid parametric feature specification: {0}")]
    InvalidFeature(&'static str),
    #[error("non-finite position coordinate")]
    NonFinitePosition,
}

/// Extrude operation mode (`Pad` adds material or starts a new body; `Cut` subtracts from target).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExtrudeOp {
    #[default]
    Pad,
    Cut,
}

/// Revolution axis for [`DagNodeKind::RevolveFeature`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(tag = "axis_type", rename_all = "snake_case")]
pub enum RevolveAxis {
    /// Revolve around the sketch local V (+Y) axis passing through the sketch plane origin.
    #[default]
    SketchY,
    /// Revolve around the sketch local U (+X) axis passing through the sketch plane origin.
    SketchX,
    /// Revolve around an arbitrary 3D world-space axis (`mm`, non-zero direction).
    Custom {
        origin_mm: Point3,
        direction: [f64; 3],
    },
}

/// Solid Boolean operation kind (`Union`, `Subtract`, `Intersect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BooleanKind {
    Union,
    Subtract,
    Intersect,
}

/// Edge modification specification (`Fillet` or symmetric `Chamfer`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "modify_type", rename_all = "snake_case")]
pub enum EdgeModifySpec {
    Fillet {
        radius_mm: f64,
        #[serde(default = "default_fillet_segments")]
        segments: u32,
    },
    Chamfer {
        distance_mm: f64,
    },
}

fn default_fillet_segments() -> u32 {
    6
}

impl EdgeModifySpec {
    pub fn validate(&self) -> Result<(), DagError> {
        match *self {
            Self::Fillet {
                radius_mm,
                segments,
            } => {
                if !radius_mm.is_finite() || radius_mm <= 0.0 {
                    return Err(DagError::InvalidFeature("fillet radius_mm must be > 0"));
                }
                if segments < 1 {
                    return Err(DagError::InvalidFeature("fillet segments must be >= 1"));
                }
            }
            Self::Chamfer { distance_mm } => {
                if !distance_mm.is_finite() || distance_mm <= 0.0 {
                    return Err(DagError::InvalidFeature("chamfer distance_mm must be > 0"));
                }
            }
        }
        Ok(())
    }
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

fn default_feature_color() -> [u8; 4] {
    [120, 148, 178, 255]
}

fn default_tau() -> f64 {
    std::f64::consts::TAU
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
    ExtrudeFeature {
        sketch_node: FeatureNodeId,
        #[serde(default)]
        loop_index: usize,
        depth_mm: f64,
        #[serde(default)]
        op: ExtrudeOp,
        #[serde(default)]
        target_solid: Option<FeatureNodeId>,
        #[serde(default = "default_feature_color")]
        color: [u8; 4],
    },
    RevolveFeature {
        sketch_node: FeatureNodeId,
        #[serde(default)]
        loop_index: usize,
        #[serde(default)]
        axis: RevolveAxis,
        #[serde(default = "default_tau")]
        angle_rad: f64,
        #[serde(default = "default_feature_color")]
        color: [u8; 4],
    },
    BooleanFeature {
        kind: BooleanKind,
        base_solid: FeatureNodeId,
        tool_solid: FeatureNodeId,
        #[serde(default = "default_feature_color")]
        color: [u8; 4],
    },
    EdgeModifyFeature {
        target_solid: FeatureNodeId,
        #[serde(default)]
        target_edges: Vec<TopoRef>,
        spec: EdgeModifySpec,
        #[serde(default = "default_feature_color")]
        color: [u8; 4],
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
    #[serde(default)]
    pub suppressed: bool,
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
    /// Optional rollback bar cutoff index into `order` (`Some(k)` evaluates only `order[..k]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback_index: Option<usize>,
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
        mut depends_on: Vec<FeatureNodeId>,
    ) -> Result<(), DagError> {
        let mut push_dep = |dep: FeatureNodeId| {
            if !depends_on.contains(&dep) {
                depends_on.push(dep);
            }
        };

        match &kind {
            DagNodeKind::SolidPrimitive {
                primitive,
                origin_mm,
                ..
            } => {
                primitive.validate()?;
                if !origin_mm.x.is_finite() || !origin_mm.y.is_finite() || !origin_mm.z.is_finite()
                {
                    return Err(DagError::NonFinitePosition);
                }
            }
            DagNodeKind::SketchFeature { sketch } => {
                if let SketchPlane::PlanarFace { target, .. } = &sketch.plane {
                    let parent = FeatureNodeId(target.feature_id);
                    if self.nodes.contains_key(&parent) {
                        push_dep(parent);
                    }
                }
            }
            DagNodeKind::ExtrudeFeature {
                sketch_node,
                depth_mm,
                op,
                target_solid,
                ..
            } => {
                if !depth_mm.is_finite() || *depth_mm <= 0.0 {
                    return Err(DagError::InvalidFeature("extrude depth_mm must be > 0"));
                }
                if !self.nodes.contains_key(sketch_node) {
                    return Err(DagError::UnknownNode(*sketch_node));
                }
                push_dep(*sketch_node);
                if *op == ExtrudeOp::Cut && target_solid.is_none() {
                    return Err(DagError::InvalidFeature(
                        "extrude cut requires target_solid",
                    ));
                }
                if let Some(target) = target_solid {
                    if !self.nodes.contains_key(target) {
                        return Err(DagError::UnknownNode(*target));
                    }
                    push_dep(*target);
                }
            }
            DagNodeKind::RevolveFeature {
                sketch_node,
                axis,
                angle_rad,
                ..
            } => {
                if !angle_rad.is_finite()
                    || *angle_rad <= 0.0
                    || *angle_rad > std::f64::consts::TAU + 1e-6
                {
                    return Err(DagError::InvalidFeature(
                        "revolve angle_rad must be in (0, 2*pi]",
                    ));
                }
                if let RevolveAxis::Custom {
                    origin_mm,
                    direction,
                } = axis
                {
                    if !origin_mm.x.is_finite()
                        || !origin_mm.y.is_finite()
                        || !origin_mm.z.is_finite()
                    {
                        return Err(DagError::NonFinitePosition);
                    }
                    let d2 = direction[0] * direction[0]
                        + direction[1] * direction[1]
                        + direction[2] * direction[2];
                    if !d2.is_finite() || d2 <= 1e-18 {
                        return Err(DagError::InvalidFeature(
                            "revolve custom axis direction must be non-zero",
                        ));
                    }
                }
                if !self.nodes.contains_key(sketch_node) {
                    return Err(DagError::UnknownNode(*sketch_node));
                }
                push_dep(*sketch_node);
            }
            DagNodeKind::BooleanFeature {
                base_solid,
                tool_solid,
                ..
            } => {
                if base_solid == tool_solid {
                    return Err(DagError::InvalidFeature(
                        "boolean base_solid and tool_solid must differ",
                    ));
                }
                if !self.nodes.contains_key(base_solid) {
                    return Err(DagError::UnknownNode(*base_solid));
                }
                if !self.nodes.contains_key(tool_solid) {
                    return Err(DagError::UnknownNode(*tool_solid));
                }
                push_dep(*base_solid);
                push_dep(*tool_solid);
            }
            DagNodeKind::EdgeModifyFeature {
                target_solid,
                target_edges,
                spec,
                ..
            } => {
                spec.validate()?;
                if !self.nodes.contains_key(target_solid) {
                    return Err(DagError::UnknownNode(*target_solid));
                }
                push_dep(*target_solid);
                for edge_ref in target_edges {
                    let owner = FeatureNodeId(edge_ref.feature_id);
                    if self.nodes.contains_key(&owner) {
                        push_dep(owner);
                    }
                }
            }
            DagNodeKind::Parameter { value_mm } => {
                if !value_mm.is_finite() {
                    return Err(DagError::NonFinitePosition);
                }
            }
            DagNodeKind::ReferenceFeature { .. } => {}
        }

        for dep in &depends_on {
            if !self.nodes.contains_key(dep) {
                return Err(DagError::UnknownNode(*dep));
            }
        }

        let node = FeatureNode {
            id,
            name: name.into(),
            kind,
            depends_on,
            visible: true,
            suppressed: false,
            dirty: true,
            eval_count: 0,
        };
        self.nodes.insert(id, node);
        if !self.order.contains(&id) {
            if let Some(rb) = self.rollback_index {
                let pos = rb.min(self.order.len());
                self.order.insert(pos, id);
                self.rollback_index = Some(pos + 1);
            } else {
                self.order.push(id);
            }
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

    /// Update an extrude feature's depth (`mm`) and mark only it + downstream dependents dirty.
    pub fn update_extrude(&mut self, id: FeatureNodeId, new_depth_mm: f64) -> Result<(), DagError> {
        if !new_depth_mm.is_finite() || new_depth_mm <= 0.0 {
            return Err(DagError::InvalidFeature("extrude depth_mm must be > 0"));
        }
        let node = self.nodes.get_mut(&id).ok_or(DagError::UnknownNode(id))?;
        if let DagNodeKind::ExtrudeFeature { depth_mm, .. } = &mut node.kind {
            *depth_mm = new_depth_mm;
        } else {
            return Err(DagError::InvalidFeature("node is not an ExtrudeFeature"));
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

    pub fn set_suppressed(
        &mut self,
        id: FeatureNodeId,
        suppressed: bool,
    ) -> Result<bool, DagError> {
        let prev = {
            let node = self.nodes.get_mut(&id).ok_or(DagError::UnknownNode(id))?;
            let prev = node.suppressed;
            node.suppressed = suppressed;
            prev
        };
        self.mark_dirty_with_dependents(id);
        Ok(prev)
    }

    pub fn set_rollback(&mut self, index: Option<usize>) -> Option<usize> {
        let prev = self.rollback_index;
        let clamped = index.filter(|&idx| idx < self.order.len());
        if prev != clamped {
            self.rollback_index = clamped;
            self.total_recomputes += 1;
        }
        prev
    }

    pub fn is_rolled_back(&self, id: FeatureNodeId) -> bool {
        let Some(limit) = self.rollback_index else {
            return false;
        };
        self.order
            .iter()
            .position(|x| *x == id)
            .map(|pos| pos >= limit)
            .unwrap_or(false)
    }

    pub fn visible_primitives(&self) -> Vec<&FeatureNode> {
        let limit = self.rollback_index.unwrap_or(self.order.len());
        self.order
            .iter()
            .take(limit)
            .filter_map(|id| self.nodes.get(id))
            .filter(|n| {
                n.visible && !n.suppressed && matches!(n.kind, DagNodeKind::SolidPrimitive { .. })
            })
            .collect()
    }
}
