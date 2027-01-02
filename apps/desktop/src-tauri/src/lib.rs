//! Tauri v2 IPC commands wrapping Draften's real Rust `CommandBus`, `dc-io`, and `dc-render`.
//!
//! Response shapes match `crates/dc-server/src/main.rs` so `apps/desktop/src/api.ts`
//! works identically over native Tauri IPC (desktop/Android) and HTTP loopback (browser/dev).

use dc_cmd::{
    find_osnap_with_anchor, CommandBus, CommandEnvelope, CommandOutcome, CommandSource,
    OsnapConfig, SnapCandidate,
};
use dc_doc::Document;
use dc_io::{
    export_dwg_via_bridge, export_dxf, export_pdf, export_svg, import_dwg_via_bridge, import_dxf,
    import_svg, load_dcore, probe_libredwg, save_dcore_atomic, DwgBridgeStatus, SecurityLimits,
};
use dc_kernel_ffi::{AnalyticalKernel, GeometryKernel, TessellationCache};
use dc_math::Point2;
use dc_render::{
    build_scene_mesh_packet, extract_scene, pick_scene_ray, PickHit, RenderScene,
    DEFAULT_CIRCLE_SEGMENTS,
};
use dc_solver::{Constraint2D, SketchSystem2D};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{DragDropEvent, Emitter, State, WindowEvent};

const DEFAULT_MESH_DEFLECTION_MM: f64 = 0.2;

pub struct CoreInner {
    pub bus: CommandBus,
    pub current_file_path: Option<PathBuf>,
    pub macro_recording: bool,
    pub startup_notice: Option<String>,
    pub kernel: AnalyticalKernel,
    pub tess_cache: TessellationCache,
}

pub struct CoreState {
    pub inner: Mutex<CoreInner>,
}

#[derive(Debug, Serialize)]
pub struct MeshCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub cached_entries: usize,
    pub kernel_backend: &'static str,
}

