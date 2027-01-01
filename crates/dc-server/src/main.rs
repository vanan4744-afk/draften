//! Zero-extra-dependency HTTP/JSON bridge wrapping Draften's real `CommandBus`,
//! `dc-io` atomic `.drf` storage, and `dc-render` RTE `f32` vertex extractor.

use dc_cmd::{find_osnap, CommandBus, CommandEnvelope, CommandSource, OsnapConfig};
use dc_doc::Document;
use dc_io::{
    export_dwg_via_bridge, export_dxf, export_pdf, export_svg, import_dwg_via_bridge, import_dxf,
    import_svg, load_dcore, probe_libredwg, save_dcore_atomic, SecurityLimits,
};
use dc_math::Point2;
use dc_render::{extract_scene, RenderScene, DEFAULT_CIRCLE_SEGMENTS};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const MAX_REQUEST_BYTES: usize = 2 * 1024 * 1024; // 2 MiB local API bound

#[derive(Debug, Deserialize)]
struct ExportReq {
    format: String,
    path: String,
}

#[derive(Debug, Deserialize)]
struct SnapReq {
    cursor: Point2,
    radius_mm: f64,
    #[serde(default)]
    config: Option<OsnapConfig>,
}

#[derive(Debug, Serialize)]
pub struct CommandLogItem {
    pub id: String,
    pub source: CommandSource,
    pub command: String,
    pub label: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StateResponse {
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
}

#[derive(Debug, Deserialize)]
struct PreviewBeginReq {
    #[serde(default = "default_ai_source")]
    source: CommandSource,
    label: String,
}

fn default_ai_source() -> CommandSource {
    CommandSource::Ai
}

#[derive(Debug, Deserialize)]
struct PathReq {
    path: String,
}

#[derive(Debug, Deserialize)]
struct NewDocReq {
    title: String,
}

pub struct AppState {
    pub bus: CommandBus,
    pub current_file_path: Option<PathBuf>,
    pub macro_recording: bool,
}

impl AppState {
    pub fn new(doc: Document) -> Self {
        Self {
            bus: CommandBus::new(doc),
            current_file_path: None,
            macro_recording: false,
        }
    }

