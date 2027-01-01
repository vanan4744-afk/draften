//! Pure-Rust `f64` [`AnalyticalKernel`] generating closed, outward-CCW 2-manifold
//! meshes with persistent `TopoRef` face IDs and `HistoryMapping` transitions.

use crate::{GeometryKernel, KernelError, MassProperties, SolidData, SolidMesh};
use dc_doc::{
    FeatureNodeId, HistoryMapping, HistoryTransition, PrimitiveSpec, TopoKind, TopoRef, TopoRole,
};
use dc_math::Point3;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// Default zero-OCCT kernel backend used in unit tests, CI, and Android fallback.
#[derive(Debug, Default)]
pub struct AnalyticalKernel;

impl AnalyticalKernel {
    pub fn new() -> Self {
        Self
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
        let mut history = HistoryMapping::new();
        if let Some(prev) = previous_refs {
            for old_ref in prev {
                if let Some(matching) = topo_refs.iter().find(|n| {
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
            origin_mm,
            color,
            shape_hash: spec.deterministic_hash(),
            topo_refs,
            history,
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

fn build_primitive_topo_refs(feature_id: FeatureNodeId, spec: &PrimitiveSpec) -> Vec<TopoRef> {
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

fn quantize_pos(x: f64, y: f64, z: f64) -> (i64, i64, i64) {
    // 1e-6 mm quantization matching centralized LINEAR_EPS_MM
    const INV_EPS: f64 = 1e6;
    (
        (x * INV_EPS).round() as i64,
        (y * INV_EPS).round() as i64,
        (z * INV_EPS).round() as i64,
    )
}

/// Verify that a mesh forms a closed orientable 2-manifold (`V - E + F = 2` and
/// every directed half-edge `(u, v)` appears once with exactly one opposite `(v, u)`).
pub fn verify_manifold(mesh: &SolidMesh) -> ManifoldReport {
    let mut pos_to_id: BTreeMap<(i64, i64, i64), u32> = BTreeMap::new();
    let mut welded: Vec<u32> = Vec::with_capacity(mesh.vertex_count());
    let mut next_id: u32 = 0;

    for i in 0..mesh.vertex_count() {
        let key = quantize_pos(
            mesh.positions_f64[i * 3],
            mesh.positions_f64[i * 3 + 1],
            mesh.positions_f64[i * 3 + 2],
        );
        let id = *pos_to_id.entry(key).or_insert_with(|| {
            let cur = next_id;
            next_id += 1;
            cur
        });
        welded.push(id);
    }

    let mut half_edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut undirected: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut face_count = 0usize;

    for tri in mesh.tri_indices.chunks_exact(3) {
        let a = welded[tri[0] as usize];
        let b = welded[tri[1] as usize];
        let c = welded[tri[2] as usize];
        if a == b || b == c || c == a {
            continue;
        }
        face_count += 1;
        for (u, v) in [(a, b), (b, c), (c, a)] {
            *half_edges.entry((u, v)).or_insert(0) += 1;
            undirected.insert(if u < v { (u, v) } else { (v, u) });
        }
    }

    let mut unmatched = 0usize;
    for (&(u, v), &count) in &half_edges {
        if count != 1 || half_edges.get(&(v, u)).copied().unwrap_or(0) != 1 {
            unmatched += 1;
        }
    }

    let v = next_id as i64;
    let e = undirected.len() as i64;
    let f = face_count as i64;
    let euler = v - e + f;

    ManifoldReport {
        is_manifold: face_count > 0 && unmatched == 0 && euler == 2,
        vertex_count: next_id as usize,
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