#[derive(Debug, Serialize)]
pub struct CommandLogItem {
    pub id: String,
    pub source: CommandSource,
    pub command: String,
    pub label: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TauriStateSnapshot {
    pub app_name: &'static str,
    pub document: Document,
    pub paper_dimensions_mm: (f64, f64),
    pub render_scene: RenderScene,
    pub undo_len: usize,
    pub redo_len: usize,
    pub preview_active: bool,
    pub entity_count: usize,
    pub layer_count: usize,
    pub recent_commands: Vec<CommandLogItem>,
    pub current_file_path: Option<String>,
    pub macro_recording: bool,
    pub mesh_cache_stats: MeshCacheStats,
}

#[derive(Debug, Serialize)]
pub struct ExecuteResponse {
    pub outcome: CommandOutcome,
    pub state: TauriStateSnapshot,
}

#[derive(Debug, Serialize)]
pub struct UndoResponse {
    pub undone: String,
    pub state: TauriStateSnapshot,
}

#[derive(Debug, Serialize)]
pub struct RedoResponse {
    pub redone: String,
    pub state: TauriStateSnapshot,
}

#[derive(Debug, Serialize)]
pub struct AcceptPreviewResponse {
    pub accepted: usize,
    pub state: TauriStateSnapshot,
}

#[derive(Debug, Serialize)]
pub struct SaveResponse {
    pub saved_path: String,
    pub state: TauriStateSnapshot,
}

#[derive(Debug, Serialize)]
pub struct LoadResponse {
    pub migrated_from_version: Option<u32>,
    pub read_only_newer_version: bool,
    pub state: TauriStateSnapshot,
}

#[derive(Debug, Serialize)]
pub struct SnapResponse {
    pub snap: Option<SnapCandidate>,
}

#[derive(Debug, Serialize)]
pub struct ExportResponse {
    pub format: String,
    pub exported_path: String,
    pub bytes_written: usize,
}

#[derive(Debug, Serialize)]
pub struct ImportResponse {
    pub format: String,
    pub state: TauriStateSnapshot,
}

fn build_snapshot(inner: &CoreInner) -> TauriStateSnapshot {
    let doc = inner.bus.visible_document().clone();
    let paper_dimensions_mm = doc
        .metadata
        .paper_size
        .oriented_mm(doc.metadata.paper_orientation);
    let render_scene = extract_scene(&doc, DEFAULT_CIRCLE_SEGMENTS);
    let (hits, misses, cached_entries) = inner.tess_cache.stats();
    let recent_commands = inner
        .bus
        .committed_log()
        .iter()
        .rev()
        .take(16)
        .map(|e| CommandLogItem {
            id: e.id.to_string(),
            source: e.source,
            command: e.payload.name().to_owned(),
            label: e.label.clone(),
        })
        .collect();

    TauriStateSnapshot {
        app_name: "Draften",
        entity_count: doc.entity_count(),
        layer_count: doc.layer_count(),
        paper_dimensions_mm,
        render_scene,
        document: doc,
        undo_len: inner.bus.undo_len(),
        redo_len: inner.bus.redo_len(),
        preview_active: inner.bus.is_preview_active(),
        recent_commands,
        current_file_path: inner
            .current_file_path
            .as_ref()
            .map(|p| p.display().to_string()),
        macro_recording: inner.macro_recording,
        mesh_cache_stats: MeshCacheStats {
            hits,
            misses,
            cached_entries,
            kernel_backend: inner.kernel.backend_name(),
        },
    }
}

#[tauri::command]
fn health_check() -> serde_json::Value {
    serde_json::json!({ "ok": true, "app": "Draften" })
}

#[tauri::command]
fn get_state(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn new_document(title: String, state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    guard.bus.replace_document(Document::new(title));
    guard.current_file_path = None;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn execute_command(
    envelope: CommandEnvelope,
    state: State<'_, CoreState>,
) -> Result<ExecuteResponse, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let outcome = guard.bus.execute(envelope).map_err(|e| e.to_string())?;
    Ok(ExecuteResponse {
        outcome,
        state: build_snapshot(&guard),
    })
}

#[tauri::command]
fn undo_command(state: State<'_, CoreState>) -> Result<UndoResponse, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let undone = guard.bus.undo().map_err(|e| e.to_string())?;
    Ok(UndoResponse {
        undone,
        state: build_snapshot(&guard),
    })
}

#[tauri::command]
fn redo_command(state: State<'_, CoreState>) -> Result<RedoResponse, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let redone = guard.bus.redo().map_err(|e| e.to_string())?;
    Ok(RedoResponse {
        redone,
        state: build_snapshot(&guard),
    })
}

#[tauri::command]
fn begin_preview(
    label: String,
    source: Option<CommandSource>,
    state: State<'_, CoreState>,
) -> Result<TauriStateSnapshot, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    guard
        .bus
        .begin_preview(source.unwrap_or(CommandSource::Ai), label)
        .map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn accept_preview(state: State<'_, CoreState>) -> Result<AcceptPreviewResponse, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let accepted = guard.bus.accept_preview().map_err(|e| e.to_string())?;
    Ok(AcceptPreviewResponse {
        accepted,
        state: build_snapshot(&guard),
    })
}

#[tauri::command]
fn cancel_preview(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    guard.bus.cancel_preview().map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn save_drf(path: String, state: State<'_, CoreState>) -> Result<SaveResponse, String> {
    let target = PathBuf::from(path.trim());
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let saved =
        save_dcore_atomic(guard.bus.committed_document(), &target).map_err(|e| e.to_string())?;
    guard.current_file_path = Some(saved.clone());
    Ok(SaveResponse {
        saved_path: saved.display().to_string(),
        state: build_snapshot(&guard),
    })
}

#[tauri::command]
fn load_drf(path: String, state: State<'_, CoreState>) -> Result<LoadResponse, String> {
    let target = PathBuf::from(path.trim());
    let loaded = load_dcore(&target, SecurityLimits::default()).map_err(|e| e.to_string())?;
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    guard.bus.replace_document(loaded.document);
    guard.current_file_path = Some(target);
    Ok(LoadResponse {
        migrated_from_version: loaded.migrated_from_version,
        read_only_newer_version: loaded.read_only_newer_version,
        state: build_snapshot(&guard),
    })
}

#[tauri::command]
fn snap_query(
    cursor: Point2,
    anchor: Option<Point2>,
    radius_mm: f64,
    config: Option<OsnapConfig>,
    state: State<'_, CoreState>,
) -> Result<SnapResponse, String> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let snap = find_osnap_with_anchor(
        guard.bus.visible_document(),
        cursor,
        anchor,
        radius_mm,
        config.unwrap_or_default(),
    );
    Ok(SnapResponse { snap })
}

#[tauri::command]
fn dwg_status() -> DwgBridgeStatus {
    probe_libredwg()
}

#[tauri::command]
fn export_file(
    format: String,
    path: String,
    state: State<'_, CoreState>,
) -> Result<ExportResponse, String> {
    let target = PathBuf::from(path.trim());
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let fmt = format.trim().to_ascii_lowercase();
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let doc = guard.bus.visible_document();

    match fmt.as_str() {
        "dxf" => {
            let data = export_dxf(doc);
            let bytes = data.as_bytes();
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
            Ok(ExportResponse {
                format: "dxf".to_owned(),
                exported_path: target.display().to_string(),
                bytes_written: bytes.len(),
            })
        }
        "svg" => {
            let data = export_svg(doc);
            let bytes = data.as_bytes();
            std::fs::write(&target, bytes).map_err(|e| e.to_string())?;
            Ok(ExportResponse {
                format: "svg".to_owned(),
                exported_path: target.display().to_string(),
                bytes_written: bytes.len(),
            })
        }
        "pdf" => {
            let bytes = export_pdf(doc).map_err(|e| e.to_string())?;
            std::fs::write(&target, &bytes).map_err(|e| e.to_string())?;
            Ok(ExportResponse {
                format: "pdf".to_owned(),
                exported_path: target.display().to_string(),
                bytes_written: bytes.len(),
            })
        }
        "dwg" => {
            let saved = export_dwg_via_bridge(doc, &target).map_err(|e| e.to_string())?;
            let size = std::fs::metadata(&saved)
                .map(|m| usize::try_from(m.len()).unwrap_or(usize::MAX))
                .unwrap_or(0);
            Ok(ExportResponse {
                format: "dwg".to_owned(),
                exported_path: saved.display().to_string(),
                bytes_written: size,
            })
        }
        _ => Err("unsupported export format (expected dxf|svg|pdf|dwg)".to_owned()),
    }
}

#[tauri::command]
fn import_file(path: String, state: State<'_, CoreState>) -> Result<ImportResponse, String> {
    let target = PathBuf::from(path.trim());
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let limits = SecurityLimits::default();
    let imported = match ext.as_str() {
        "dxf" => {
            let bytes = std::fs::read(&target).map_err(|e| e.to_string())?;
            import_dxf(&bytes, limits).map_err(|e| e.to_string())?
        }
        "svg" => {
            let bytes = std::fs::read(&target).map_err(|e| e.to_string())?;
            import_svg(&bytes, limits).map_err(|e| e.to_string())?
        }
        "dwg" => import_dwg_via_bridge(&target, limits).map_err(|e| e.to_string())?,
        _ => return Err("unsupported import extension (expected .dxf|.svg|.dwg)".to_owned()),
    };
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    guard.bus.replace_document(imported);
    guard.current_file_path = None;
    Ok(ImportResponse {
        format: ext,
        state: build_snapshot(&guard),
    })
}

fn is_supported_drop_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("drf" | "dxf" | "svg")
    )
}

