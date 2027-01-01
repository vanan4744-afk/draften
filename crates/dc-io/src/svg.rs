//! Clean-room safe SVG importer and exporter with strict XSS/SSRF/XXE sanitization (`AGENTS.md` §4.6).
//!
//! Blocks `<script>`, `on*` event handlers, `<foreignObject>`, `<iframe>`, `<!DOCTYPE`/`<!ENTITY`,
//! and all external/unsafe URI schemes (`http://`, `https://`, `file://`, `javascript:`, `data:`).

use crate::limits::SecurityLimits;
use dc_doc::{Document, EntityId, EntityKind, LineType, ProjectionAngle};
use dc_math::Point2;
use dc_render::{extract_scene, DEFAULT_CIRCLE_SEGMENTS};
use std::fmt::Write as _;
use thiserror::Error;

const MAX_SVG_ENTITIES: usize = 100_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SvgError {
    #[error("SVG exceeds maximum allowed size ({actual} > {max} bytes)")]
    FileTooLarge { actual: usize, max: usize },
    #[error("SVG input is not valid UTF-8 text")]
    InvalidUtf8,
    #[error("SVG nesting depth exceeds maximum allowed ({max})")]
    NestingTooDeep { max: usize },
    #[error("SVG rejected for security reason: {0}")]
    SecurityViolation(String),
    #[error("SVG exceeds maximum allowed entity count ({max})")]
    TooManyEntities { max: usize },
    #[error("SVG structure is malformed: {0}")]
    Malformed(String),
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn dash_attr(lt: LineType) -> &'static str {
    match lt {
        LineType::Dashed | LineType::Hidden => " stroke-dasharray=\"6 3\"",
        LineType::DashDot => " stroke-dasharray=\"8 2.5 1.5 2.5\"",
        LineType::Center => " stroke-dasharray=\"11 2.5 2 2.5\"",
        LineType::Dotted => " stroke-dasharray=\"1.2 2.5\"",
        LineType::Continuous => "",
    }
}

