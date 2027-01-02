//! Lightweight AABB Bounding Volume Hierarchy (BVH) for fast 3D ray-mesh picking.
//!
//! Operates directly on `f32` origin-relative [`BinaryMeshPacket`] triangles with
//! `f64` Möller–Trumbore intersection math for numerical robustness.

use crate::mesh_packet::build_packet_from_bodies;
use crate::BinaryMeshPacket;
use dc_doc::{Document, TopoRef};
use dc_kernel_ffi::{evaluate_dag_solids, GeometryKernel, KernelError, TessellationCache};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    fn from_tri(v0: [f64; 3], v1: [f64; 3], v2: [f64; 3]) -> Self {
        Self {
            min: [
                v0[0].min(v1[0]).min(v2[0]),
                v0[1].min(v1[1]).min(v2[1]),
                v0[2].min(v1[2]).min(v2[2]),
            ],
            max: [
                v0[0].max(v1[0]).max(v2[0]),
                v0[1].max(v1[1]).max(v2[1]),
                v0[2].max(v1[2]).max(v2[2]),
            ],
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: [
                self.min[0].min(other.min[0]),
                self.min[1].min(other.min[1]),
                self.min[2].min(other.min[2]),
            ],
            max: [
                self.max[0].max(other.max[0]),
                self.max[1].max(other.max[1]),
                self.max[2].max(other.max[2]),
            ],
        }
    }

    fn centroid(&self) -> [f64; 3] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }

    fn longest_axis(&self) -> usize {
        let ex = self.max[0] - self.min[0];
        let ey = self.max[1] - self.min[1];
        let ez = self.max[2] - self.min[2];
        if ex >= ey && ex >= ez {
            0
        } else if ey >= ez {
            1
        } else {
            2
        }
    }

    fn intersect_ray(&self, origin: [f64; 3], dir: [f64; 3], max_t: f64) -> bool {
        let mut tmin = 0.0_f64;
        let mut tmax = max_t;
        for axis in 0..3 {
            let d = dir[axis];
            if d.abs() < 1e-12 {
                if origin[axis] < self.min[axis] || origin[axis] > self.max[axis] {
                    return false;
                }
            } else {
                let inv_d = 1.0 / d;
                let mut t1 = (self.min[axis] - origin[axis]) * inv_d;
                let mut t2 = (self.max[axis] - origin[axis]) * inv_d;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return false;
                }
            }
        }
        true
    }
}

fn default_up_normal() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PickHit {
    pub triangle_index: u32,
    pub face_id: u32,
    pub distance_mm: f64,
    pub hit_point_rte: [f64; 3],
    #[serde(default = "default_up_normal")]
    pub normal: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topo_ref: Option<TopoRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_origin_mm: Option<[f64; 3]>,
}

#[derive(Debug, Clone)]
struct BvhNode {
    bounds: Aabb,
    left: usize,
    right: usize,
    start: usize,
    count: usize,
}

#[derive(Debug, Clone)]
struct TriRef {
    tri_idx: u32,
    v0: [f64; 3],
    v1: [f64; 3],
    v2: [f64; 3],
    face_id: u32,
    bounds: Aabb,
}

/// Binary AABB BVH acceleration structure for 3D face/triangle picking.
#[derive(Debug, Clone, Default)]
pub struct MeshBvh {
    nodes: Vec<BvhNode>,
    tris: Vec<TriRef>,
}