fn load_initial_cli_arg(inner: &mut CoreInner) {
    let Some(arg) = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .find(|p| p.is_file() && is_supported_drop_ext(p))
    else {
        return;
    };

    let ext = arg
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let limits = SecurityLimits::default();

    let result = match ext.as_str() {
        "drf" => load_dcore(&arg, limits)
            .map(|loaded| {
                let msg = match loaded.migrated_from_version {
                    Some(v) => format!("Opened {} (migrated v{}→v1)", arg.display(), v),
                    None => format!("Opened {}", arg.display()),
                };
                (loaded.document, Some(arg.clone()), msg)
            })
            .map_err(|e| e.to_string()),
        "dxf" => std::fs::read(&arg)
            .map_err(|e| e.to_string())
            .and_then(|bytes| import_dxf(&bytes, limits).map_err(|e| e.to_string()))
            .map(|doc| (doc, None, format!("Imported DXF: {}", arg.display()))),
        "svg" => std::fs::read(&arg)
            .map_err(|e| e.to_string())
            .and_then(|bytes| import_svg(&bytes, limits).map_err(|e| e.to_string()))
            .map(|doc| (doc, None, format!("Imported SVG: {}", arg.display()))),
        _ => return,
    };

    match result {
        Ok((doc, saved_path, notice)) => {
            inner.bus.replace_document(doc);
            inner.current_file_path = saved_path;
            inner.startup_notice = Some(notice);
        }
        Err(err) => {
            inner.startup_notice = Some(format!("Failed to open {}: {}", arg.display(), err));
        }
    }
}

#[tauri::command]
fn take_startup_notice(state: State<'_, CoreState>) -> Result<Option<String>, String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    Ok(guard.startup_notice.take())
}

#[derive(Debug, Serialize)]
pub struct Pick3dResponse {
    pub hit: Option<PickHit>,
}

/// Zero-JSON raw binary IPC (`tauri::ipc::Response`) streaming `DRFM` mesh bytes
/// directly to the WebGL2 renderer without JSON or base64 serialization.
#[tauri::command]
fn get_scene_mesh_binary(state: State<'_, CoreState>) -> Result<tauri::ipc::Response, String> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let packet = build_scene_mesh_packet(
        guard.bus.visible_document(),
        &guard.kernel,
        &guard.tess_cache,
        DEFAULT_MESH_DEFLECTION_MM,
    )
    .map_err(|e| e.to_string())?;
    let bytes = packet.encode_binary().map_err(|e| e.to_string())?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[tauri::command]
