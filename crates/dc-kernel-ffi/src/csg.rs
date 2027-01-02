//! Clean-room pure-Rust `f64` 3D polygon BSP CSG, 2D ear-clipping, T-junction
//! welding, Extrude/Revolve builders, and Fillet/Chamfer cutter synthesis.
//!
//! All tolerances are imported from `dc_math::tolerance` (`AGENTS.md` §4.3).
//! Zero `unsafe`, zero `unwrap`/`expect`/`panic`.

use crate::{KernelError, SolidMesh};
use dc_doc::{BooleanKind, EdgeModifySpec, FeatureNodeId, TopoKind, TopoRef, TopoRole};
use dc_math::tolerance::{AREA_EPS_MM2, CSG_PLANE_EPS_MM, LINEAR_EPS_MM, MERGE_TOL_MM};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// Convex 3D polygon carrying persistent `TopoRef` and GPU face ID metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct CsgPoly {
    pub verts: Vec<[f64; 3]>,
    pub normal: [f64; 3],
    pub w: f64,
    pub face_id: u32,
    pub topo_ref: TopoRef,
}

impl CsgPoly {
    pub fn from_verts(verts: Vec<[f64; 3]>, topo_ref: TopoRef) -> Option<Self> {
        let cleaned = dedup_ring(&verts);
        if cleaned.len() < 3 {
            return None;
        }
        let n_raw = newell_normal(&cleaned);
        let len = vec3_len(n_raw);
        if !len.is_finite() || len <= AREA_EPS_MM2 * 2.0 {
            return None;
        }
        let normal = [n_raw[0] / len, n_raw[1] / len, n_raw[2] / len];
        let w = dot3(normal, cleaned[0]);
        let face_id = topo_ref.gpu_face_id();
        Some(Self {
            verts: cleaned,
            normal,
            w,
            face_id,
            topo_ref,
        })
    }

    pub fn flip(&mut self) {
        self.verts.reverse();
        self.normal = [-self.normal[0], -self.normal[1], -self.normal[2]];
        self.w = -self.w;
    }
}

/// Collection of convex polygons forming a closed B-Rep-like polyhedral solid.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CsgSolid {
    pub polys: Vec<CsgPoly>,
}

/// Planar face metadata exposed on [`crate::SolidData`] for downstream `PlanarFace` sketches.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanarFaceDef {
    pub topo_ref: TopoRef,
    pub origin_mm: [f64; 3],
    pub normal: [f64; 3],
    pub u_axis: [f64; 3],
    pub v_axis: [f64; 3],
}

/// Sharp convex edge metadata exposed on [`crate::SolidData`] for `Fillet` and `Chamfer`.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidEdgeDef {
    pub topo_ref: TopoRef,
    pub p0: [f64; 3],
    pub p1: [f64; 3],
    pub n_a: [f64; 3],
    pub n_b: [f64; 3],
}

#[inline]
pub fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
pub fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub fn vec3_len(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

#[inline]
pub fn normalize3(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = vec3_len(a);
    if !l.is_finite() || l <= LINEAR_EPS_MM * 1e-3 {
        None
    } else {
        Some([a[0] / l, a[1] / l, a[2] / l])
    }
}

/// Orthonormal right-handed `(u, v, n)` basis from an arbitrary normal vector.
pub fn plane_basis_from_normal(normal_in: [f64; 3]) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let n = normalize3(normal_in)?;
    // Prefer +X when normal is close to +Z/-Z so TopCap coordinates align with world X/Y.
    let ref_axis = if n[2].abs() > 0.9 {
        [0.0, 1.0, 0.0]
    } else if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let u = if n[2].abs() > 0.9 {
        normalize3(cross3(ref_axis, n))?
    } else {
        normalize3(sub3(ref_axis, scale3(n, dot3(ref_axis, n))))?
    };
    let v = normalize3(cross3(n, u))?;
    Some((u, v, n))
}

fn dedup_ring(verts: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::with_capacity(verts.len());
    for &v in verts {
        if let Some(&last) = out.last() {
            if vec3_len(sub3(v, last)) <= LINEAR_EPS_MM {
                continue;
            }
        }
        out.push(v);
    }
    while out.len() >= 2 {
        if vec3_len(sub3(out[0], out[out.len() - 1])) <= LINEAR_EPS_MM {
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn newell_normal(verts: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0_f64; 3];
    let m = verts.len();
    for i in 0..m {
        let cur = verts[i];
        let next = verts[(i + 1) % m];
        n[0] += (cur[1] - next[1]) * (cur[2] + next[2]);
        n[1] += (cur[2] - next[2]) * (cur[0] + next[0]);
        n[2] += (cur[0] - next[0]) * (cur[1] + next[1]);
    }
    [n[0] * 0.5, n[1] * 0.5, n[2] * 0.5]
}

// ============================================================================
// 2D Ear-Clipping Triangulation (Clean-Room f64)
// ============================================================================

pub fn signed_area_2d(pts: &[(f64, f64)]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % n];
        s += x0 * y1 - x1 * y0;
    }
    s * 0.5
}

/// Ensure a 2D simple polygon ring is counter-clockwise (`signed_area > 0`) and deduplicated.
pub fn ensure_ccw_2d(raw: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(raw.len());
    for &(x, y) in raw {
        if let Some(&(lx, ly)) = pts.last() {
            if (x - lx).hypot(y - ly) <= MERGE_TOL_MM {
                continue;
            }
        }
        pts.push((x, y));
    }
    while pts.len() >= 2 {
        let (fx, fy) = pts[0];
        let (lx, ly) = pts[pts.len() - 1];
        if (fx - lx).hypot(fy - ly) <= MERGE_TOL_MM {
            pts.pop();
        } else {
            break;
        }
    }
    if signed_area_2d(&pts) < 0.0 {
        pts.reverse();
    }
    pts
}