/// Export a Draften `Document` to clean, self-contained, script-free SVG (`mm` units)
/// matching the active ISO 216 `PaperSize` (A4–A0) and ISO/SNI title block.
pub fn export_svg(doc: &Document) -> String {
    let (sheet_w, sheet_h) = doc
        .metadata
        .paper_size
        .oriented_mm(doc.metadata.paper_orientation);
    let m_left = 20.0_f64;
    let m_other = 10.0_f64;
    let bx = m_left;
    let by = m_other;
    let bw = sheet_w - m_left - m_other;
    let bh = sheet_h - m_other * 2.0;

    let layout = &doc.metadata.paper_layout;
    let denom = if layout.scale_denom.is_finite() && layout.scale_denom > 0.0 {
        layout.scale_denom
    } else {
        1.0
    };
    let inv_s = 1.0 / denom;
    let vp_cx = bx + bw * 0.46;
    let vp_cy = by + bh * 0.48;
    let cx = layout.viewport_center_mm.x;
    let cy = layout.viewport_center_mm.y;

    let scene = extract_scene(doc, DEFAULT_CIRCLE_SEGMENTS);
    let mut out = String::with_capacity(8192);
    let _ = writeln!(
        out,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sheet_w}mm\" height=\"{sheet_h}mm\" viewBox=\"0 0 {sheet_w} {sheet_h}\">"
    );
    let _ = writeln!(
        out,
        "  <rect x=\"0\" y=\"0\" width=\"{sheet_w}\" height=\"{sheet_h}\" fill=\"#FFFFFF\"/>"
    );
    if layout.show_border {
        let _ = writeln!(
            out,
            "  <rect x=\"{bx:.3}\" y=\"{by:.3}\" width=\"{bw:.3}\" height=\"{bh:.3}\" fill=\"none\" stroke=\"#1C1C1E\" stroke-width=\"0.7\"/>"
        );
    }

    let _ = writeln!(out, "  <defs><clipPath id=\"sheet-clip\"><rect x=\"{bx:.3}\" y=\"{by:.3}\" width=\"{bw:.3}\" height=\"{bh:.3}\"/></clipPath></defs>");
    let _ = writeln!(
        out,
        "  <g clip-path=\"url(#sheet-clip)\" stroke-linecap=\"round\">"
    );

    for seg in &scene.segments {
        let wx1 = f64::from(seg.start_gpu[0]) + doc.origin.offset_mm.x;
        let wy1 = f64::from(seg.start_gpu[1]) + doc.origin.offset_mm.y;
        let wx2 = f64::from(seg.end_gpu[0]) + doc.origin.offset_mm.x;
        let wy2 = f64::from(seg.end_gpu[1]) + doc.origin.offset_mm.y;
        let sx1 = vp_cx + (wx1 - cx) * inv_s;
        let sy1 = vp_cy - (wy1 - cy) * inv_s;
        let sx2 = vp_cx + (wx2 - cx) * inv_s;
        let sy2 = vp_cy - (wy2 - cy) * inv_s;
        let hex = format!("#{:02X}{:02X}{:02X}", seg.color.r, seg.color.g, seg.color.b);
        let sw = (seg.lineweight_mm * 1.1).max(0.2);
        let _ = writeln!(
            out,
            "    <line x1=\"{sx1:.3}\" y1=\"{sy1:.3}\" x2=\"{sx2:.3}\" y2=\"{sy2:.3}\" stroke=\"{hex}\" stroke-width=\"{sw:.3}\"{}/>",
            dash_attr(seg.linetype)
        );
    }

    for txt in &scene.texts {
        let wx = f64::from(txt.position_gpu[0]) + doc.origin.offset_mm.x;
        let wy = f64::from(txt.position_gpu[1]) + doc.origin.offset_mm.y;
        let sx = vp_cx + (wx - cx) * inv_s;
        let sy = vp_cy - (wy - cy) * inv_s;
        let deg = -f64::from(txt.rotation_rad).to_degrees();
        let h = (f64::from(txt.height_mm) * inv_s).max(2.6);
        let hex = format!("#{:02X}{:02X}{:02X}", txt.color.r, txt.color.g, txt.color.b);
        let _ = writeln!(
            out,
            "    <text x=\"{sx:.3}\" y=\"{sy:.3}\" fill=\"{hex}\" font-family=\"sans-serif\" font-size=\"{h:.2}\" text-anchor=\"middle\" dominant-baseline=\"central\" transform=\"rotate({deg:.2} {sx:.3} {sy:.3})\">{}</text>",
            xml_escape(&txt.text)
        );
    }
    let _ = writeln!(out, "  </g>");

    if layout.show_title_block {
        let tw = bw.min(175.0_f64);
        let th = bh.min(42.0_f64);
        let tx = bx + bw - tw;
        let ty = by + bh - th;
        let r1 = ty + th * 0.45;
        let r2 = ty + th * 0.74;
        let c1 = tx + tw * 0.56;
        let c2 = tx + tw * 0.78;
        let proj = match doc.metadata.projection_angle {
            ProjectionAngle::FirstAngleIsoSni => "ISO/SNI (E)",
            ProjectionAngle::ThirdAngleAnsi => "ANSI (A)",
        };
        let _ = writeln!(
            out,
            "  <g font-family=\"sans-serif\" fill=\"#1C1C1E\">\n    <rect x=\"{tx:.2}\" y=\"{ty:.2}\" width=\"{tw:.2}\" height=\"{th:.2}\" fill=\"#FFFFFF\" stroke=\"#1C1C1E\" stroke-width=\"0.6\"/>\n    <line x1=\"{tx:.2}\" y1=\"{r1:.2}\" x2=\"{:.2}\" y2=\"{r1:.2}\" stroke=\"#1C1C1E\" stroke-width=\"0.35\"/>\n    <line x1=\"{tx:.2}\" y1=\"{r2:.2}\" x2=\"{:.2}\" y2=\"{r2:.2}\" stroke=\"#1C1C1E\" stroke-width=\"0.35\"/>\n    <line x1=\"{c1:.2}\" y1=\"{r1:.2}\" x2=\"{c1:.2}\" y2=\"{:.2}\" stroke=\"#1C1C1E\" stroke-width=\"0.35\"/>\n    <line x1=\"{c2:.2}\" y1=\"{r1:.2}\" x2=\"{c2:.2}\" y2=\"{:.2}\" stroke=\"#1C1C1E\" stroke-width=\"0.35\"/>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"5.2\" font-weight=\"700\">{}</text>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\">Digambar: {}</text>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\">Skala 1:{denom}</text>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\">{}</text>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\">No: {}</text>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\">{proj}</text>\n    <text x=\"{:.2}\" y=\"{:.2}\" font-size=\"3.2\">Rev {}</text>\n  </g>",
            tx + tw,
            tx + tw,
            ty + th,
            ty + th,
            tx + 4.0,
            ty + th * 0.28,
            xml_escape(&doc.metadata.title),
            tx + 4.0,
            (r1 + r2) * 0.5 + 1.0,
            xml_escape(&layout.drawn_by),
            c1 + 3.0,
            (r1 + r2) * 0.5 + 1.0,
            c2 + 3.0,
            (r1 + r2) * 0.5 + 1.0,
            doc.metadata.paper_size.label(),
            tx + 4.0,
            (r2 + ty + th) * 0.5 + 1.0,
            xml_escape(&layout.drawing_no),
            c1 + 3.0,
            (r2 + ty + th) * 0.5 + 1.0,
            c2 + 3.0,
            (r2 + ty + th) * 0.5 + 1.0,
            xml_escape(&layout.revision),
        );
    }

    let _ = writeln!(out, "</svg>");
    out
}

