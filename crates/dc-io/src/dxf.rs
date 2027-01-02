//! Clean-room safe ASCII DXF (R12/AC1009 subset) importer and exporter (`f64`, internal `mm`).
//!
//! No `unwrap()`/`panic!` on untrusted input (`AGENTS.md` §4.6).

use crate::limits::SecurityLimits;
use dc_doc::{ColorRgba, Document, EntityId, EntityKind, LayerId, LineType};
use dc_math::Point2;
use dc_render::{extract_scene, DEFAULT_CIRCLE_SEGMENTS};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::fmt::Write as _;
use thiserror::Error;

const MAX_DXF_ENTITIES: usize = 200_000;
const BINARY_DXF_SENTINEL: &[u8] = b"AutoCAD Binary DXF";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DxfError {
    #[error("DXF exceeds maximum allowed size ({actual} > {max} bytes)")]
    FileTooLarge { actual: usize, max: usize },
    #[error("DXF input is not valid UTF-8 text")]
    InvalidUtf8,
    #[error("binary DXF is not supported by the safe ASCII parser; use ASCII DXF or optional LibreDWG bridge")]
    BinaryDxfUnsupported,
    #[error("DXF exceeds maximum allowed entity count ({max})")]
    TooManyEntities { max: usize },
    #[error("DXF structure is malformed: {0}")]
    Malformed(String),
}

fn aci_from_rgb(c: ColorRgba) -> u8 {
    // Minimal clean-room mapping from layer RGB to standard DXF ACI index.
    let palette: [(u8, u8, u8, u8); 7] = [
        (1, 255, 0, 0),   // red
        (2, 255, 255, 0), // yellow
        (3, 0, 200, 0),   // green
        (4, 0, 220, 220), // cyan
        (5, 0, 80, 255),  // blue
        (6, 220, 0, 220), // magenta
        (7, 28, 28, 30),  // black/white ink
    ];
    let mut best = (7u8, u32::MAX);
    for (idx, r, g, b) in palette {
        let dr = i32::from(c.r) - i32::from(r);
        let dg = i32::from(c.g) - i32::from(g);
        let db = i32::from(c.b) - i32::from(b);
        let dist = (dr * dr + dg * dg + db * db) as u32;
        if dist < best.1 {
            best = (idx, dist);
        }
    }
    best.0
}

fn dxf_linetype_name(lt: LineType) -> &'static str {
    match lt {
        LineType::Continuous => "CONTINUOUS",
        LineType::Dashed => "DASHED",
        LineType::DashDot => "DASHDOT",
        LineType::Dotted => "DOT",
        LineType::Center => "CENTER",
        LineType::Hidden => "HIDDEN",
    }
}

fn sanitize_dxf_text(s: &str) -> String {
    s.chars()
        .filter(|ch| *ch != '\r' && *ch != '\n')
        .take(512)
        .collect()
}

