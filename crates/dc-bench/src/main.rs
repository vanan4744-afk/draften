//! Baseline §7D benchmark harness for Draften.
//!
//! Honest measurement scope:
//! - Measures **CPU geometry insertion, CommandBus execution, RTE f64->f32
//!   extraction, .drf atomic save/load cycle RSS, and p95 frame-prep latency**.
//! - Does NOT fake GPU vsync FPS or Android hardware metrics; GPU display FPS
//!   must be measured on real windowing hardware once the native `wgpu` surface
//!   is attached.

use dc_cmd::{CommandBus, CommandEnvelope, CommandPayload, CommandSource};
use dc_doc::{Document, EntityId};
use dc_io::{load_dcore, save_dcore_atomic, SecurityLimits};
use dc_math::{FloatingOrigin, Point2, Point3};
use dc_render::{extract_scene, DEFAULT_CIRCLE_SEGMENTS};
use serde::Serialize;
use std::fs;
use std::time::Instant;
use tempfile::tempdir;

#[derive(Debug, Serialize)]
struct BenchReport {
    mode: &'static str,
    note: &'static str,
    rss_empty_kb: Option<u64>,
    lines_2d_count: usize,
    lines_2d_insert_ms: f64,
    lines_2d_extract_p50_ms: f64,
    lines_2d_extract_p95_ms: f64,
    lines_2d_target_ms: f64,
    lines_2d_meets_cpu_prep_target: bool,
    entities_1k_extract_p95_ms: f64,
    entities_5k_extract_p95_ms: f64,
    open_close_cycles: usize,
    rss_before_cycles_kb: Option<u64>,
    rss_after_cycles_kb: Option<u64>,
    rss_cycle_delta_kb: Option<i64>,
}

fn read_vm_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb_str = rest.split_whitespace().next()?;
            return kb_str.parse::<u64>().ok();
        }
    }
    None
}

fn build_line_doc(count: usize) -> Result<(CommandBus, f64), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let mut bus = CommandBus::new(Document::new("Bench Lines"));
    let origin = FloatingOrigin::new(Point3::new(785_432_000.0, 9_215_678_000.0, 0.0)?)?;
    bus.execute(CommandEnvelope::new(
        CommandSource::Script,
        CommandPayload::SetOriginOffset { origin },
    ))?;

    for i in 0..count {
        let base = (i % 500) as f64 * 2.0;
        let row = (i / 500) as f64 * 3.0;
        bus.execute(CommandEnvelope::new(
            CommandSource::Script,
            CommandPayload::AddLine2D {
                id: EntityId::new(),
                layer_id: None,
                start: Point2::new(origin.offset_mm.x + base, origin.offset_mm.y + row)?,
                end: Point2::new(
                    origin.offset_mm.x + base + 1.5,
                    origin.offset_mm.y + row + 1.2,
                )?,
                rationale: None,
            },
        ))?;
    }
    Ok((bus, t0.elapsed().as_secs_f64() * 1000.0))
}

fn percentile_ms(samples: &mut [f64], p: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    samples.sort_by(|a, b| a.total_cmp(b));
    let idx = ((samples.len() as f64 - 1.0) * p).round() as usize;
    samples[idx.min(samples.len() - 1)]
}

fn measure_extract_percentiles(doc: &Document, iterations: usize) -> (f64, f64) {
    let mut samples = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let t0 = Instant::now();
        let scene = extract_scene(doc, DEFAULT_CIRCLE_SEGMENTS);
        let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(scene.segments.len());
        samples.push(elapsed);
    }
    let p50 = percentile_ms(&mut samples, 0.50);
    let p95 = percentile_ms(&mut samples, 0.95);
    (p50, p95)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    let line_count = if smoke { 5_000 } else { 50_000 };
    let iters = if smoke { 8 } else { 25 };
    let cycles = if smoke { 5 } else { 20 };

    let rss_empty_kb = read_vm_rss_kb();

    let (bus_lines, lines_2d_insert_ms) = build_line_doc(line_count)?;
    let (p50, p95) = measure_extract_percentiles(bus_lines.committed_document(), iters);

    let (bus_1k, _) = build_line_doc(1_000)?;
    let (_, p95_1k) = measure_extract_percentiles(bus_1k.committed_document(), iters);

    let (bus_5k, _) = build_line_doc(5_000)?;
    let (_, p95_5k) = measure_extract_percentiles(bus_5k.committed_document(), iters);

    // 20× open/close .drf cycle RSS check
    let dir = tempdir()?;
    let target = dir.path().join("cycle.drf");
    save_dcore_atomic(bus_1k.committed_document(), &target)?;
    let rss_before_cycles_kb = read_vm_rss_kb();
    for _ in 0..cycles {
        let loaded = load_dcore(&target, SecurityLimits::default())?;
        save_dcore_atomic(&loaded.document, &target)?;
    }
    let rss_after_cycles_kb = read_vm_rss_kb();
    let rss_cycle_delta_kb = match (rss_before_cycles_kb, rss_after_cycles_kb) {
        (Some(before), Some(after)) => Some(after as i64 - before as i64),
        _ => None,
    };

    let report = BenchReport {
        mode: if smoke { "smoke" } else { "full" },
        note: "CPU-side CommandBus + RTE f64->f32 extraction + .drf IO only; GPU vsync FPS requires native window/hardware.",
        rss_empty_kb,
        lines_2d_count: line_count,
        lines_2d_insert_ms,
        lines_2d_extract_p50_ms: p50,
        lines_2d_extract_p95_ms: p95,
        lines_2d_target_ms: 16.7,
        lines_2d_meets_cpu_prep_target: p95 <= 16.7,
        entities_1k_extract_p95_ms: p95_1k,
        entities_5k_extract_p95_ms: p95_5k,
        open_close_cycles: cycles,
        rss_before_cycles_kb,
        rss_after_cycles_kb,
        rss_cycle_delta_kb,
    };

    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