/// Ear-clipping triangulation for a CCW 2D simple polygon. Returns index triplets into `pts`.
pub fn triangulate_earclip_2d(pts: &[(f64, f64)]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    if n == 3 {
        return vec![[0, 1, 2]];
    }
    let mut idx: Vec<usize> = (0..n).collect();
    if signed_area_2d(pts) < 0.0 {
        idx.reverse();
    }
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = 0usize;
    let max_iters = n * n * 2 + 16;

    while idx.len() > 3 && guard < max_iters {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;

        for i in 0..m {
            let i_prev = idx[(i + m - 1) % m];
            let i_cur = idx[i];
            let i_next = idx[(i + 1) % m];
            let a = pts[i_prev];
            let b = pts[i_cur];
            let c = pts[i_next];

            let cross = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            if cross <= AREA_EPS_MM2 {
                continue;
            }
            let mut any_inside = false;
            for &other in &idx {
                if other == i_prev || other == i_cur || other == i_next {
                    continue;
                }
                if point_in_tri_2d(pts[other], a, b, c) {
                    any_inside = true;
                    break;
                }
            }
            if !any_inside {
                tris.push([i_prev, i_cur, i_next]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }

        if !clipped {
            // Fallback fan for nearly collinear edges so no hole is ever left unclipped.
            let i0 = idx[0];
            let i1 = idx[1];
            let i2 = idx[2];
            tris.push([i0, i1, i2]);
            idx.remove(1);
        }
    }

    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

fn point_in_tri_2d(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let c1 = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let c2 = (c.0 - b.0) * (p.1 - b.1) - (c.1 - b.1) * (p.0 - b.0);
    let c3 = (a.0 - c.0) * (p.1 - c.1) - (a.1 - c.1) * (p.0 - c.0);
    c1 >= -AREA_EPS_MM2 && c2 >= -AREA_EPS_MM2 && c3 >= -AREA_EPS_MM2
}

// ============================================================================
// 3D Convex Polygon BSP Tree & Exact Two-Pass Coplanar CSG
// ============================================================================

#[derive(Debug, Clone)]
struct BspPlane {
    normal: [f64; 3],
    w: f64,
}

impl BspPlane {
    fn flip(&mut self) {
        self.normal = [-self.normal[0], -self.normal[1], -self.normal[2]];
        self.w = -self.w;
    }

    fn split_polygon(
        &self,
        poly: &CsgPoly,
        coplanar_front: &mut Vec<CsgPoly>,
        coplanar_back: &mut Vec<CsgPoly>,
        front: &mut Vec<CsgPoly>,
        back: &mut Vec<CsgPoly>,
    ) {
        const COPLANAR: u8 = 0;
        const FRONT: u8 = 1;
        const BACK: u8 = 2;
        const SPANNING: u8 = 3;

        let mut poly_type = 0u8;
        let mut types = Vec::with_capacity(poly.verts.len());
        for &v in &poly.verts {
            let t = dot3(self.normal, v) - self.w;
            let typ = if t < -CSG_PLANE_EPS_MM {
                BACK
            } else if t > CSG_PLANE_EPS_MM {
                FRONT
            } else {
                COPLANAR
            };
            poly_type |= typ;
            types.push((typ, t));
        }

        match poly_type {
            COPLANAR => {
                if dot3(self.normal, poly.normal) > 0.0 {
                    coplanar_front.push(poly.clone());
                } else {
                    coplanar_back.push(poly.clone());
                }
            }
            FRONT => front.push(poly.clone()),
            BACK => back.push(poly.clone()),
            _ => {
                debug_assert_eq!(poly_type, SPANNING);
                let mut f_verts = Vec::new();
                let mut b_verts = Vec::new();
                let n = poly.verts.len();
                for i in 0..n {
                    let j = (i + 1) % n;
                    let (ti, dist_i) = types[i];
                    let (tj, _dist_j) = types[j];
                    let vi = poly.verts[i];
                    let vj = poly.verts[j];
                    if ti != BACK {
                        f_verts.push(vi);
                    }
                    if ti != FRONT {
                        b_verts.push(vi);
                    }
                    if (ti | tj) == SPANNING {
                        let edge = sub3(vj, vi);
                        let denom = dot3(self.normal, edge);
                        let alpha = if denom.abs() > 1e-18 {
                            (-dist_i / denom).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        let mid = add3(vi, scale3(edge, alpha));
                        f_verts.push(mid);
                        b_verts.push(mid);
                    }
                }
                if let Some(fp) = CsgPoly::from_verts(f_verts, poly.topo_ref.clone()) {
                    front.push(fp);
                }
                if let Some(bp) = CsgPoly::from_verts(b_verts, poly.topo_ref.clone()) {
                    back.push(bp);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
struct BspNode {
    plane: Option<BspPlane>,
    front: Option<Box<BspNode>>,
    back: Option<Box<BspNode>>,
    polygons: Vec<CsgPoly>,
}

impl BspNode {
    fn from_polygons(polys: &[CsgPoly]) -> Self {
        let mut node = Self::default();
        if !polys.is_empty() {
            node.build(polys, 0);
        }
        node
    }

    fn invert(&mut self) {
        for p in &mut self.polygons {
            p.flip();
        }
        if let Some(pl) = &mut self.plane {
            pl.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }

    fn clip_polygons(&self, polys: &[CsgPoly]) -> Vec<CsgPoly> {
        let Some(plane) = &self.plane else {
            return polys.to_vec();
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        let mut cop_front = Vec::new();
        let mut cop_back = Vec::new();
        for p in polys {
            plane.split_polygon(p, &mut cop_front, &mut cop_back, &mut front, &mut back);
        }
        front.extend(cop_front);
        back.extend(cop_back);
        let front_clipped = if let Some(f_node) = &self.front {
            f_node.clip_polygons(&front)
        } else {
            front
        };
        let back_clipped = if let Some(b_node) = &self.back {
            b_node.clip_polygons(&back)
        } else {
            Vec::new()
        };
        let mut out = front_clipped;
        out.extend(back_clipped);
        out
    }

    fn clip_to(&mut self, bsp: &BspNode) {
        self.polygons = bsp.clip_polygons(&self.polygons);
        if let Some(f) = &mut self.front {
            f.clip_to(bsp);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(bsp);
        }
    }

    fn all_polygons(&self, out: &mut Vec<CsgPoly>) {
        out.extend(self.polygons.iter().cloned());
        if let Some(f) = &self.front {
            f.all_polygons(out);
        }
        if let Some(b) = &self.back {
            b.all_polygons(out);
        }
    }

    fn build(&mut self, polys: &[CsgPoly], depth: usize) {
        if polys.is_empty() {
            return;
        }
        // Guard against pathological recursion on heavily tessellated curves.
        if depth > 1024 {
            self.polygons.extend_from_slice(polys);
            return;
        }
        if self.plane.is_none() {
            // Pick midpoint polygon for balanced tree height on sorted extrusions/revolves.
            let pivot = &polys[polys.len() / 2];
            self.plane = Some(BspPlane {
                normal: pivot.normal,
                w: pivot.w,
            });
        }
        let Some(plane) = self.plane.clone() else {
            return;
        };
        let mut front = Vec::new();
        let mut back = Vec::new();
        let mut cop_front = Vec::new();
        let mut cop_back = Vec::new();
        for p in polys {
            plane.split_polygon(p, &mut cop_front, &mut cop_back, &mut front, &mut back);
        }
        self.polygons.extend(cop_front);
        self.polygons.extend(cop_back);
        if !front.is_empty() {
            let f_node = self.front.get_or_insert_with(|| Box::new(Self::default()));
            f_node.build(&front, depth + 1);
        }
        if !back.is_empty() {
            let b_node = self.back.get_or_insert_with(|| Box::new(Self::default()));
            b_node.build(&back, depth + 1);
        }
    }
}

/// Perform exact `f64` Boolean (`Union`, `Subtract`, `Intersect`) on two convex-polygon solids.
pub fn csg_boolean(
    kind: BooleanKind,
    base: &CsgSolid,
    tool: &CsgSolid,
) -> Result<CsgSolid, KernelError> {
    if base.polys.is_empty() || tool.polys.is_empty() {
        return Err(KernelError::InvalidSolid(
            "CSG operand has zero polygons".into(),
        ));
    }
    let mut a = BspNode::from_polygons(&base.polys);
    let mut b = BspNode::from_polygons(&tool.polys);

    let polys = match kind {
        BooleanKind::Union => {
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            let mut out = Vec::new();
            a.all_polygons(&mut out);
            b.all_polygons(&mut out);
            out
        }
        BooleanKind::Subtract => {
            a.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            b.invert();
            b.clip_to(&a);
            b.invert();
            let mut out = Vec::new();
            a.all_polygons(&mut out);
            b.all_polygons(&mut out);
            for p in &mut out {
                p.flip();
            }
            out
        }
        BooleanKind::Intersect => {
            a.invert();
            b.clip_to(&a);
            b.invert();
            a.clip_to(&b);
            b.clip_to(&a);
            let mut out = Vec::new();
            a.all_polygons(&mut out);
            b.all_polygons(&mut out);
            for p in &mut out {
                p.flip();
            }
            out
        }
    };

    if polys.is_empty() {
        return Err(KernelError::InvalidSolid(
            "boolean operation produced an empty solid".into(),
        ));
    }
    Ok(CsgSolid { polys })
}

/// Convert any [`SolidMesh`] into a convex-triangle [`CsgSolid`], reconstructing per-face `TopoRef`s.
pub fn mesh_to_csg_solid(mesh: &SolidMesh, fallback_fid: FeatureNodeId) -> CsgSolid {
    let mut face_map: BTreeMap<u32, TopoRef> = BTreeMap::new();
    for tr in &mesh.topo_refs {
        face_map.insert(tr.gpu_face_id(), tr.clone());
    }
    let mut polys = Vec::with_capacity(mesh.triangle_count());
    for tri in mesh.tri_indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        let p0 = [
            mesh.positions_f64[i0 * 3],
            mesh.positions_f64[i0 * 3 + 1],
            mesh.positions_f64[i0 * 3 + 2],
        ];
        let p1 = [
            mesh.positions_f64[i1 * 3],
            mesh.positions_f64[i1 * 3 + 1],
            mesh.positions_f64[i1 * 3 + 2],
        ];
        let p2 = [
            mesh.positions_f64[i2 * 3],
            mesh.positions_f64[i2 * 3 + 1],
            mesh.positions_f64[i2 * 3 + 2],
        ];
        let fid_u32 = mesh.face_ids.get(i0).copied().unwrap_or(0);
        let tref = face_map.get(&fid_u32).cloned().unwrap_or_else(|| {
            TopoRef::new(
                fallback_fid.0,
                TopoKind::Face,
                TopoRole::Custom(format!("face_{fid_u32}")),
                fid_u32,
            )
        });
        if let Some(cp) = CsgPoly::from_verts(vec![p0, p1, p2], tref) {
            polys.push(cp);
        }
    }
    CsgSolid { polys }
}

/// Weld vertices within `MERGE_TOL_MM`, resolve all T-junctions across polygon edges,
/// triangulate without collinear degenerate fans, and extract sharp feature crease lines.
pub fn csg_solid_to_mesh(solid: &CsgSolid, shape_hash: u64) -> SolidMesh {
    // 1. Cluster all polygon vertices within MERGE_TOL_MM.
    let inv_cell = 1.0 / MERGE_TOL_MM;
    let mut welded_pts: Vec<[f64; 3]> = Vec::new();
    let mut grid: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();

    let mut weld_point = |p: [f64; 3]| -> usize {
        let cx = (p[0] * inv_cell).round() as i64;
        let cy = (p[1] * inv_cell).round() as i64;
        let cz = (p[2] * inv_cell).round() as i64;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &idx in bucket {
                            if vec3_len(sub3(p, welded_pts[idx])) <= MERGE_TOL_MM {
                                return idx;
                            }
                        }
                    }
                }
            }
        }
        let idx = welded_pts.len();
        welded_pts.push(p);
        grid.entry((cx, cy, cz)).or_default().push(idx);
        idx
    };

    struct IndexedPoly {
        corners: Vec<usize>,
        normal: [f64; 3],
        face_id: u32,
        topo_ref: TopoRef,
    }

    let mut indexed_polys: Vec<IndexedPoly> = Vec::with_capacity(solid.polys.len());
    let mut topo_set: BTreeMap<u32, TopoRef> = BTreeMap::new();

    for poly in &solid.polys {
        let mut ring: Vec<usize> = Vec::with_capacity(poly.verts.len());
        for &v in &poly.verts {
            let wid = weld_point(v);
            if ring.last().copied() != Some(wid) {
                ring.push(wid);
            }
        }
        while ring.len() >= 2 && ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() >= 3 {
            topo_set
                .entry(poly.face_id)
                .or_insert_with(|| poly.topo_ref.clone());
            indexed_polys.push(IndexedPoly {
                corners: ring,
                normal: poly.normal,
                face_id: poly.face_id,
                topo_ref: poly.topo_ref.clone(),
            });
        }
    }

    // 2. Global AABB spatial lookup of welded vertices to split any T-junction edges.
    let num_welded = welded_pts.len();
    let mut positions: Vec<f64> = Vec::new();
    let mut normals: Vec<f64> = Vec::new();
    let mut face_ids: Vec<u32> = Vec::new();
    let mut tri_indices: Vec<u32> = Vec::new();

    // Map undirected welded edge (min_w, max_w) -> adjacent triangle normals + representative render indices.
    struct EdgeAdj {
        normals: Vec<[f64; 3]>,
        render_pair: (u32, u32),
    }
    let mut edge_adj: BTreeMap<(usize, usize), EdgeAdj> = BTreeMap::new();

    let push_render_vert = |p: [f64; 3],
                            n: [f64; 3],
                            fid: u32,
                            positions: &mut Vec<f64>,
                            normals: &mut Vec<f64>,
                            face_ids: &mut Vec<u32>|
     -> u32 {
        let idx = (positions.len() / 3) as u32;
        positions.extend_from_slice(&p);
        normals.extend_from_slice(&n);
        face_ids.push(fid);
        idx
    };

    for ip in &indexed_polys {
        // Compute strict interior centroid from original convex corners BEFORE T-junction splits.
        let mut center = [0.0_f64; 3];
        for &cid in &ip.corners {
            center = add3(center, welded_pts[cid]);
        }
        let inv_k = 1.0 / (ip.corners.len() as f64);
        center = scale3(center, inv_k);

        // Expand each corner edge (ua -> ub) with any welded vertex lying strictly on segment AB.
        let mut refined: Vec<usize> = Vec::with_capacity(ip.corners.len() + 4);
        let k = ip.corners.len();
        for i in 0..k {
            let ua = ip.corners[i];
            let ub = ip.corners[(i + 1) % k];
            refined.push(ua);
            let a = welded_pts[ua];
            let b = welded_pts[ub];
            let ab = sub3(b, a);
            let ab_len2 = dot3(ab, ab);
            if ab_len2 <= MERGE_TOL_MM * MERGE_TOL_MM {
                continue;
            }
            let min_x = a[0].min(b[0]) - MERGE_TOL_MM;
            let max_x = a[0].max(b[0]) + MERGE_TOL_MM;
            let min_y = a[1].min(b[1]) - MERGE_TOL_MM;
            let max_y = a[1].max(b[1]) + MERGE_TOL_MM;
            let min_z = a[2].min(b[2]) - MERGE_TOL_MM;
            let max_z = a[2].max(b[2]) + MERGE_TOL_MM;

            let mut splits: Vec<(f64, usize)> = Vec::new();
            for (uc, &c) in welded_pts.iter().enumerate().take(num_welded) {
                if uc == ua || uc == ub {
                    continue;
                }
                if c[0] < min_x
                    || c[0] > max_x
                    || c[1] < min_y
                    || c[1] > max_y
                    || c[2] < min_z
                    || c[2] > max_z
                {
                    continue;
                }
                let ac = sub3(c, a);
                let t = dot3(ac, ab) / ab_len2;
                if t <= 0.0 || t >= 1.0 {
                    continue;
                }
                let proj = add3(a, scale3(ab, t));
                if vec3_len(sub3(c, proj)) <= MERGE_TOL_MM {
                    splits.push((t, uc));
                }
            }
            if !splits.is_empty() {
                splits.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
                for (_, uc) in splits {
                    if refined.last().copied() != Some(uc) {
                        refined.push(uc);
                    }
                }
            }
        }

        let m = refined.len();
        if m < 3 {
            continue;
        }
        let _ = &ip.topo_ref;

        if m == 3 {
            let w0 = refined[0];
            let w1 = refined[1];
            let w2 = refined[2];
            let r0 = push_render_vert(
                welded_pts[w0],
                ip.normal,
                ip.face_id,
                &mut positions,
                &mut normals,
                &mut face_ids,
            );
            let r1 = push_render_vert(
                welded_pts[w1],
                ip.normal,
                ip.face_id,
                &mut positions,
                &mut normals,
                &mut face_ids,
            );
            let r2 = push_render_vert(
                welded_pts[w2],
                ip.normal,
                ip.face_id,
                &mut positions,
                &mut normals,
                &mut face_ids,
            );
            tri_indices.extend_from_slice(&[r0, r1, r2]);
            for ((wa, wb), (ra, rb)) in [
                ((w0, w1), (r0, r1)),
                ((w1, w2), (r1, r2)),
                ((w2, w0), (r2, r0)),
            ] {
                let key = if wa < wb { (wa, wb) } else { (wb, wa) };
                let entry = edge_adj.entry(key).or_insert_with(|| EdgeAdj {
                    normals: Vec::new(),
                    render_pair: (ra, rb),
                });
                entry.normals.push(ip.normal);
            }
        } else {
            // Centroid fan guarantees every triangle is non-collinear even when edges were split.
            let rc = push_render_vert(
                center,
                ip.normal,
                ip.face_id,
                &mut positions,
                &mut normals,
                &mut face_ids,
            );
            let mut ring_r = Vec::with_capacity(m);
            for &wid in &refined {
                ring_r.push(push_render_vert(
                    welded_pts[wid],
                    ip.normal,
                    ip.face_id,
                    &mut positions,
                    &mut normals,
                    &mut face_ids,
                ));
            }
            for i in 0..m {
                let j = (i + 1) % m;
                tri_indices.extend_from_slice(&[rc, ring_r[i], ring_r[j]]);
                let wa = refined[i];
                let wb = refined[j];
                let key = if wa < wb { (wa, wb) } else { (wb, wa) };
                let entry = edge_adj.entry(key).or_insert_with(|| EdgeAdj {
                    normals: Vec::new(),
                    render_pair: (ring_r[i], ring_r[j]),
                });
                entry.normals.push(ip.normal);
            }
        }
    }

    // 3. Emit sharp crease edges where adjacent face normals form >= ~12 degrees (cos < 0.978).
    let mut edge_indices: Vec<u32> = Vec::new();
    for adj in edge_adj.values() {
        if adj.normals.len() >= 2 {
            let n0 = adj.normals[0];
            let is_sharp = adj.normals[1..].iter().any(|&nk| dot3(n0, nk) < 0.978);
            if is_sharp {
                edge_indices.push(adj.render_pair.0);
                edge_indices.push(adj.render_pair.1);
            }
        }
    }

    SolidMesh {
        shape_hash,
        positions_f64: positions,
        normals_f64: normals,
        face_ids,
        tri_indices,
        edge_indices,
        topo_refs: topo_set.into_values().collect(),
    }
}

// ============================================================================
// Extrude, Revolve, PlanarFace & Sharp Convex Edge Extraction, Fillet & Chamfer
// ============================================================================

/// Build a convex-polygon [`CsgSolid`] prism by extruding a 2D CCW profile along `+normal * depth_mm`.
pub fn build_extruded_csg(
    feature_id: FeatureNodeId,
    profile_2d_raw: &[(f64, f64)],
    plane_origin: [f64; 3],
    u_axis: [f64; 3],
    v_axis: [f64; 3],
    normal: [f64; 3],
    depth_mm: f64,
) -> Result<(CsgSolid, Vec<TopoRef>, Vec<PlanarFaceDef>), KernelError> {
    let pts = ensure_ccw_2d(profile_2d_raw);
    if pts.len() < 3 || signed_area_2d(&pts) <= AREA_EPS_MM2 {
        return Err(KernelError::InvalidSolid(
            "extrude profile must enclose positive 2D area".into(),
        ));
    }
    if !depth_mm.is_finite() || depth_mm <= LINEAR_EPS_MM {
        return Err(KernelError::InvalidSolid(
            "extrude depth_mm must be finite and > 0".into(),
        ));
    }

    let fid = feature_id.0;
    let bot_ref = TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0);
    let top_ref = TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1);
    let tris = triangulate_earclip_2d(&pts);
    let top_offset = scale3(normal, depth_mm);

    let to_3d = |u: f64, v: f64, off: [f64; 3]| -> [f64; 3] {
        add3(
            add3(plane_origin, off),
            add3(scale3(u_axis, u), scale3(v_axis, v)),
        )
    };

    let mut polys = Vec::with_capacity(tris.len() * 2 + pts.len());
    // Bottom cap (outward normal = -normal -> reverse triangle winding)
    for &[i0, i1, i2] in &tris {
        let p0 = to_3d(pts[i0].0, pts[i0].1, [0.0; 3]);
        let p1 = to_3d(pts[i1].0, pts[i1].1, [0.0; 3]);
        let p2 = to_3d(pts[i2].0, pts[i2].1, [0.0; 3]);
        if let Some(cp) = CsgPoly::from_verts(vec![p0, p2, p1], bot_ref.clone()) {
            polys.push(cp);
        }
    }
    // Top cap (outward normal = +normal)
    for &[i0, i1, i2] in &tris {
        let p0 = to_3d(pts[i0].0, pts[i0].1, top_offset);
        let p1 = to_3d(pts[i1].0, pts[i1].1, top_offset);
        let p2 = to_3d(pts[i2].0, pts[i2].1, top_offset);
        if let Some(cp) = CsgPoly::from_verts(vec![p0, p1, p2], top_ref.clone()) {
            polys.push(cp);
        }
    }

    let n = pts.len();
    let is_dense_curve = n > 16;
    let mut topo_refs = vec![bot_ref.clone(), top_ref.clone()];
    let mut planar_faces = vec![
        PlanarFaceDef {
            topo_ref: top_ref.clone(),
            origin_mm: add3(plane_origin, top_offset),
            normal,
            u_axis,
            v_axis,
        },
        PlanarFaceDef {
            topo_ref: bot_ref,
            origin_mm: plane_origin,
            normal: scale3(normal, -1.0),
            u_axis,
            v_axis: scale3(v_axis, -1.0),
        },
    ];

    if is_dense_curve {
        let side_ref = TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0);
        topo_refs.push(side_ref.clone());
        for i in 0..n {
            let j = (i + 1) % n;
            let b0 = to_3d(pts[i].0, pts[i].1, [0.0; 3]);
            let b1 = to_3d(pts[j].0, pts[j].1, [0.0; 3]);
            let t1 = to_3d(pts[j].0, pts[j].1, top_offset);
            let t0 = to_3d(pts[i].0, pts[i].1, top_offset);
            if let Some(cp) = CsgPoly::from_verts(vec![b0, b1, t1, t0], side_ref.clone()) {
                polys.push(cp);
            }
        }
    } else {
        for i in 0..n {
            let j = (i + 1) % n;
            let side_ref = TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, i as u32);
            topo_refs.push(side_ref.clone());
            let b0 = to_3d(pts[i].0, pts[i].1, [0.0; 3]);
            let b1 = to_3d(pts[j].0, pts[j].1, [0.0; 3]);
            let t1 = to_3d(pts[j].0, pts[j].1, top_offset);
            let t0 = to_3d(pts[i].0, pts[i].1, top_offset);
            if let Some(cp) = CsgPoly::from_verts(vec![b0, b1, t1, t0], side_ref.clone()) {
                if let Some(su) = normalize3(sub3(b1, b0)) {
                    let sv = normal;
                    planar_faces.push(PlanarFaceDef {
                        topo_ref: side_ref,
                        origin_mm: b0,
                        normal: cp.normal,
                        u_axis: su,
                        v_axis: sv,
                    });
                }
                polys.push(cp);
            }
        }
    }

    Ok((CsgSolid { polys }, topo_refs, planar_faces))
}

/// Rotate vector `v` around unit axis `k` by `theta` radians (Rodrigues' formula).
fn rotate_around_axis(p: [f64; 3], axis_origin: [f64; 3], k: [f64; 3], theta: f64) -> [f64; 3] {
    let v = sub3(p, axis_origin);
    let (st, ct) = theta.sin_cos();
    let k_cross_v = cross3(k, v);
    let k_dot_v = dot3(k, v);
    let rot = add3(
        add3(scale3(v, ct), scale3(k_cross_v, st)),
        scale3(k, k_dot_v * (1.0 - ct)),
    );
    add3(axis_origin, rot)
}

/// Build a closed 2-manifold [`CsgSolid`] by revolving a 2D sketch profile around a 3D axis.
#[allow(clippy::too_many_arguments)]
pub fn build_revolved_csg(
    feature_id: FeatureNodeId,
    profile_2d_raw: &[(f64, f64)],
    plane_origin: [f64; 3],
    u_axis: [f64; 3],
    v_axis: [f64; 3],
    axis_origin: [f64; 3],
    axis_dir_raw: [f64; 3],
    angle_rad: f64,
) -> Result<(CsgSolid, Vec<TopoRef>, Vec<PlanarFaceDef>), KernelError> {
    let pts = ensure_ccw_2d(profile_2d_raw);
    if pts.len() < 3 || signed_area_2d(&pts) <= AREA_EPS_MM2 {
        return Err(KernelError::InvalidSolid(
            "revolve profile must enclose positive 2D area".into(),
        ));
    }
    let axis_dir = normalize3(axis_dir_raw)
        .ok_or_else(|| KernelError::InvalidSolid("revolve axis direction is zero".into()))?;
    if !angle_rad.is_finite() || angle_rad <= 1e-4 || angle_rad > TAU + 1e-5 {
        return Err(KernelError::InvalidSolid(
            "revolve angle_rad must be in (0, 2*pi]".into(),
        ));
    }

    // Map 2D points to 3D and verify profile does not cross the revolution axis.
    let base_3d: Vec<[f64; 3]> = pts
        .iter()
        .map(|&(u, v)| add3(plane_origin, add3(scale3(u_axis, u), scale3(v_axis, v))))
        .collect();

    // Check signed radial coordinate along perpendicular direction in the sketch plane.
    let plane_normal = normalize3(cross3(u_axis, v_axis)).unwrap_or([0.0, 0.0, 1.0]);
    let radial_ref = normalize3(cross3(axis_dir, plane_normal));
    let mut min_s = f64::INFINITY;
    let mut max_s = f64::NEG_INFINITY;
    let mut max_r = 0.0_f64;
    for &p in &base_3d {
        let rel = sub3(p, axis_origin);
        let perp = sub3(rel, scale3(axis_dir, dot3(rel, axis_dir)));
        let r = vec3_len(perp);
        max_r = max_r.max(r);
        if let Some(rr) = radial_ref {
            let s = dot3(rel, rr);
            min_s = min_s.min(s);
            max_s = max_s.max(s);
        }
    }
    if max_r <= MERGE_TOL_MM * 10.0 {
        return Err(KernelError::InvalidSolid(
            "revolve profile collapses onto axis".into(),
        ));
    }
    if min_s < -MERGE_TOL_MM && max_s > MERGE_TOL_MM {
        return Err(KernelError::InvalidSolid(
            "revolve profile crosses revolution axis (self-intersecting solid)".into(),
        ));
    }
    if base_3d.iter().any(|&p| {
        let rel = sub3(p, axis_origin);
        vec3_len(sub3(rel, scale3(axis_dir, dot3(rel, axis_dir)))) <= MERGE_TOL_MM
    }) {
        return Err(KernelError::InvalidSolid(
            "revolve profile vertex touches axis; offset profile > 0.001 mm from axis".into(),
        ));
    }

    let is_full = (angle_rad - TAU).abs() <= 1e-4;
    let sweep = if is_full { TAU } else { angle_rad };
    let steps = ((sweep / TAU * 32.0).ceil() as usize).clamp(8, 48);
    let ring_count = if is_full { steps } else { steps + 1 };

    let mut rings: Vec<Vec<[f64; 3]>> = Vec::with_capacity(ring_count);
    for s in 0..ring_count {
        let theta = sweep * (s as f64) / (steps as f64);
        rings.push(
            base_3d
                .iter()
                .map(|&p| rotate_around_axis(p, axis_origin, axis_dir, theta))
                .collect(),
        );
    }

    let fid = feature_id.0;
    let m = base_3d.len();
    let is_dense = m > 16;
    let mut topo_refs = Vec::new();
    let mut side_refs = Vec::with_capacity(m);
    if is_dense {
        let sr = TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, 0);
        topo_refs.push(sr.clone());
        for _ in 0..m {
            side_refs.push(sr.clone());
        }
    } else {
        for i in 0..m {
            let sr = TopoRef::new(fid, TopoKind::Face, TopoRole::SideFace, i as u32);
            topo_refs.push(sr.clone());
            side_refs.push(sr);
        }
    }

    let mut polys: Vec<CsgPoly> = Vec::with_capacity(steps * m * 2 + 16);
    for s in 0..steps {
        let s_next = if is_full { (s + 1) % steps } else { s + 1 };
        for i in 0..m {
            let j = (i + 1) % m;
            let a = rings[s][i];
            let b = rings[s][j];
            let c = rings[s_next][j];
            let d = rings[s_next][i];
            if let Some(t1) = CsgPoly::from_verts(vec![a, d, c], side_refs[i].clone()) {
                polys.push(t1);
            }
            if let Some(t2) = CsgPoly::from_verts(vec![a, c, b], side_refs[i].clone()) {
                polys.push(t2);
            }
        }
    }

    let mut planar_faces = Vec::new();
    if !is_full {
        let bot_ref = TopoRef::new(fid, TopoKind::Face, TopoRole::BottomCap, 0);
        let top_ref = TopoRef::new(fid, TopoKind::Face, TopoRole::TopCap, 1);
        topo_refs.push(bot_ref.clone());
        topo_refs.push(top_ref.clone());
        let tris = triangulate_earclip_2d(&pts);
        for &[i0, i1, i2] in &tris {
            // Start cap pairs with side edge (rings[0][j] -> rings[0][i]), so wind (i0, i1, i2)
            if let Some(cp) = CsgPoly::from_verts(
                vec![rings[0][i0], rings[0][i1], rings[0][i2]],
                bot_ref.clone(),
            ) {
                polys.push(cp);
            }
            // End cap pairs with side edge (rings[steps][i] -> rings[steps][j]), so wind (i0, i2, i1)
            if let Some(cp) = CsgPoly::from_verts(
                vec![rings[steps][i0], rings[steps][i2], rings[steps][i1]],
                top_ref.clone(),
            ) {
                polys.push(cp);
            }
        }
        let end_u = rotate_around_axis(add3(axis_origin, u_axis), axis_origin, axis_dir, sweep);
        let end_v = rotate_around_axis(add3(axis_origin, v_axis), axis_origin, axis_dir, sweep);
        let end_o = rotate_around_axis(plane_origin, axis_origin, axis_dir, sweep);
        let eu = sub3(end_u, axis_origin);
        let ev = sub3(end_v, axis_origin);
        if let Some(en) = normalize3(cross3(eu, ev)) {
            planar_faces.push(PlanarFaceDef {
                topo_ref: top_ref,
                origin_mm: end_o,
                normal: en,
                u_axis: eu,
                v_axis: ev,
            });
        }
    }

    // Auto-verify outward signed volume; if negative, flip all polygons simultaneously.
    let mut vol6 = 0.0_f64;
    for p in &polys {
        if p.verts.len() >= 3 {
            let v0 = p.verts[0];
            for k in 1..(p.verts.len() - 1) {
                vol6 += dot3(v0, cross3(p.verts[k], p.verts[k + 1]));
            }
        }
    }
    if vol6 < 0.0 {
        for p in &mut polys {
            p.flip();
        }
        for pf in &mut planar_faces {
            pf.normal = scale3(pf.normal, -1.0);
        }
    }

    Ok((CsgSolid { polys }, topo_refs, planar_faces))
}

/// Extract canonical sharp convex edges from a [`CsgSolid`] for persistent `TopoRef` edge selection.
pub fn extract_sharp_convex_edges(solid: &CsgSolid, owner_fid: FeatureNodeId) -> Vec<SolidEdgeDef> {
    let inv_cell = 1.0 / MERGE_TOL_MM;
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut map: BTreeMap<(i64, i64, i64), usize> = BTreeMap::new();

    let mut intern = |p: [f64; 3]| -> usize {
        let key = (
            (p[0] * inv_cell).round() as i64,
            (p[1] * inv_cell).round() as i64,
            (p[2] * inv_cell).round() as i64,
        );
        *map.entry(key).or_insert_with(|| {
            let idx = pts.len();
            pts.push(p);
            idx
        })
    };

    // Directed half-edge (u, v) -> outward polygon normal.
    let mut dir_normals: BTreeMap<(usize, usize), [f64; 3]> = BTreeMap::new();
    for poly in &solid.polys {
        let m = poly.verts.len();
        for i in 0..m {
            let u = intern(poly.verts[i]);
            let v = intern(poly.verts[(i + 1) % m]);
            if u != v {
                dir_normals.insert((u, v), poly.normal);
            }
        }
    }

    // Collect sharp convex segments, then merge collinear segments sharing identical (n_a, n_b).
    struct RawSeg {
        p0: [f64; 3],
        p1: [f64; 3],
        n_a: [f64; 3],
        n_b: [f64; 3],
    }
    let mut visited: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut raw_segs: Vec<RawSeg> = Vec::new();

    for (&(u, v), &n_a) in &dir_normals {
        let undir = if u < v { (u, v) } else { (v, u) };
        if !visited.insert(undir) {
            continue;
        }
        let Some(&n_b) = dir_normals.get(&(v, u)) else {
            continue;
        };
        let cos_phi = dot3(n_a, n_b);
        // Must be a genuine sharp crease (~15 deg .. ~170 deg), not smooth cylinder facets.
        if cos_phi > 0.965 || cos_phi < -0.985 {
            continue;
        }
        let Some(e_dir) = normalize3(sub3(pts[v], pts[u])) else {
            continue;
        };
        // Convexity check: on face A (CCW outward), half-edge u->v is convex iff (n_a × n_b) · e_dir > 0.
        if dot3(cross3(n_a, n_b), e_dir) > 0.01 {
            raw_segs.push(RawSeg {
                p0: pts[u],
                p1: pts[v],
                n_a,
                n_b,
            });
        }
    }

    // Merge collinear contiguous segments with identical normal pair (generated after CSG splits).
    let mut merged: Vec<RawSeg> = Vec::new();
    for seg in raw_segs {
        let mut did_merge = false;
        for m in &mut merged {
            let same_normals = dot3(m.n_a, seg.n_a) > 0.999 && dot3(m.n_b, seg.n_b) > 0.999;
            let swapped_normals = dot3(m.n_a, seg.n_b) > 0.999 && dot3(m.n_b, seg.n_a) > 0.999;
            if !same_normals && !swapped_normals {
                continue;
            }
            let (Some(d1), Some(d2)) = (
                normalize3(sub3(m.p1, m.p0)),
                normalize3(sub3(seg.p1, seg.p0)),
            ) else {
                continue;
            };
            if dot3(d1, d2).abs() < 0.999 {
                continue;
            }
            if vec3_len(sub3(m.p1, seg.p0)) <= MERGE_TOL_MM {
                m.p1 = seg.p1;
                did_merge = true;
                break;
            } else if vec3_len(sub3(seg.p1, m.p0)) <= MERGE_TOL_MM {
                m.p0 = seg.p0;
                did_merge = true;
                break;
            } else if vec3_len(sub3(m.p1, seg.p1)) <= MERGE_TOL_MM {
                m.p1 = seg.p0;
                did_merge = true;
                break;
            } else if vec3_len(sub3(m.p0, seg.p0)) <= MERGE_TOL_MM {
                m.p0 = seg.p1;
                did_merge = true;
                break;
            }
        }
        if !did_merge {
            merged.push(seg);
        }
    }

    // Sort canonically by midpoint (z desc, y asc, x asc) so index 0 is always a top edge!
    merged.sort_by(|a, b| {
        let ma = scale3(add3(a.p0, a.p1), 0.5);
        let mb = scale3(add3(b.p0, b.p1), 0.5);
        mb[2]
            .partial_cmp(&ma[2])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                ma[1]
                    .partial_cmp(&mb[1])
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                ma[0]
                    .partial_cmp(&mb[0])
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    merged
        .into_iter()
        .enumerate()
        .map(|(idx, s)| SolidEdgeDef {
            topo_ref: TopoRef::new(
                owner_fid.0,
                TopoKind::Edge,
                TopoRole::CornerEdge,
                idx as u32,
            ),
            p0: s.p0,
            p1: s.p1,
            n_a: s.n_a,
            n_b: s.n_b,
        })
        .collect()
}

/// Apply `Fillet` or symmetric `Chamfer` along selected convex `SolidEdgeDef`s via CSG subtraction.
pub fn apply_edge_modify_csg(
    feature_id: FeatureNodeId,
    base: &CsgSolid,
    edges_to_cut: &[SolidEdgeDef],
    spec: &EdgeModifySpec,
) -> Result<(CsgSolid, Vec<TopoRef>), KernelError> {
    if edges_to_cut.is_empty() {
        return Err(KernelError::InvalidSolid(
            "no matching sharp convex edge found for fillet/chamfer".into(),
        ));
    }

    // Precompute all base vertices to detect whether an edge end is at an open solid boundary.
    let all_verts: Vec<[f64; 3]> = base
        .polys
        .iter()
        .flat_map(|p| p.verts.iter().copied())
        .collect();

    let mut current = base.clone();
    let mut new_refs = Vec::with_capacity(edges_to_cut.len());

    for (e_idx, edge) in edges_to_cut.iter().enumerate() {
        let e_vec = sub3(edge.p1, edge.p0);
        let e_len = vec3_len(e_vec);
        if e_len <= MERGE_TOL_MM * 10.0 {
            continue;
        }
        let e_dir = scale3(e_vec, 1.0 / e_len);
        let cos_phi = dot3(edge.n_a, edge.n_b).clamp(-0.98, 0.98);
        let phi = cos_phi.acos();
        let sin_phi = phi.sin().max(1e-6);

        // Inward tangent directions along Face A and Face B perpendicular to e_dir.
        let in_a = scale3(
            add3(scale3(edge.n_b, -1.0), scale3(edge.n_a, cos_phi)),
            1.0 / sin_phi,
        );
        let in_b = scale3(
            add3(scale3(edge.n_a, -1.0), scale3(edge.n_b, cos_phi)),
            1.0 / sin_phi,
        );

        // Extend slightly past p0/p1 whenever no base vertex lies further along -e_dir/+e_dir.
        let has_before_p0 = all_verts
            .iter()
            .any(|&v| dot3(sub3(v, edge.p0), e_dir) < -MERGE_TOL_MM * 10.0);
        let has_after_p1 = all_verts
            .iter()
            .any(|&v| dot3(sub3(v, edge.p1), e_dir) > MERGE_TOL_MM * 10.0);
        let ext0 = if has_before_p0 { 0.0 } else { 1.0 };
        let ext1 = if has_after_p1 { 0.0 } else { 1.0 };
        let start_p = sub3(edge.p0, scale3(e_dir, ext0));
        let sweep_len = e_len + ext0 + ext1;

        let role_name = match spec {
            EdgeModifySpec::Fillet { .. } => "fillet",
            EdgeModifySpec::Chamfer { .. } => "chamfer",
        };
        let mod_ref = TopoRef::new(
            feature_id.0,
            TopoKind::Face,
            TopoRole::Custom(role_name.into()),
            e_idx as u32,
        );
        let cap_ref = TopoRef::new(
            feature_id.0,
            TopoKind::Face,
            TopoRole::Custom("cutter_cap".into()),
            e_idx as u32,
        );

        let cutter = match *spec {
            EdgeModifySpec::Chamfer { distance_mm } => {
                if distance_mm >= e_len * 2.0 {
                    return Err(KernelError::InvalidSolid(
                        "chamfer distance exceeds target geometry".into(),
                    ));
                }
                let eps = distance_mm * 0.5 + 0.5;
                // Strictly convex pentagon cross-section in (n_a, n_b) plane:
                // Q_a -> B_a -> B_mid -> B_b -> Q_b
                let q_a = scale3(in_a, distance_mm);
                let q_b = scale3(in_b, distance_mm);
                let b_a = add3(q_a, scale3(edge.n_a, eps));
                let b_mid = scale3(add3(edge.n_a, edge.n_b), eps);
                let b_b = add3(q_b, scale3(edge.n_b, eps));
                let ring_offsets = [q_a, b_a, b_mid, b_b, q_b];
                build_convex_ring_cutter(
                    &ring_offsets,
                    start_p,
                    e_dir,
                    sweep_len,
                    &mod_ref,
                    &cap_ref,
                    4,
                )?
            }
            EdgeModifySpec::Fillet {
                radius_mm,
                segments,
            } => {
                let segs = (segments as usize).clamp(2, 24);
                // Fillet cylinder center offset from p0: dot(n_a, C_off) = -R, dot(n_b, C_off) = -R.
                let c_off = scale3(add3(edge.n_a, edge.n_b), -radius_mm / (1.0 + cos_phi));
                let half_cos = (phi * 0.5).cos().max(0.15);
                let r_outer = (radius_mm / half_cos) * 1.6 + 0.5;
                // Orthogonal basis (n_a, e_perp) spanning the normal plane from n_a (0) to n_b (phi).
                let e_perp = scale3(sub3(edge.n_b, scale3(edge.n_a, cos_phi)), 1.0 / sin_phi);

                let mut polys = Vec::with_capacity(segs * 6);
                let end_off = scale3(e_dir, sweep_len);
                for k in 0..segs {
                    let th0 = phi * (k as f64) / (segs as f64);
                    let th1 = phi * ((k + 1) as f64) / (segs as f64);
                    let dir0 = add3(scale3(edge.n_a, th0.cos()), scale3(e_perp, th0.sin()));
                    let dir1 = add3(scale3(edge.n_a, th1.cos()), scale3(e_perp, th1.sin()));

                    let a0 = add3(c_off, scale3(dir0, radius_mm));
                    let a1 = add3(c_off, scale3(dir1, radius_mm));
                    let b1 = add3(c_off, scale3(dir1, r_outer));
                    let b0 = add3(c_off, scale3(dir0, r_outer));

                    // Build closed 6-face convex quad prism for sector k, ensuring outward normals.
                    let quad = [a0, b0, b1, a1];
                    let sector = build_convex_ring_cutter(
                        &quad, start_p, e_dir, sweep_len, &mod_ref, &cap_ref, 3,
                    )?;
                    let _ = end_off;
                    polys.extend(sector.polys);
                }
                // Wait: adjacent sectors share internal radial walls; instead build ONE closed
                // prism from the S convex quad sectors without internal walls!
                let _ = polys;
                build_fillet_annulus_cutter(
                    c_off, edge.n_a, e_perp, phi, radius_mm, r_outer, segs, start_p, e_dir,
                    sweep_len, &mod_ref, &cap_ref,
                )?
            }
        };

        current = csg_boolean(BooleanKind::Subtract, &current, &cutter)?;
        new_refs.push(mod_ref);
    }

    Ok((current, new_refs))
}

/// Build a closed outward-oriented prism from a convex 2D cross-section of 3D offsets around `start_p`,
/// tagging side wall `bevel_side_index` with `mod_ref` and other walls with `cap_ref`.
fn build_convex_ring_cutter(
    offsets: &[[f64; 3]],
    start_p: [f64; 3],
    e_dir: [f64; 3],
    sweep_len: f64,
    mod_ref: &TopoRef,
    cap_ref: &TopoRef,
    bevel_side_index: usize,
) -> Result<CsgSolid, KernelError> {
    let m = offsets.len();
    let end_shift = scale3(e_dir, sweep_len);
    let mut ring0: Vec<[f64; 3]> = offsets.iter().map(|&o| add3(start_p, o)).collect();
    // Ensure ring0 is CCW with respect to +e_dir.
    let n_ring = newell_normal(&ring0);
    let mut bevel_idx = bevel_side_index;
    if dot3(n_ring, e_dir) < 0.0 {
        ring0.reverse();
        // After reversing [0..m-1], old edge (m-1 -> 0) becomes (0 -> m-1), i.e. index m-1 if bevel was m-1!
        bevel_idx = (m - 1) - bevel_side_index;
    }
    let ring1: Vec<[f64; 3]> = ring0.iter().map(|&p| add3(p, end_shift)).collect();

    let mut polys = Vec::with_capacity((m - 2) * 2 + m);
    for k in 1..(m - 1) {
        if let Some(bot) =
            CsgPoly::from_verts(vec![ring0[0], ring0[k + 1], ring0[k]], cap_ref.clone())
        {
            polys.push(bot);
        }
        if let Some(top) =
            CsgPoly::from_verts(vec![ring1[0], ring1[k], ring1[k + 1]], cap_ref.clone())
        {
            polys.push(top);
        }
    }
    for i in 0..m {
        let j = (i + 1) % m;
        let tref = if i == bevel_idx {
            mod_ref.clone()
        } else {
            cap_ref.clone()
        };
        if let Some(side) = CsgPoly::from_verts(vec![ring0[i], ring0[j], ring1[j], ring1[i]], tref)
        {
            polys.push(side);
        }
    }
    Ok(CsgSolid { polys })
}

/// Build a single closed, convex-triangulated spandrel cutter prism for `Fillet` (`segs` inner facets).
#[allow(clippy::too_many_arguments)]
fn build_fillet_annulus_cutter(
    c_off: [f64; 3],
    n_a: [f64; 3],
    e_perp: [f64; 3],
    phi: f64,
    r_inner: f64,
    r_outer: f64,
    segs: usize,
    start_p: [f64; 3],
    e_dir: [f64; 3],
    sweep_len: f64,
    mod_ref: &TopoRef,
    cap_ref: &TopoRef,
) -> Result<CsgSolid, KernelError> {
    let end_shift = scale3(e_dir, sweep_len);
    let mut inner0 = Vec::with_capacity(segs + 1);
    let mut outer0 = Vec::with_capacity(segs + 1);
    for k in 0..=segs {
        let th = phi * (k as f64) / (segs as f64);
        let dir = add3(scale3(n_a, th.cos()), scale3(e_perp, th.sin()));
        inner0.push(add3(start_p, add3(c_off, scale3(dir, r_inner))));
        outer0.push(add3(start_p, add3(c_off, scale3(dir, r_outer))));
    }
    let inner1: Vec<[f64; 3]> = inner0.iter().map(|&p| add3(p, end_shift)).collect();
    let outer1: Vec<[f64; 3]> = outer0.iter().map(|&p| add3(p, end_shift)).collect();

    // Check orientation of sector 0 quad (inner0[0], outer0[0], outer0[1], inner0[1]) vs +e_dir.
    let test_n = cross3(sub3(outer0[0], inner0[0]), sub3(inner0[1], inner0[0]));
    let ccw_with_edir = dot3(test_n, e_dir) > 0.0;

    let mut polys = Vec::with_capacity(segs * 6 + 4);
    for k in 0..segs {
        let (b_t1, b_t2, t_t1, t_t2, in_wall, out_wall) = if ccw_with_edir {
            (
                vec![inner0[k], inner0[k + 1], outer0[k + 1]],
                vec![inner0[k], outer0[k + 1], outer0[k]],
                vec![inner1[k], outer1[k + 1], inner1[k + 1]],
                vec![inner1[k], outer1[k], outer1[k + 1]],
                vec![inner0[k + 1], inner0[k], inner1[k], inner1[k + 1]],
                vec![outer0[k], outer0[k + 1], outer1[k + 1], outer1[k]],
            )
        } else {
            (
                vec![inner0[k], outer0[k + 1], inner0[k + 1]],
                vec![inner0[k], outer0[k], outer0[k + 1]],
                vec![inner1[k], inner1[k + 1], outer1[k + 1]],
                vec![inner1[k], outer1[k + 1], outer1[k]],
                vec![inner0[k], inner0[k + 1], inner1[k + 1], inner1[k]],
                vec![outer0[k + 1], outer0[k], outer1[k], outer1[k + 1]],
            )
        };
        for tri in [b_t1, b_t2, t_t1, t_t2] {
            if let Some(cp) = CsgPoly::from_verts(tri, cap_ref.clone()) {
                polys.push(cp);
            }
        }
        if let Some(cp) = CsgPoly::from_verts(in_wall, mod_ref.clone()) {
            polys.push(cp);
        }
        if let Some(cp) = CsgPoly::from_verts(out_wall, cap_ref.clone()) {
            polys.push(cp);
        }
    }
    // Close the two radial end walls at k = 0 and k = segs.
    let (wall0, wall_end) = if ccw_with_edir {
        (
            vec![inner0[0], outer0[0], outer1[0], inner1[0]],
            vec![outer0[segs], inner0[segs], inner1[segs], outer1[segs]],
        )
    } else {
        (
            vec![outer0[0], inner0[0], inner1[0], outer1[0]],
            vec![inner0[segs], outer0[segs], outer1[segs], inner1[segs]],
        )
    };
    if let Some(cp) = CsgPoly::from_verts(wall0, cap_ref.clone()) {
        polys.push(cp);
    }
    if let Some(cp) = CsgPoly::from_verts(wall_end, cap_ref.clone()) {
        polys.push(cp);
    }

    Ok(CsgSolid { polys })
}