/// Export a Draften `Document` to clean ASCII DXF (units: millimeters `mm`).
pub fn export_dxf(doc: &Document) -> String {
    let mut out = String::with_capacity(4096);
    let _ = writeln!(
        out,
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC"
    );

    // TABLES -> LAYER
    let _ = writeln!(
        out,
        "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n70\n{}",
        doc.layers.len()
    );
    for layer in doc.layers.values() {
        let flags = if layer.locked { 4 } else { 0 };
        let color_num = i16::from(aci_from_rgb(layer.color)) * if layer.visible { 1 } else { -1 };
        let _ = writeln!(
            out,
            "0\nLAYER\n2\n{}\n70\n{flags}\n62\n{color_num}\n6\n{}",
            sanitize_dxf_text(&layer.name),
            dxf_linetype_name(layer.linetype),
        );
    }
    let _ = writeln!(out, "0\nENDTAB\n0\nENDSEC");

    // ENTITIES
    let _ = writeln!(out, "0\nSECTION\n2\nENTITIES");
    for entity in doc.entities.values() {
        let layer_name = doc
            .layers
            .get(&entity.layer_id)
            .map(|l| sanitize_dxf_text(&l.name))
            .unwrap_or_else(|| "0".to_owned());

        match &entity.kind {
            EntityKind::Line2D { start, end } => {
                let _ = writeln!(
                    out,
                    "0\nLINE\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0\n11\n{:.6}\n21\n{:.6}\n31\n0.0",
                    start.x, start.y, end.x, end.y
                );
            }
            EntityKind::Circle2D { center, radius_mm } => {
                let _ = writeln!(
                    out,
                    "0\nCIRCLE\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0\n40\n{:.6}",
                    center.x, center.y, radius_mm
                );
            }
            EntityKind::Arc2D {
                center,
                radius_mm,
                start_angle_rad,
                end_angle_rad,
            } => {
                let _ = writeln!(
                    out,
                    "0\nARC\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0\n40\n{:.6}\n50\n{:.6}\n51\n{:.6}",
                    center.x,
                    center.y,
                    radius_mm,
                    start_angle_rad.to_degrees(),
                    end_angle_rad.to_degrees()
                );
            }
            EntityKind::Polyline2D { points, closed } => {
                let flag = if *closed { 1 } else { 0 };
                let _ = writeln!(out, "0\nPOLYLINE\n8\n{layer_name}\n66\n1\n70\n{flag}");
                for p in points {
                    let _ = writeln!(
                        out,
                        "0\nVERTEX\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0",
                        p.x, p.y
                    );
                }
                let _ = writeln!(out, "0\nSEQEND");
            }
            EntityKind::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => {
                let verts =
                    dc_math::regular_polygon_vertices(*center, *radius_mm, *sides, *rotation_rad);
                let _ = writeln!(out, "0\nPOLYLINE\n8\n{layer_name}\n66\n1\n70\n1");
                for p in verts {
                    let _ = writeln!(
                        out,
                        "0\nVERTEX\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0",
                        p.x, p.y
                    );
                }
                let _ = writeln!(out, "0\nSEQEND");
            }
            EntityKind::Spline2D {
                control_points,
                closed,
            } => {
                let pts = dc_math::sample_catmull_rom_spline(control_points, *closed, 12);
                let flag = if *closed { 1 } else { 0 };
                let _ = writeln!(out, "0\nPOLYLINE\n8\n{layer_name}\n66\n1\n70\n{flag}");
                for p in pts {
                    let _ = writeln!(
                        out,
                        "0\nVERTEX\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0",
                        p.x, p.y
                    );
                }
                let _ = writeln!(out, "0\nSEQEND");
            }
            EntityKind::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => {
                let (sr, cr) = rotation_rad.sin_cos();
                let _ = writeln!(out, "0\nPOLYLINE\n8\n{layer_name}\n66\n1\n70\n1");
                let segs = 48usize;
                for i in 0..segs {
                    let a = (i as f64) * TAU / (segs as f64);
                    let lx = rx_mm * a.cos();
                    let ly = ry_mm * a.sin();
                    let wx = center.x + lx * cr - ly * sr;
                    let wy = center.y + lx * sr + ly * cr;
                    let _ = writeln!(
                        out,
                        "0\nVERTEX\n8\n{layer_name}\n10\n{wx:.6}\n20\n{wy:.6}\n30\n0.0"
                    );
                }
                let _ = writeln!(out, "0\nSEQEND");
            }
            EntityKind::Text2D {
                position,
                text,
                height_mm,
                rotation_rad,
            } => {
                let _ = writeln!(
                    out,
                    "0\nTEXT\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0\n40\n{:.6}\n50\n{:.6}\n1\n{}",
                    position.x,
                    position.y,
                    height_mm,
                    rotation_rad.to_degrees(),
                    sanitize_dxf_text(text)
                );
            }
            EntityKind::Xline2D { .. } | EntityKind::Ray2D { .. } => {
                // Non-printing infinite construction guides are intentionally omitted from plotted R12 output.
            }
            EntityKind::DimensionLinear { .. }
            | EntityKind::DimensionRadius { .. }
            | EntityKind::DimensionAngular { .. }
            | EntityKind::Leader2D { .. }
            | EntityKind::Hatch2D { .. }
            | EntityKind::BlockRef { .. } => {
                // Emit exact world-space rendered geometry from dc-render for maximum viewer fidelity.
                let mut temp_doc = Document::new("tmp");
                temp_doc.layers = doc.layers.clone();
                temp_doc.blocks = doc.blocks.clone();
                temp_doc.entities.insert(entity.id, entity.clone());
                let scene = extract_scene(&temp_doc, DEFAULT_CIRCLE_SEGMENTS);
                for seg in scene.segments {
                    let _ = writeln!(
                        out,
                        "0\nLINE\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0\n11\n{:.6}\n21\n{:.6}\n31\n0.0",
                        f64::from(seg.start_gpu[0]) + doc.origin.offset_mm.x,
                        f64::from(seg.start_gpu[1]) + doc.origin.offset_mm.y,
                        f64::from(seg.end_gpu[0]) + doc.origin.offset_mm.x,
                        f64::from(seg.end_gpu[1]) + doc.origin.offset_mm.y
                    );
                }
                for txt in scene.texts {
                    let _ = writeln!(
                        out,
                        "0\nTEXT\n8\n{layer_name}\n10\n{:.6}\n20\n{:.6}\n30\n0.0\n40\n{:.6}\n50\n{:.6}\n1\n{}",
                        f64::from(txt.position_gpu[0]) + doc.origin.offset_mm.x,
                        f64::from(txt.position_gpu[1]) + doc.origin.offset_mm.y,
                        txt.height_mm,
                        f64::from(txt.rotation_rad).to_degrees(),
                        sanitize_dxf_text(&txt.text)
                    );
                }
            }
        }
    }
    let _ = writeln!(out, "0\nENDSEC\n0\nEOF");
    out
}