impl MeshBvh {
    pub fn build(packet: &BinaryMeshPacket) -> Self {
        let tri_count = packet.tri_indices_u32.len() / 3;
        let mut tris = Vec::with_capacity(tri_count);
        for t in 0..tri_count {
            let i0 = packet.tri_indices_u32[t * 3] as usize;
            let i1 = packet.tri_indices_u32[t * 3 + 1] as usize;
            let i2 = packet.tri_indices_u32[t * 3 + 2] as usize;
            let v0 = read_pos(packet, i0);
            let v1 = read_pos(packet, i1);
            let v2 = read_pos(packet, i2);
            let face_id = packet.face_ids_u32.get(i0).copied().unwrap_or(0);
            tris.push(TriRef {
                tri_idx: t as u32,
                v0,
                v1,
                v2,
                face_id,
                bounds: Aabb::from_tri(v0, v1, v2),
            });
        }
        let mut bvh = Self {
            nodes: Vec::with_capacity(tri_count * 2),
            tris,
        };
        if !bvh.tris.is_empty() {
            let len = bvh.tris.len();
            bvh.build_node(0, len);
        }
        bvh
    }

    fn build_node(&mut self, start: usize, end: usize) -> usize {
        let mut bounds = self.tris[start].bounds;
        for tri in &self.tris[start + 1..end] {
            bounds = bounds.union(tri.bounds);
        }
        let count = end - start;
        let node_idx = self.nodes.len();
        self.nodes.push(BvhNode {
            bounds,
            left: 0,
            right: 0,
            start,
            count,
        });

        if count <= 4 {
            return node_idx;
        }

        let axis = bounds.longest_axis();
        self.tris[start..end]
            .sort_by(|a, b| a.bounds.centroid()[axis].total_cmp(&b.bounds.centroid()[axis]));
        let mid = start + count / 2;
        let left = self.build_node(start, mid);
        let right = self.build_node(mid, end);
        self.nodes[node_idx].left = left;
        self.nodes[node_idx].right = right;
        self.nodes[node_idx].count = 0; // mark interior node
        node_idx
    }

    /// Cast a ray in RTE coordinates and return the closest intersecting triangle & `TopoRef` face ID.
    pub fn pick_ray(&self, origin: [f64; 3], direction: [f64; 3]) -> Option<PickHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let len = (direction[0] * direction[0]
            + direction[1] * direction[1]
            + direction[2] * direction[2])
            .sqrt();
        if !len.is_finite() || len < 1e-12 {
            return None;
        }
        let dir = [direction[0] / len, direction[1] / len, direction[2] / len];

        let mut best: Option<PickHit> = None;
        let mut best_t = f64::INFINITY;
        let mut stack = vec![0usize];

        while let Some(idx) = stack.pop() {
            let node = &self.nodes[idx];
            if !node.bounds.intersect_ray(origin, dir, best_t) {
                continue;
            }
            if node.count > 0 {
                for tri in &self.tris[node.start..node.start + node.count] {
                    if let Some(t) = moller_trumbore(origin, dir, tri.v0, tri.v1, tri.v2) {
                        if t >= 0.0 && t < best_t {
                            best_t = t;
                            let n_raw = cross(sub(tri.v1, tri.v0), sub(tri.v2, tri.v0));
                            let nl = dot(n_raw, n_raw).sqrt();
                            let normal = if nl > 1e-12 {
                                [n_raw[0] / nl, n_raw[1] / nl, n_raw[2] / nl]
                            } else {
                                [0.0, 0.0, 1.0]
                            };
                            best = Some(PickHit {
                                triangle_index: tri.tri_idx,
                                face_id: tri.face_id,
                                distance_mm: t,
                                hit_point_rte: [
                                    origin[0] + dir[0] * t,
                                    origin[1] + dir[1] * t,
                                    origin[2] + dir[2] * t,
                                ],
                                normal,
                                topo_ref: None,
                                face_origin_mm: None,
                            });
                        }
                    }
                }
            } else {
                stack.push(node.left);
                stack.push(node.right);
            }
        }
        best
    }
}