fn pick_3d_ray(
    origin: [f64; 3],
    direction: [f64; 3],
    state: State<'_, CoreState>,
) -> Result<Pick3dResponse, String> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state lock poisoned".to_owned())?;
    let hit = pick_scene_ray(
        guard.bus.visible_document(),
        &guard.kernel,
        &guard.tess_cache,
        DEFAULT_MESH_DEFLECTION_MM,
        origin,
        direction,
    )
    .map_err(|e| e.to_string())?;
    Ok(Pick3dResponse { hit })
}

#[tauri::command]
fn solve_sketch_demo(mode: String) -> Result<serde_json::Value, String> {
    let mut sys = SketchSystem2D::new();
    match mode.trim().to_ascii_lowercase().as_str() {
        "under" => {
            sys.add_point(1, 0.0, 0.0, true)
                .map_err(|e| e.to_string())?;
            sys.add_point(2, 12.0, 5.0, false)
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 1,
                a: 1,
                b: 2,
                length_mm: 20.0,
            })
            .map_err(|e| e.to_string())?;
        }
        "fully" => {
            sys.add_point(1, 0.0, 0.0, true)
                .map_err(|e| e.to_string())?;
            sys.add_point(2, 82.0, 4.0, false)
                .map_err(|e| e.to_string())?;
            sys.add_point(3, 85.0, 45.0, false)
                .map_err(|e| e.to_string())?;
            sys.add_point(4, -3.0, 42.0, false)
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 2,
                a: 1,
                b: 2,
                length_mm: 100.0,
            })
            .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Vertical { id: 3, a: 2, b: 3 })
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 4,
                a: 2,
                b: 3,
                length_mm: 50.0,
            })
            .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Horizontal { id: 5, a: 4, b: 3 })
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Vertical { id: 6, a: 1, b: 4 })
                .map_err(|e| e.to_string())?;
        }
        "over" => {
            sys.add_point(1, 0.0, 0.0, true)
                .map_err(|e| e.to_string())?;
            sys.add_point(2, 9.0, 1.0, false)
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 2,
                a: 1,
                b: 2,
                length_mm: 10.0,
            })
            .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 3,
                a: 1,
                b: 2,
                length_mm: 10.0,
            })
            .map_err(|e| e.to_string())?;
        }
        "conflicting" => {
            sys.add_point(1, 0.0, 0.0, true)
                .map_err(|e| e.to_string())?;
            sys.add_point(2, 15.0, 0.0, false)
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Horizontal { id: 1, a: 1, b: 2 })
                .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 2,
                a: 1,
                b: 2,
                length_mm: 10.0,
            })
            .map_err(|e| e.to_string())?;
            sys.add_constraint(Constraint2D::Distance {
                id: 3,
                a: 1,
                b: 2,
                length_mm: 20.0,
            })
            .map_err(|e| e.to_string())?;
        }
        other => return Err(format!("unknown solver demo mode: {other}")),
    }
    let res = sys.solve().map_err(|e| e.to_string())?;
    Ok(serde_json::json!({
        "mode": mode,
        "result": res,
    }))
}

#[tauri::command]
fn solve_sketch_payload(
    mut sketch: dc_doc::SketchData,
) -> Result<dc_doc::SketchSolveReport, String> {
    sketch.solve_and_update().map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut inner = CoreInner {
        bus: CommandBus::new(Document::new("Tanpa Judul 1")),
        current_file_path: None,
        macro_recording: false,
        startup_notice: None,
        kernel: AnalyticalKernel::new(),
        tess_cache: TessellationCache::new(),
    };
    load_initial_cli_arg(&mut inner);
    let core_state = CoreState {
        inner: Mutex::new(inner),
    };

    if let Err(err) = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(core_state)
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                if let Some(target) = paths.iter().find(|p| is_supported_drop_ext(p)) {
                    let _ = window.emit("draften://file-dropped", target.display().to_string());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            health_check,
            get_state,
            new_document,
            execute_command,
            undo_command,
            redo_command,
            begin_preview,
            accept_preview,
            cancel_preview,
            save_drf,
            load_drf,
            snap_query,
            dwg_status,
            export_file,
            import_file,
            take_startup_notice,
            get_scene_mesh_binary,
            pick_3d_ray,
            solve_sketch_demo,
            solve_sketch_payload,
        ])
        .run(tauri::generate_context!())
    {
        eprintln!("Draften Tauri startup error: {err}");
    }
}