fn ensure_layer(doc: &mut Document, name: &str, cache: &mut BTreeMap<String, LayerId>) -> LayerId {
    let key = name.trim();
    if key.is_empty() || key == "0" {
        return doc.active_layer_id;
    }
    if let Some(id) = cache.get(key) {
        return *id;
    }
    if let Some((id, _)) = doc.layers.iter().find(|(_, l)| l.name == key) {
        cache.insert(key.to_owned(), *id);
        return *id;
    }
    let new_id = LayerId::new();
    let _ = doc.create_layer_raw(
        new_id,
        key.to_owned(),
        ColorRgba::DARK_INK,
        0.25,
        LineType::Continuous,
    );
    cache.insert(key.to_owned(), new_id);
    new_id
}

fn parse_finite(s: &str) -> Option<f64> {
    let v = s.trim().parse::<f64>().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

/// Safely import an ASCII DXF byte slice into a Draften `Document`.
pub fn import_dxf(bytes: &[u8], limits: SecurityLimits) -> Result<Document, DxfError> {
    let max_bytes = limits.max_entry_uncompressed_bytes as usize;
    if bytes.len() > max_bytes {
        return Err(DxfError::FileTooLarge {
            actual: bytes.len(),
            max: max_bytes,
        });
    }
    if bytes.starts_with(BINARY_DXF_SENTINEL) {
        return Err(DxfError::BinaryDxfUnsupported);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| DxfError::InvalidUtf8)?;
    let max_entities = limits.max_entities.min(MAX_DXF_ENTITIES);

    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 2 {
        return Err(DxfError::Malformed("file is too short".to_owned()));
    }

    let mut pairs: Vec<(i32, &str)> = Vec::with_capacity(lines.len() / 2);
    let mut i = 0;
    while i + 1 < lines.len() {
        let code_str = lines[i].trim();
        let val_str = lines[i + 1].trim();
        let code = code_str
            .parse::<i32>()
            .map_err(|_| DxfError::Malformed(format!("invalid group code '{code_str}'")))?;
        pairs.push((code, val_str));
        i += 2;
    }

    let mut doc = Document::new("DXF Import");
    let mut layer_cache = BTreeMap::new();
    let mut in_entities = false;
    let mut idx = 0;
    let mut parsed_count = 0usize;

    while idx < pairs.len() {
        let (code, val) = pairs[idx];
        if code == 0
            && val.eq_ignore_ascii_case("SECTION")
            && idx + 1 < pairs.len()
            && pairs[idx + 1].0 == 2
        {
            in_entities = pairs[idx + 1].1.eq_ignore_ascii_case("ENTITIES");
            idx += 2;
            continue;
        }
        if code == 0 && val.eq_ignore_ascii_case("ENDSEC") {
            in_entities = false;
            idx += 1;
            continue;
        }
        if code == 0 && val.eq_ignore_ascii_case("EOF") {
            break;
        }
        if !in_entities || code != 0 {
            idx += 1;
            continue;
        }

        let entity_type = val.to_ascii_uppercase();
        idx += 1;
        let start_idx = idx;
        while idx < pairs.len() && pairs[idx].0 != 0 {
            idx += 1;
        }
        let body = &pairs[start_idx..idx];

        let mut layer_name = "0";
        let mut x1 = 0.0;
        let mut y1 = 0.0;
        let mut x2 = 0.0;
        let mut y2 = 0.0;
        let mut radius = 0.0;
        let mut start_deg = 0.0;
        let mut end_deg = 360.0;
        let mut flags = 0i32;
        let mut text_val = String::new();
        let mut lw_pts: Vec<Point2> = Vec::new();
        let mut cur_lx: Option<f64> = None;

        for (gc, gv) in body {
            match *gc {
                8 => layer_name = gv,
                1 => text_val = (*gv).to_owned(),
                10 => {
                    if let Some(v) = parse_finite(gv) {
                        x1 = v;
                        cur_lx = Some(v);
                    }
                }
                20 => {
                    if let Some(v) = parse_finite(gv) {
                        y1 = v;
                        if let Some(px) = cur_lx.take() {
                            if lw_pts.len() < 10_000 {
                                lw_pts.push(Point2 { x: px, y: v });
                            }
                        }
                    }
                }
                11 => {
                    if let Some(v) = parse_finite(gv) {
                        x2 = v;
                    }
                }
                21 => {
                    if let Some(v) = parse_finite(gv) {
                        y2 = v;
                    }
                }
                40 => {
                    if let Some(v) = parse_finite(gv) {
                        radius = v;
                    }
                }
                50 => {
                    if let Some(v) = parse_finite(gv) {
                        start_deg = v;
                    }
                }
                51 => {
                    if let Some(v) = parse_finite(gv) {
                        end_deg = v;
                    }
                }
                70 => {
                    if let Ok(f) = gv.parse::<i32>() {
                        flags = f;
                    }
                }
                _ => {}
            }
        }

        let layer_id = ensure_layer(&mut doc, layer_name, &mut layer_cache);
        let maybe_kind: Option<EntityKind> = match entity_type.as_str() {
            "LINE" => Some(EntityKind::Line2D {
                start: Point2 { x: x1, y: y1 },
                end: Point2 { x: x2, y: y2 },
            }),
            "CIRCLE" => Some(EntityKind::Circle2D {
                center: Point2 { x: x1, y: y1 },
                radius_mm: radius,
            }),
            "ARC" => Some(EntityKind::Arc2D {
                center: Point2 { x: x1, y: y1 },
                radius_mm: radius,
                start_angle_rad: start_deg.to_radians(),
                end_angle_rad: end_deg.to_radians(),
            }),
            "LWPOLYLINE" => {
                if lw_pts.len() >= 2 {
                    Some(EntityKind::Polyline2D {
                        points: lw_pts,
                        closed: (flags & 1) != 0,
                    })
                } else {
                    None
                }
            }
            "POLYLINE" => {
                let mut poly_pts: Vec<Point2> = Vec::new();
                while idx < pairs.len() {
                    if pairs[idx].0 == 0 && pairs[idx].1.eq_ignore_ascii_case("SEQEND") {
                        idx += 1;
                        while idx < pairs.len() && pairs[idx].0 != 0 {
                            idx += 1;
                        }
                        break;
                    }
                    if pairs[idx].0 == 0 && pairs[idx].1.eq_ignore_ascii_case("VERTEX") {
                        idx += 1;
                        let mut vx = 0.0;
                        let mut vy = 0.0;
                        while idx < pairs.len() && pairs[idx].0 != 0 {
                            match pairs[idx].0 {
                                10 => {
                                    if let Some(v) = parse_finite(pairs[idx].1) {
                                        vx = v;
                                    }
                                }
                                20 => {
                                    if let Some(v) = parse_finite(pairs[idx].1) {
                                        vy = v;
                                    }
                                }
                                _ => {}
                            }
                            idx += 1;
                        }
                        if poly_pts.len() < 10_000 {
                            poly_pts.push(Point2 { x: vx, y: vy });
                        }
                    } else {
                        break;
                    }
                }
                if poly_pts.len() >= 2 {
                    Some(EntityKind::Polyline2D {
                        points: poly_pts,
                        closed: (flags & 1) != 0,
                    })
                } else {
                    None
                }
            }
            "TEXT" | "MTEXT" => {
                let cleaned = text_val.trim();
                if !cleaned.is_empty() && radius > 0.0 {
                    Some(EntityKind::Text2D {
                        position: Point2 { x: x1, y: y1 },
                        text: cleaned.to_owned(),
                        height_mm: radius,
                        rotation_rad: start_deg.to_radians(),
                    })
                } else {
                    None
                }
            }
            _ => None,
        };

        if let Some(kind) = maybe_kind {
            if parsed_count >= max_entities {
                return Err(DxfError::TooManyEntities { max: max_entities });
            }
            if doc
                .insert_entity_raw(EntityId::new(), layer_id, kind, None)
                .is_ok()
            {
                parsed_count += 1;
            }
        }
    }

    Ok(doc)
}