/// Evaluate active DAG bodies, cast an RTE 3D ray via [`MeshBvh`], and attach the exact
/// persistent [`TopoRef`] and planar face origin (`mm`) to the returned [`PickHit`].
pub fn pick_scene_ray(
    doc: &Document,
    kernel: &dyn GeometryKernel,
    cache: &TessellationCache,
    deflection_mm: f64,
    origin: [f64; 3],
    direction: [f64; 3],
) -> Result<Option<PickHit>, KernelError> {
    let eval = evaluate_dag_solids(&doc.feature_dag, kernel)?;
    let packet = build_packet_from_bodies(
        &eval.active_bodies,
        doc.origin,
        kernel,
        cache,
        deflection_mm,
    )?;
    let bvh = MeshBvh::build(&packet);
    let Some(mut hit) = bvh.pick_ray(origin, direction) else {
        return Ok(None);
    };

    for solid in &eval.active_bodies {
        if let Some(pf) = solid
            .planar_faces
            .iter()
            .find(|pf| pf.topo_ref.gpu_face_id() == hit.face_id)
        {
            hit.topo_ref = Some(pf.topo_ref.clone());
            hit.face_origin_mm = Some(pf.origin_mm);
            hit.normal = pf.normal;
            break;
        }
        if let Some(tr) = solid
            .topo_refs
            .iter()
            .find(|tr| tr.gpu_face_id() == hit.face_id)
        {
            hit.topo_ref = Some(tr.clone());
            break;
        }
    }
    Ok(Some(hit))
}

fn read_pos(packet: &BinaryMeshPacket, vertex_idx: usize) -> [f64; 3] {
    let base = vertex_idx * 3;
    [
        f64::from(packet.positions_f32.get(base).copied().unwrap_or(0.0)),
        f64::from(packet.positions_f32.get(base + 1).copied().unwrap_or(0.0)),
        f64::from(packet.positions_f32.get(base + 2).copied().unwrap_or(0.0)),
    ]
}

fn moller_trumbore(
    orig: [f64; 3],
    dir: [f64; 3],
    v0: [f64; 3],
    v1: [f64; 3],
    v2: [f64; 3],
) -> Option<f64> {
    let e1 = sub(v1, v0);
    let e2 = sub(v2, v0);
    let h = cross(dir, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-10 {
        return None;
    }
    let f = 1.0 / a;
    let s = sub(orig, v0);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = f * dot(dir, q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * dot(e2, q);
    if t > 1e-7 {
        Some(t)
    } else {
        None
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_scene_mesh_packet;
    use dc_doc::{DagNodeKind, Document, FeatureDag, FeatureNodeId, PrimitiveSpec};
    use dc_kernel_ffi::{AnalyticalKernel, TessellationCache};
    use dc_math::Point3;

    #[test]
    fn bvh_ray_picks_box_top_face() -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = Document::new("Pick Test");
        let mut dag = FeatureDag::new();
        dag.add_node(
            FeatureNodeId::new(),
            "Block",
            DagNodeKind::SolidPrimitive {
                primitive: PrimitiveSpec::Box {
                    width_mm: 20.0,
                    depth_mm: 20.0,
                    height_mm: 10.0,
                },
                origin_mm: Point3::new(0.0, 0.0, 0.0)?,
                color: [90, 140, 220, 255],
            },
            Vec::new(),
        )?;
        doc.feature_dag = dag;

        let kernel = AnalyticalKernel::new();
        let cache = TessellationCache::new();
        let packet = build_scene_mesh_packet(&doc, &kernel, &cache, 0.1)?;
        let bvh = MeshBvh::build(&packet);

        let hit = bvh
            .pick_ray([0.0, 0.0, 50.0], [0.0, 0.0, -1.0])
            .ok_or("expected hit on top face")?;
        assert!((hit.distance_mm - 40.0).abs() < 1e-5);
        assert!((hit.hit_point_rte[2] - 10.0).abs() < 1e-5);
        assert_ne!(hit.face_id, 0);

        let miss = bvh.pick_ray([100.0, 100.0, 50.0], [0.0, 0.0, -1.0]);
        assert!(miss.is_none());
        Ok(())
    }
}