/// Strictly scan raw SVG text for XSS, XXE, external resource loading, and nesting bombs.
pub fn validate_svg_security(svg: &str, max_depth: usize) -> Result<(), SvgError> {
    let lower = svg
        .to_ascii_lowercase()
        .replace("xmlns=\"http://www.w3.org/2000/svg\"", "")
        .replace("xmlns='http://www.w3.org/2000/svg'", "");

    for banned in [
        "<!doctype",
        "<!entity",
        "<script",
        "<foreignobject",
        "<iframe",
        "<object",
        "<embed",
        "<style",
        "<image",
        "<animate",
        "<set ",
        "<handler",
    ] {
        if lower.contains(banned) {
            return Err(SvgError::SecurityViolation(format!(
                "forbidden construct '{banned}'"
            )));
        }
    }

    for uri in [
        "javascript:",
        "vbscript:",
        "http://",
        "https://",
        "file://",
        "ftp://",
        "data:",
        "xlink:href",
    ] {
        if lower.contains(uri) {
            return Err(SvgError::SecurityViolation(format!(
                "forbidden external/unsafe reference '{uri}'"
            )));
        }
    }

    // Reject inline DOM event handler attributes like `onload=`, `onclick=`, `onerror=`.
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        if (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n' || bytes[i] == b'\r')
            && bytes[i + 1] == b'o'
            && bytes[i + 2] == b'n'
            && bytes[i + 3].is_ascii_alphabetic()
        {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                return Err(SvgError::SecurityViolation(
                    "inline event handler attribute ('on*=') is forbidden".to_owned(),
                ));
            }
        }
        i += 1;
    }

    // XML nesting depth guard.
    let mut depth = 0usize;
    let mut pos = 0usize;
    while let Some(open_rel) = svg[pos..].find('<') {
        let start = pos + open_rel;
        let Some(close_rel) = svg[start..].find('>') else {
            return Err(SvgError::Malformed("unclosed XML tag".to_owned()));
        };
        let tag = &svg[start + 1..start + close_rel];
        let trimmed = tag.trim();
        if trimmed.starts_with('?') || trimmed.starts_with('!') || trimmed.ends_with('/') {
            // declaration, comment, or self-closing tag
        } else if trimmed.starts_with('/') {
            depth = depth.saturating_sub(1);
        } else {
            depth = depth.saturating_add(1);
            if depth > max_depth {
                return Err(SvgError::NestingTooDeep { max: max_depth });
            }
        }
        pos = start + close_rel + 1;
    }

    Ok(())
}

fn get_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let needle = name.as_bytes();
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        let prev_ok = i == 0 || bytes[i - 1].is_ascii_whitespace();
        if prev_ok && bytes[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    let val_start = j + 1;
                    if let Some(rel_end) = tag[val_start..].find(quote as char) {
                        return Some(&tag[val_start..val_start + rel_end]);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_num_attr(tag: &str, name: &str) -> Option<f64> {
    let raw = get_attr(tag, name)?.trim();
    let stripped = raw.trim_end_matches("mm").trim_end_matches("px").trim();
    let val = stripped.parse::<f64>().ok()?;
    if val.is_finite() {
        Some(val)
    } else {
        None
    }
}

fn parse_points_attr(raw: &str) -> Vec<Point2> {
    let nums: Vec<f64> = raw
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite()))
        .take(20_000)
        .collect();
    nums.chunks_exact(2)
        .map(|c| Point2 { x: c[0], y: c[1] })
        .collect()
}

