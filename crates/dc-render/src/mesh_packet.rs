//! Zero-JSON little-endian binary mesh packet (`DRFM`) for desktop/WebGL2/wgpu transport.
//!
//! Layout (`DRFM` magic, version 1, all integers/floats little-endian):
//! - Header (**48 bytes**):
//!   - `[0..4]`   magic `b"DRFM"`
//!   - `[4..8]`   version `1u32`
//!   - `[8..12]`  vertex_count `u32`
//!   - `[12..16]` tri_index_count `u32` (`% 3 == 0`)
//!   - `[16..20]` edge_index_count `u32` (`% 2 == 0`)
//!   - `[20..24]` mesh_count `u32`
//!   - `[24..48]` origin_offset_mm `[f64; 3]` (full `f64` precision on the wire)
//! - Payload streams (contiguous, zero padding, directly usable by TypedArrays / GPU upload):
//!   - `positions_f32`: `vertex_count * 3` × `f32` (origin-relative via `FloatingOrigin::to_gpu_f32`)
//!   - `normals_f32`:   `vertex_count * 3` × `f32`
//!   - `colors_rgba8`:  `vertex_count * 4` × `u8`
//!   - `face_ids_u32`:  `vertex_count` × `u32` (persistent `TopoRef::gpu_face_id()`)
//!   - `tri_indices`:   `tri_index_count` × `u32`
//!   - `edge_indices`:  `edge_index_count` × `u32`

use dc_doc::Document;
use dc_kernel_ffi::{
    evaluate_dag_solids, GeometryKernel, KernelError, SolidData, TessellationCache,
};
use dc_math::{FloatingOrigin, Point3};
use std::fmt;

pub const MESH_PACKET_MAGIC: [u8; 4] = *b"DRFM";
pub const MESH_PACKET_VERSION: u32 = 1;
pub const MESH_PACKET_HEADER_BYTES: usize = 48;
/// Safety guard against malformed or adversarial packets (max 2M vertices).
pub const MAX_PACKET_VERTICES: usize = 2_000_000;
pub const MAX_PACKET_INDICES: usize = 6_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshPacketError {
    TruncatedHeader,
    BadMagic,
    UnsupportedVersion(u32),
    InvalidCounts(&'static str),
    LengthMismatch { expected: usize, actual: usize },
    IndexOutOfBounds { index: u32, vertex_count: usize },
    Overflow,
}

impl fmt::Display for MeshPacketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedHeader => write!(f, "DRFM header truncated"),
            Self::BadMagic => write!(f, "invalid DRFM magic bytes"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported DRFM version {v}"),
            Self::InvalidCounts(msg) => write!(f, "invalid DRFM counts: {msg}"),
            Self::LengthMismatch { expected, actual } => {
                write!(
                    f,
                    "DRFM byte length mismatch: expected {expected}, got {actual}"
                )
            }
            Self::IndexOutOfBounds {
                index,
                vertex_count,
            } => write!(
                f,
                "DRFM index {index} out of bounds for {vertex_count} vertices"
            ),
            Self::Overflow => write!(f, "DRFM byte size overflow"),
        }
    }
}

impl std::error::Error for MeshPacketError {}

/// Packed GPU-ready mesh scene ready for raw binary transport (`tauri::ipc::Response` / HTTP octet-stream).
#[derive(Debug, Clone, PartialEq)]
pub struct BinaryMeshPacket {
    pub origin_offset_mm: Point3,
    pub mesh_count: u32,
    pub positions_f32: Vec<f32>,
    pub normals_f32: Vec<f32>,
    pub colors_rgba8: Vec<u8>,
    pub face_ids_u32: Vec<u32>,
    pub tri_indices_u32: Vec<u32>,
    pub edge_indices_u32: Vec<u32>,
}

