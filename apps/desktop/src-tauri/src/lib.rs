//! Tauri v2 IPC commands wrapping Draften's real Rust `CommandBus`, `dc-io`, and `dc-render`.

use dc_cmd::{CommandBus, CommandEnvelope, CommandSource};
use dc_doc::Document;
use dc_io::{load_dcore, save_dcore_atomic, SecurityLimits};
use dc_render::{extract_scene, RenderScene, DEFAULT_CIRCLE_SEGMENTS};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

pub struct CoreState {
    pub bus: Mutex<CommandBus>,
    pub current_file_path: Mutex<Option<PathBuf>>,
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
}

fn build_snapshot(bus: &CommandBus) -> TauriStateSnapshot {
    let doc = bus.visible_document().clone();
    let paper_dimensions_mm = doc
        .metadata
        .paper_size
        .oriented_mm(doc.metadata.paper_orientation);
    let render_scene = extract_scene(&doc, DEFAULT_CIRCLE_SEGMENTS);
    TauriStateSnapshot {
        app_name: "Draften",
        entity_count: doc.entity_count(),
        layer_count: doc.layer_count(),
        paper_dimensions_mm,
        render_scene,
        document: doc,
        undo_len: bus.undo_len(),
        redo_len: bus.redo_len(),
        preview_active: bus.is_preview_active(),
    }
}

#[tauri::command]
fn get_state(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn execute_command(
    envelope: CommandEnvelope,
    state: State<'_, CoreState>,
) -> Result<TauriStateSnapshot, String> {
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard.execute(envelope).map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn undo_command(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard.undo().map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn redo_command(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard.redo().map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn begin_preview(
    label: String,
    source: Option<CommandSource>,
    state: State<'_, CoreState>,
) -> Result<TauriStateSnapshot, String> {
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard
        .begin_preview(source.unwrap_or(CommandSource::Ai), label)
        .map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn accept_preview(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard.accept_preview().map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn cancel_preview(state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard.cancel_preview().map_err(|e| e.to_string())?;
    Ok(build_snapshot(&guard))
}

#[tauri::command]
fn save_drf(path: String, state: State<'_, CoreState>) -> Result<String, String> {
    let guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    let target = PathBuf::from(path);
    let saved = save_dcore_atomic(guard.committed_document(), &target).map_err(|e| e.to_string())?;
    if let Ok(mut fp) = state.current_file_path.lock() {
        *fp = Some(saved.clone());
    }
    Ok(saved.display().to_string())
}

#[tauri::command]
fn load_drf(path: String, state: State<'_, CoreState>) -> Result<TauriStateSnapshot, String> {
    let target = PathBuf::from(path);
    let loaded = load_dcore(&target, SecurityLimits::default()).map_err(|e| e.to_string())?;
    let mut guard = state.bus.lock().map_err(|_| "state lock poisoned".to_owned())?;
    guard.replace_document(loaded.document);
    if let Ok(mut fp) = state.current_file_path.lock() {
        *fp = Some(target);
    }
    Ok(build_snapshot(&guard))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let core_state = CoreState {
        bus: Mutex::new(CommandBus::new(Document::new("Tanpa Judul 1"))),
        current_file_path: Mutex::new(None),
    };

    if let Err(err) = tauri::Builder::default()
        .manage(core_state)
        .invoke_handler(tauri::generate_handler![
            get_state,
            execute_command,
            undo_command,
            redo_command,
            begin_preview,
            accept_preview,
            cancel_preview,
            save_drf,
            load_drf,
        ])
        .run(tauri::generate_context!())
    {
        eprintln!("Draften Tauri startup error: {err}");
    }
}