/// Safely sanitize and import vector geometry from an untrusted SVG byte slice.
pub fn import_svg(bytes: &[u8], limits: SecurityLimits) -> Result<Document, SvgError> {
    let max_bytes = limits.max_entry_uncompressed_bytes as usize;
    if bytes.len() > max_bytes {
        return Err(SvgError::FileTooLarge {
            actual: bytes.len(),
            max: max_bytes,
        });
    }
    let svg = std::str::from_utf8(bytes).map_err(|_| SvgError::InvalidUtf8)?;
    validate_svg_security(svg, limits.max_json_depth)?;

    if !svg.to_ascii_lowercase().contains("<svg") {
        return Err(SvgError::Malformed("missing root <svg> element".to_owned()));
    }

    let max_entities = limits.max_entities.min(MAX_SVG_ENTITIES);
    let mut doc = Document::new("SVG Import");
    let layer_id = doc.active_layer_id;
    let mut count = 0usize;
    let mut pos = 0usize;

    while let Some(open_rel) = svg[pos..].find('<') {
        let start = pos + open_rel;
        let Some(close_rel) = svg[start..].find('>') else {
            return Err(SvgError::Malformed("unclosed XML tag".to_owned()));
        };
        let end = start + close_rel + 1;
        let raw_tag = svg[start + 1..start + close_rel].trim();
        let tag_body = raw_tag.trim_end_matches('/').trim();
        let tag_name = tag_body
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        let maybe_kind = match tag_name.as_str() {
            "line" => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                    parse_num_attr(tag_body, "x1"),
                    parse_num_attr(tag_body, "y1"),
                    parse_num_attr(tag_body, "x2"),
                    parse_num_attr(tag_body, "y2"),
                ) {
                    Some(EntityKind::Line2D {
                        start: Point2 { x: x1, y: y1 },
                        end: Point2 { x: x2, y: y2 },
                    })
                } else {
                    None
                }
            }
            "circle" => {
                if let (Some(cx), Some(cy), Some(r)) = (
                    parse_num_attr(tag_body, "cx"),
                    parse_num_attr(tag_body, "cy"),
                    parse_num_attr(tag_body, "r"),
                ) {
                    Some(EntityKind::Circle2D {
                        center: Point2 { x: cx, y: cy },
                        radius_mm: r,
                    })
                } else {
                    None
                }
            }
            "ellipse" => {
                if let (Some(cx), Some(cy), Some(rx), Some(ry)) = (
                    parse_num_attr(tag_body, "cx"),
                    parse_num_attr(tag_body, "cy"),
                    parse_num_attr(tag_body, "rx"),
                    parse_num_attr(tag_body, "ry"),
                ) {
                    Some(EntityKind::Ellipse2D {
                        center: Point2 { x: cx, y: cy },
                        rx_mm: rx,
                        ry_mm: ry,
                        rotation_rad: 0.0,
                    })
                } else {
                    None
                }
            }
            "rect" => {
                if let (Some(w), Some(h)) = (
                    parse_num_attr(tag_body, "width"),
                    parse_num_attr(tag_body, "height"),
                ) {
                    let x = parse_num_attr(tag_body, "x").unwrap_or(0.0);
                    let y = parse_num_attr(tag_body, "y").unwrap_or(0.0);
                    if w > 0.0 && h > 0.0 {
                        Some(EntityKind::Polyline2D {
                            points: vec![
                                Point2 { x, y },
                                Point2 { x: x + w, y },
                                Point2 { x: x + w, y: y + h },
                                Point2 { x, y: y + h },
                            ],
                            closed: true,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            "polyline" | "polygon" => get_attr(tag_body, "points").and_then(|raw| {
                let pts = parse_points_attr(raw);
                if pts.len() >= 2 {
                    Some(EntityKind::Polyline2D {
                        points: pts,
                        closed: tag_name == "polygon",
                    })
                } else {
                    None
                }
            }),
            "text" if !raw_tag.ends_with('/') => {
                if let (Some(x), Some(y)) =
                    (parse_num_attr(tag_body, "x"), parse_num_attr(tag_body, "y"))
                {
                    let h = parse_num_attr(tag_body, "font-size")
                        .unwrap_or(4.0)
                        .max(0.5);
                    if let Some(close_txt) = svg[end..].find("</text") {
                        let inner = xml_unescape(svg[end..end + close_txt].trim());
                        if !inner.is_empty() {
                            Some(EntityKind::Text2D {
                                position: Point2 { x, y },
                                text: inner,
                                height_mm: h,
                                rotation_rad: 0.0,
                            })
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };

        if let Some(kind) = maybe_kind {
            if count >= max_entities {
                return Err(SvgError::TooManyEntities { max: max_entities });
            }
            if doc
                .insert_entity_raw(EntityId::new(), layer_id, kind, None)
                .is_ok()
            {
                count += 1;
            }
        }
        pos = end;
    }

    Ok(doc)
}