impl BinaryMeshPacket {
    pub fn empty(origin_offset_mm: Point3) -> Self {
        Self {
            origin_offset_mm,
            mesh_count: 0,
            positions_f32: Vec::new(),
            normals_f32: Vec::new(),
            colors_rgba8: Vec::new(),
            face_ids_u32: Vec::new(),
            tri_indices_u32: Vec::new(),
            edge_indices_u32: Vec::new(),
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.positions_f32.len() / 3
    }

    pub fn triangle_count(&self) -> usize {
        self.tri_indices_u32.len() / 3
    }

    pub fn encode_binary(&self) -> Result<Vec<u8>, MeshPacketError> {
        let v_count = self.vertex_count();
        if self.positions_f32.len() != v_count * 3
            || self.normals_f32.len() != v_count * 3
            || self.colors_rgba8.len() != v_count * 4
            || self.face_ids_u32.len() != v_count
        {
            return Err(MeshPacketError::InvalidCounts(
                "vertex attribute array lengths do not match",
            ));
        }
        if self.tri_indices_u32.len() % 3 != 0 || self.edge_indices_u32.len() % 2 != 0 {
            return Err(MeshPacketError::InvalidCounts(
                "triangle indices must be %3==0 and edge indices %2==0",
            ));
        }
        let v_u32 = u32::try_from(v_count).map_err(|_| MeshPacketError::Overflow)?;
        let tri_u32 =
            u32::try_from(self.tri_indices_u32.len()).map_err(|_| MeshPacketError::Overflow)?;
        let edge_u32 =
            u32::try_from(self.edge_indices_u32.len()).map_err(|_| MeshPacketError::Overflow)?;

        let total_bytes = compute_payload_bytes(
            v_count,
            self.tri_indices_u32.len(),
            self.edge_indices_u32.len(),
        )?
        .checked_add(MESH_PACKET_HEADER_BYTES)
        .ok_or(MeshPacketError::Overflow)?;
        let mut buf = Vec::with_capacity(total_bytes);

        buf.extend_from_slice(&MESH_PACKET_MAGIC);
        buf.extend_from_slice(&MESH_PACKET_VERSION.to_le_bytes());
        buf.extend_from_slice(&v_u32.to_le_bytes());
        buf.extend_from_slice(&tri_u32.to_le_bytes());
        buf.extend_from_slice(&edge_u32.to_le_bytes());
        buf.extend_from_slice(&self.mesh_count.to_le_bytes());
        buf.extend_from_slice(&self.origin_offset_mm.x.to_le_bytes());
        buf.extend_from_slice(&self.origin_offset_mm.y.to_le_bytes());
        buf.extend_from_slice(&self.origin_offset_mm.z.to_le_bytes());

        for &v in &self.positions_f32 {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        for &n in &self.normals_f32 {
            buf.extend_from_slice(&n.to_le_bytes());
        }
        buf.extend_from_slice(&self.colors_rgba8);
        for &fid in &self.face_ids_u32 {
            buf.extend_from_slice(&fid.to_le_bytes());
        }
        for &idx in &self.tri_indices_u32 {
            buf.extend_from_slice(&idx.to_le_bytes());
        }
        for &idx in &self.edge_indices_u32 {
            buf.extend_from_slice(&idx.to_le_bytes());
        }

        debug_assert_eq!(buf.len(), total_bytes);
        Ok(buf)
    }

    pub fn decode_binary(bytes: &[u8]) -> Result<Self, MeshPacketError> {
        if bytes.len() < MESH_PACKET_HEADER_BYTES {
            return Err(MeshPacketError::TruncatedHeader);
        }
        let magic = &bytes[0..4];
        if magic != MESH_PACKET_MAGIC {
            return Err(MeshPacketError::BadMagic);
        }
        let version = read_u32(bytes, 4)?;
        if version != MESH_PACKET_VERSION {
            return Err(MeshPacketError::UnsupportedVersion(version));
        }
        let v_count = read_u32(bytes, 8)? as usize;
        let tri_count = read_u32(bytes, 12)? as usize;
        let edge_count = read_u32(bytes, 16)? as usize;
        let mesh_count = read_u32(bytes, 20)?;
        let origin_offset_mm = Point3 {
            x: read_f64(bytes, 24)?,
            y: read_f64(bytes, 32)?,
            z: read_f64(bytes, 40)?,
        };

        if v_count > MAX_PACKET_VERTICES
            || tri_count > MAX_PACKET_INDICES
            || edge_count > MAX_PACKET_INDICES
            || tri_count % 3 != 0
            || edge_count % 2 != 0
        {
            return Err(MeshPacketError::InvalidCounts(
                "counts exceed safety bounds or alignment",
            ));
        }

        let expected = compute_payload_bytes(v_count, tri_count, edge_count)?
            .checked_add(MESH_PACKET_HEADER_BYTES)
            .ok_or(MeshPacketError::Overflow)?;
        if bytes.len() != expected {
            return Err(MeshPacketError::LengthMismatch {
                expected,
                actual: bytes.len(),
            });
        }

        let mut cur = MESH_PACKET_HEADER_BYTES;
        let mut positions_f32 = Vec::with_capacity(v_count * 3);
        for _ in 0..(v_count * 3) {
            positions_f32.push(read_f32(bytes, cur)?);
            cur += 4;
        }
        let mut normals_f32 = Vec::with_capacity(v_count * 3);
        for _ in 0..(v_count * 3) {
            normals_f32.push(read_f32(bytes, cur)?);
            cur += 4;
        }
        let color_end = cur + v_count * 4;
        let colors_rgba8 = bytes[cur..color_end].to_vec();
        cur = color_end;

        let mut face_ids_u32 = Vec::with_capacity(v_count);
        for _ in 0..v_count {
            face_ids_u32.push(read_u32(bytes, cur)?);
            cur += 4;
        }
        let mut tri_indices_u32 = Vec::with_capacity(tri_count);
        for _ in 0..tri_count {
            let idx = read_u32(bytes, cur)?;
            if idx as usize >= v_count {
                return Err(MeshPacketError::IndexOutOfBounds {
                    index: idx,
                    vertex_count: v_count,
                });
            }
            tri_indices_u32.push(idx);
            cur += 4;
        }
        let mut edge_indices_u32 = Vec::with_capacity(edge_count);
        for _ in 0..edge_count {
            let idx = read_u32(bytes, cur)?;
            if idx as usize >= v_count {
                return Err(MeshPacketError::IndexOutOfBounds {
                    index: idx,
                    vertex_count: v_count,
                });
            }
            edge_indices_u32.push(idx);
            cur += 4;
        }

        Ok(Self {
            origin_offset_mm,
            mesh_count,
            positions_f32,
            normals_f32,
            colors_rgba8,
            face_ids_u32,
            tri_indices_u32,
            edge_indices_u32,
        })
    }
}

fn compute_payload_bytes(
    v_count: usize,
    tri_count: usize,
    edge_count: usize,
) -> Result<usize, MeshPacketError> {
    // Per vertex: pos(12) + norm(12) + color(4) + face_id(4) = 32 bytes
    let v_bytes = v_count.checked_mul(32).ok_or(MeshPacketError::Overflow)?;
    let tri_bytes = tri_count.checked_mul(4).ok_or(MeshPacketError::Overflow)?;
    let edge_bytes = edge_count.checked_mul(4).ok_or(MeshPacketError::Overflow)?;
    v_bytes
        .checked_add(tri_bytes)
        .and_then(|s| s.checked_add(edge_bytes))
        .ok_or(MeshPacketError::Overflow)
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, MeshPacketError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(MeshPacketError::TruncatedHeader)?;
    let arr: [u8; 4] = slice
        .try_into()
        .map_err(|_| MeshPacketError::TruncatedHeader)?;
    Ok(u32::from_le_bytes(arr))
}

fn read_f32(bytes: &[u8], offset: usize) -> Result<f32, MeshPacketError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or(MeshPacketError::TruncatedHeader)?;
    let arr: [u8; 4] = slice
        .try_into()
        .map_err(|_| MeshPacketError::TruncatedHeader)?;
    Ok(f32::from_le_bytes(arr))
}

fn read_f64(bytes: &[u8], offset: usize) -> Result<f64, MeshPacketError> {
    let slice = bytes
        .get(offset..offset + 8)
        .ok_or(MeshPacketError::TruncatedHeader)?;
    let arr: [u8; 8] = slice
        .try_into()
        .map_err(|_| MeshPacketError::TruncatedHeader)?;
    Ok(f64::from_le_bytes(arr))
}

/// Build a combined zero-JSON [`BinaryMeshPacket`] from all active 3D bodies in `doc.feature_dag`
/// (primitives, extrudes, cuts, revolves, booleans, fillets, and chamfers).
pub fn build_scene_mesh_packet(
    doc: &Document,
    kernel: &dyn GeometryKernel,
    cache: &TessellationCache,
    deflection_mm: f64,
) -> Result<BinaryMeshPacket, KernelError> {
    let eval = evaluate_dag_solids(&doc.feature_dag, kernel)?;
    build_packet_from_bodies(
        &eval.active_bodies,
        doc.origin,
        kernel,
        cache,
        deflection_mm,
    )
}

/// Assemble a [`BinaryMeshPacket`] directly from pre-evaluated active [`SolidData`] bodies.
pub fn build_packet_from_bodies(
    bodies: &[SolidData],
    origin: FloatingOrigin,
    kernel: &dyn GeometryKernel,
    cache: &TessellationCache,
    deflection_mm: f64,
) -> Result<BinaryMeshPacket, KernelError> {
    let mut packet = BinaryMeshPacket::empty(origin.offset_mm);

    for solid in bodies {
        let mesh = cache.get_or_tessellate(kernel, solid, deflection_mm)?;
        let base_v = packet.vertex_count() as u32;
        let v_count = mesh.vertex_count();

        for i in 0..v_count {
            let p = Point3 {
                x: mesh.positions_f64[i * 3],
                y: mesh.positions_f64[i * 3 + 1],
                z: mesh.positions_f64[i * 3 + 2],
            };
            // Mandatory RTE origin subtraction (AGENTS.md §4.1)
            let gpu_p = origin.to_gpu_f32(p);
            packet.positions_f32.extend_from_slice(&gpu_p);
            packet.normals_f32.push(mesh.normals_f64[i * 3] as f32);
            packet.normals_f32.push(mesh.normals_f64[i * 3 + 1] as f32);
            packet.normals_f32.push(mesh.normals_f64[i * 3 + 2] as f32);
            packet.colors_rgba8.extend_from_slice(&solid.color);
            packet.face_ids_u32.push(mesh.face_ids[i]);
        }

        for &idx in &mesh.tri_indices {
            packet.tri_indices_u32.push(base_v + idx);
        }
        for &idx in &mesh.edge_indices {
            packet.edge_indices_u32.push(base_v + idx);
        }
        packet.mesh_count += 1;
    }

    Ok(packet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_doc::{DagNodeKind, FeatureDag, FeatureNodeId, PrimitiveSpec};
    use dc_kernel_ffi::AnalyticalKernel;

    #[test]
    fn drfm_roundtrip_and_corruption_guards() -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = Document::new("DRFM Test");
        let mut dag = FeatureDag::new();
        dag.add_node(
            FeatureNodeId::new(),
            "Box",
            DagNodeKind::SolidPrimitive {
                primitive: PrimitiveSpec::Box {
                    width_mm: 20.0,
                    depth_mm: 15.0,
                    height_mm: 10.0,
                },
                origin_mm: Point3::new(0.0, 0.0, 0.0)?,
                color: [72, 130, 210, 255],
            },
            Vec::new(),
        )?;
        doc.feature_dag = dag;

        let kernel = AnalyticalKernel::new();
        let cache = TessellationCache::new();
        let packet = build_scene_mesh_packet(&doc, &kernel, &cache, 0.1)?;
        assert_eq!(packet.mesh_count, 1);
        assert!(packet.triangle_count() == 12);

        let bytes = packet.encode_binary()?;
        assert_eq!(&bytes[0..4], b"DRFM");
        let decoded = BinaryMeshPacket::decode_binary(&bytes)?;
        assert_eq!(decoded, packet);

        // Corrupt magic
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert_eq!(
            BinaryMeshPacket::decode_binary(&bad),
            Err(MeshPacketError::BadMagic)
        );

        // Truncated packet
        assert_eq!(
            BinaryMeshPacket::decode_binary(&bytes[..10]),
            Err(MeshPacketError::TruncatedHeader)
        );
        // Trailing byte
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(matches!(
            BinaryMeshPacket::decode_binary(&extra),
            Err(MeshPacketError::LengthMismatch { .. })
        ));
        Ok(())
    }
}