    pub fn snapshot(&self) -> StateResponse {
        let doc = self.bus.visible_document().clone();
        let paper_dimensions_mm = doc
            .metadata
            .paper_size
            .oriented_mm(doc.metadata.paper_orientation);
        let render_scene = extract_scene(&doc, DEFAULT_CIRCLE_SEGMENTS);
        let recent_commands = self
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

        StateResponse {
            app_name: "Draften",
            entity_count: doc.entity_count(),
            layer_count: doc.layer_count(),
            paper_dimensions_mm,
            render_scene,
            document: doc,
            undo_len: self.bus.undo_len(),
            redo_len: self.bus.redo_len(),
            preview_active: self.bus.is_preview_active(),
            recent_commands,
            current_file_path: self
                .current_file_path
                .as_ref()
                .map(|p| p.display().to_string()),
            macro_recording: self.macro_recording,
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = std::env::var("DRAFTEN_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(17845);
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr)?;
    let state = Arc::new(Mutex::new(AppState::new(Document::new("Tanpa Judul 1"))));

    eprintln!("Draften CommandBus server listening on http://{addr}");
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let st = Arc::clone(&state);
        std::thread::spawn(move || {
            let _ = handle_connection(stream, &st);
        });
    }
    Ok(())
}

fn handle_connection(
    mut stream: TcpStream,
    state: &Arc<Mutex<AppState>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some((method, path, body)) = read_http_request(&mut stream)? else {
        return Ok(());
    };

    if method == "OPTIONS" {
        write_response(&mut stream, "204 No Content", "text/plain", b"")?;
        return Ok(());
    }

    let (status, json_body) = route_request(&method, &path, &body, state);
    write_response(
        &mut stream,
        status,
        "application/json",
        json_body.as_bytes(),
    )?;
    Ok(())
}

fn route_request(
    method: &str,
    path: &str,
    body: &[u8],
    state: &Arc<Mutex<AppState>>,
) -> (&'static str, String) {
    let path_only = path.split('?').next().unwrap_or(path);
    match (method, path_only) {
        ("GET", "/api/health") => (
            "200 OK",
            serde_json::json!({ "ok": true, "app": "Draften" }).to_string(),
        ),
        ("GET", "/api/state") => {
            let Ok(guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            serialize_ok(&guard.snapshot())
        }
        ("POST", "/api/new") => {
            let req: NewDocReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            guard.bus.replace_document(Document::new(req.title));
            guard.current_file_path = None;
            serialize_ok(&guard.snapshot())
        }
        ("POST", "/api/execute") => {
            let env: CommandEnvelope = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match guard.bus.execute(env) {
                Ok(outcome) => serialize_ok(&serde_json::json!({
                    "outcome": outcome,
                    "state": guard.snapshot(),
                })),
                Err(e) => ("422 Unprocessable Entity", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/undo") => {
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match guard.bus.undo() {
                Ok(label) => serialize_ok(&serde_json::json!({
                    "undone": label,
                    "state": guard.snapshot(),
                })),
                Err(e) => ("409 Conflict", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/redo") => {
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match guard.bus.redo() {
                Ok(label) => serialize_ok(&serde_json::json!({
                    "redone": label,
                    "state": guard.snapshot(),
                })),
                Err(e) => ("409 Conflict", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/preview/begin") => {
            let req: PreviewBeginReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match guard.bus.begin_preview(req.source, req.label) {
                Ok(()) => serialize_ok(&guard.snapshot()),
                Err(e) => ("409 Conflict", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/preview/accept") => {
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match guard.bus.accept_preview() {
                Ok(count) => serialize_ok(&serde_json::json!({
                    "accepted": count,
                    "state": guard.snapshot(),
                })),
                Err(e) => ("409 Conflict", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/preview/cancel") => {
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match guard.bus.cancel_preview() {
                Ok(()) => serialize_ok(&guard.snapshot()),
                Err(e) => ("409 Conflict", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/save") => {
            let req: PathReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let target = PathBuf::from(req.path.trim());
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            match save_dcore_atomic(guard.bus.committed_document(), &target) {
                Ok(saved) => {
                    guard.current_file_path = Some(saved.clone());
                    serialize_ok(&serde_json::json!({
                        "saved_path": saved.display().to_string(),
                        "state": guard.snapshot(),
                    }))
                }
                Err(e) => ("422 Unprocessable Entity", err_json(&e.to_string())),
            }
        }
        ("POST", "/api/load") => {
            let req: PathReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let target = PathBuf::from(req.path.trim());
            let loaded = match load_dcore(&target, SecurityLimits::default()) {
                Ok(v) => v,
                Err(e) => return ("422 Unprocessable Entity", err_json(&e.to_string())),
            };
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            guard.bus.replace_document(loaded.document);
            guard.current_file_path = Some(target);
            serialize_ok(&serde_json::json!({
                "migrated_from_version": loaded.migrated_from_version,
                "read_only_newer_version": loaded.read_only_newer_version,
                "state": guard.snapshot(),
            }))
        }
        ("POST", "/api/snap") => {
            let req: SnapReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let Ok(guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            let hit = find_osnap(
                guard.bus.visible_document(),
                req.cursor,
                req.radius_mm,
                req.config.unwrap_or_default(),
            );
            serialize_ok(&serde_json::json!({ "snap": hit }))
        }
        ("GET", "/api/dwg/status") => serialize_ok(&probe_libredwg()),
        ("POST", "/api/export") => {
            let req: ExportReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let target = PathBuf::from(req.path.trim());
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let fmt = req.format.trim().to_ascii_lowercase();
            let Ok(guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            let doc = guard.bus.visible_document();
            match fmt.as_str() {
                "dxf" => {
                    let data = export_dxf(doc);
                    let bytes = data.as_bytes();
                    match std::fs::write(&target, bytes) {
                        Ok(()) => serialize_ok(&serde_json::json!({
                            "format": "dxf",
                            "exported_path": target.display().to_string(),
                            "bytes_written": bytes.len(),
                        })),
                        Err(e) => ("422 Unprocessable Entity", err_json(&e.to_string())),
                    }
                }
                "svg" => {
                    let data = export_svg(doc);
                    let bytes = data.as_bytes();
                    match std::fs::write(&target, bytes) {
                        Ok(()) => serialize_ok(&serde_json::json!({
                            "format": "svg",
                            "exported_path": target.display().to_string(),
                            "bytes_written": bytes.len(),
                        })),
                        Err(e) => ("422 Unprocessable Entity", err_json(&e.to_string())),
                    }
                }
                "pdf" => match export_pdf(doc) {
                    Ok(bytes) => match std::fs::write(&target, &bytes) {
                        Ok(()) => serialize_ok(&serde_json::json!({
                            "format": "pdf",
                            "exported_path": target.display().to_string(),
                            "bytes_written": bytes.len(),
                        })),
                        Err(e) => ("422 Unprocessable Entity", err_json(&e.to_string())),
                    },
                    Err(e) => ("422 Unprocessable Entity", err_json(&e.to_string())),
                },
                "dwg" => match export_dwg_via_bridge(doc, &target) {
                    Ok(saved) => {
                        let size = std::fs::metadata(&saved).map(|m| m.len()).unwrap_or(0);
                        serialize_ok(&serde_json::json!({
                            "format": "dwg",
                            "exported_path": saved.display().to_string(),
                            "bytes_written": size,
                        }))
                    }
                    Err(e) => ("501 Not Implemented", err_json(&e.to_string())),
                },
                _ => (
                    "400 Bad Request",
                    err_json("unsupported export format (expected dxf|svg|pdf|dwg)"),
                ),
            }
        }
        ("POST", "/api/import") => {
            let req: PathReq = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(e) => return ("400 Bad Request", err_json(&e.to_string())),
            };
            let target = PathBuf::from(req.path.trim());
            let ext = target
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let limits = SecurityLimits::default();
            let imported = match ext.as_str() {
                "dxf" => match std::fs::read(&target) {
                    Ok(bytes) => match import_dxf(&bytes, limits) {
                        Ok(d) => d,
                        Err(e) => return ("422 Unprocessable Entity", err_json(&e.to_string())),
                    },
                    Err(e) => return ("422 Unprocessable Entity", err_json(&e.to_string())),
                },
                "svg" => match std::fs::read(&target) {
                    Ok(bytes) => match import_svg(&bytes, limits) {
                        Ok(d) => d,
                        Err(e) => return ("422 Unprocessable Entity", err_json(&e.to_string())),
                    },
                    Err(e) => return ("422 Unprocessable Entity", err_json(&e.to_string())),
                },
                "dwg" => match import_dwg_via_bridge(&target, limits) {
                    Ok(d) => d,
                    Err(e) => return ("501 Not Implemented", err_json(&e.to_string())),
                },
                _ => {
                    return (
                        "400 Bad Request",
                        err_json("unsupported import extension (expected .dxf|.svg|.dwg)"),
                    )
                }
            };
            let Ok(mut guard) = state.lock() else {
                return ("500 Internal Server Error", err_json("state lock poisoned"));
            };
            guard.bus.replace_document(imported);
            guard.current_file_path = None;
            serialize_ok(&serde_json::json!({
                "format": ext,
                "state": guard.snapshot(),
            }))
        }
        _ => ("404 Not Found", err_json("endpoint not found")),
    }
}

fn serialize_ok<T: Serialize>(value: &T) -> (&'static str, String) {
    match serde_json::to_string(value) {
        Ok(s) => ("200 OK", s),
        Err(e) => ("500 Internal Server Error", err_json(&e.to_string())),
    }
}

fn err_json(msg: &str) -> String {
    serde_json::json!({ "error": msg }).to_string()
}

type HttpRequest = (String, String, Vec<u8>);

fn read_http_request(
    stream: &mut TcpStream,
) -> Result<Option<HttpRequest>, Box<dyn std::error::Error>> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_header_end(&buf) {
            header_end = pos;
            break;
        }
        if buf.len() > MAX_REQUEST_BYTES {
            return Ok(None);
        }
    }

    let header_str = std::str::from_utf8(&buf[..header_end])?;
    let mut lines = header_str.split("\r\n");
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_owned();
    let path = parts.next().unwrap_or("/").to_owned();

    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_REQUEST_BYTES {
        return Ok(None);
    }

    let body_start = header_end + 4;
    let mut body = buf[body_start..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
        if body.len() > MAX_REQUEST_BYTES {
            return Ok(None);
        }
    }
    body.truncate(content_length);
    Ok(Some((method, path, body)))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_cmd::{CommandPayload, CommandSource};
    use dc_doc::EntityId;
    use dc_math::Point2;

    #[test]
    fn api_routes_execute_undo_redo_via_command_bus() -> Result<(), Box<dyn std::error::Error>> {
        let state = Arc::new(Mutex::new(AppState::new(Document::new("API Test"))));
        let (st, _) = route_request("GET", "/api/health", b"", &state);
        assert_eq!(st, "200 OK");

        let env = CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: EntityId::new(),
                layer_id: None,
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(80.0, 40.0)?,
                rationale: None,
            },
        );
        let body = serde_json::to_vec(&env)?;
        let (st, resp) = route_request("POST", "/api/execute", &body, &state);
        assert_eq!(st, "200 OK");
        assert!(resp.contains("\"entity_count\":1"));

        let (st, resp) = route_request("POST", "/api/undo", b"", &state);
        assert_eq!(st, "200 OK");
        assert!(resp.contains("\"entity_count\":0"));

        let (st, resp) = route_request("POST", "/api/redo", b"", &state);
        assert_eq!(st, "200 OK");
        assert!(resp.contains("\"entity_count\":1"));

        let snap_req = serde_json::json!({
            "cursor": { "x": 81.5, "y": 39.0 },
            "radius_mm": 5.0
        });
        let (st, resp) =
            route_request("POST", "/api/snap", snap_req.to_string().as_bytes(), &state);
        assert_eq!(st, "200 OK");
        assert!(
            resp.contains("\"kind\":\"endpoint\""),
            "unexpected snap resp: {resp}"
        );
        Ok(())
    }
}
