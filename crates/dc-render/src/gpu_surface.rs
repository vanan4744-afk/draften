//! Native `wgpu` line-list vertex pipeline definition and adapter probe.
//!
//! Available in two modes:
//! - Default (zero GPU dep): exposes `GpuLineVertex` layout & `LINE_SHADER_WGSL`
//!   so vertex encoding and shaders stay tested even on headless machines.
//! - Feature `native-wgpu`: enables real `wgpu` Vulkan/Metal/DX12 adapter probing.

use crate::RenderScene;

/// WGSL shader rendering origin-relative `f32` line segments with per-vertex RGBA color.
pub const LINE_SHADER_WGSL: &str = r#"
struct CameraUniform {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.clip_pos = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

/// Packed GPU vertex matching `LINE_SHADER_WGSL` attribute locations.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuLineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// Convert a `RenderScene` (already origin-relative `f32`) into a flat GPU line-list vertex buffer.
pub fn build_line_vertices(scene: &RenderScene) -> Vec<GpuLineVertex> {
    let mut out = Vec::with_capacity(scene.segments.len() * 2);
    for seg in &scene.segments {
        let color = [
            f32::from(seg.color.r) / 255.0,
            f32::from(seg.color.g) / 255.0,
            f32::from(seg.color.b) / 255.0,
            f32::from(seg.color.a) / 255.0,
        ];
        out.push(GpuLineVertex {
            position: seg.start_gpu,
            color,
        });
        out.push(GpuLineVertex {
            position: seg.end_gpu,
            color,
        });
    }
    out
}

/// Summary returned when probing native Vulkan/Metal/DX12 GPU adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuAdapterSummary {
    pub name: String,
    pub backend: String,
}

#[cfg(feature = "native-wgpu")]
pub fn probe_default_adapter() -> Option<GpuAdapterSummary> {
    let instance = wgpu::Instance::default();
    let adapter =
        pollster_block_on_request(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))?;
    let info = adapter.get_info();
    Some(GpuAdapterSummary {
        name: info.name,
        backend: format!("{:?}", info.backend),
    })
}

#[cfg(feature = "native-wgpu")]
fn pollster_block_on_request<F: std::future::Future>(fut: F) -> F::Output {
    let waker = std::task::Waker::noop();
    let mut cx = std::task::Context::from_waker(waker);
    let mut pinned = std::pin::pin!(fut);
    loop {
        match pinned.as_mut().poll(&mut cx) {
            std::task::Poll::Ready(val) => return val,
            std::task::Poll::Pending => std::thread::yield_now(),
        }
    }
}
