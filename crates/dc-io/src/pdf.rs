//! Clean-room pure-Rust scaled vector PDF 1.4 exporter (`mm -> pt`, ISO 216 A4–A0).
//!
//! Emits exact true-scale vector strokes, layer RGB colors, dash patterns,
//! ISO/SNI margin border (`20 mm` left binding), and title block — zero extra crates.

use dc_doc::{Document, LineType, ProjectionAngle};
use dc_render::{extract_scene, DEFAULT_CIRCLE_SEGMENTS};
use std::fmt::Write as _;
use thiserror::Error;

const PT_PER_MM: f64 = 72.0 / 25.4;

#[derive(Debug, Error)]
pub enum PdfError {
    #[error("PDF formatting failed: {0}")]
    Format(#[from] std::fmt::Error),
}

fn pdf_escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            'Ø' | 'ø' => out.push_str("D="),
            '°' => out.push_str(" deg"),
            '×' => out.push('x'),
            '–' | '—' => out.push('-'),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn pdf_dash(lt: LineType) -> &'static str {
    match lt {
        LineType::Dashed | LineType::Hidden => "[12 6] 0 d",
        LineType::DashDot => "[16 5 3 5] 0 d",
        LineType::Center => "[22 5 4 5] 0 d",
        LineType::Dotted => "[2 5] 0 d",
        LineType::Continuous => "[] 0 d",
    }
}

/// Export a Draften `Document` to a valid, accurately scaled vector PDF 1.4 byte buffer.
pub fn export_pdf(doc: &Document) -> Result<Vec<u8>, PdfError> {
    let (sheet_w_mm, sheet_h_mm) = doc
        .metadata
        .paper_size
        .oriented_mm(doc.metadata.paper_orientation);
    let sheet_w_pt = sheet_w_mm * PT_PER_MM;
    let sheet_h_pt = sheet_h_mm * PT_PER_MM;

    let m_left = 20.0_f64;
    let m_other = 10.0_f64;
    let bx = m_left;
    let by = m_other;
    let bw = sheet_w_mm - m_left - m_other;
    let bh = sheet_h_mm - m_other * 2.0;

    let layout = &doc.metadata.paper_layout;
    let denom = if layout.scale_denom.is_finite() && layout.scale_denom > 0.0 {
        layout.scale_denom
    } else {
        1.0
    };
    let inv_s = 1.0 / denom;
    let vp_cx_mm = bx + bw * 0.46;
    let vp_cy_mm = by + bh * 0.52;
    let cx = layout.viewport_center_mm.x;
    let cy = layout.viewport_center_mm.y;

    let mut content = String::with_capacity(16_384);
    writeln!(content, "1 J 1 j")?; // round cap & join

    // Border & clipping rectangle (PDF origin is bottom-left!)
    writeln!(content, "q")?;
    if layout.show_border {
        writeln!(
            content,
            "0.11 0.11 0.12 RG {:.3} w [] 0 d {:.3} {:.3} {:.3} {:.3} re S",
            0.7 * PT_PER_MM,
            bx * PT_PER_MM,
            by * PT_PER_MM,
            bw * PT_PER_MM,
            bh * PT_PER_MM
        )?;
    }
    writeln!(
        content,
        "{:.3} {:.3} {:.3} {:.3} re W n",
        bx * PT_PER_MM,
        by * PT_PER_MM,
        bw * PT_PER_MM,
        bh * PT_PER_MM
    )?;

    let scene = extract_scene(doc, DEFAULT_CIRCLE_SEGMENTS);
    for seg in &scene.segments {
        let wx1 = f64::from(seg.start_gpu[0]) + doc.origin.offset_mm.x;
        let wy1 = f64::from(seg.start_gpu[1]) + doc.origin.offset_mm.y;
        let wx2 = f64::from(seg.end_gpu[0]) + doc.origin.offset_mm.x;
        let wy2 = f64::from(seg.end_gpu[1]) + doc.origin.offset_mm.y;
        let px1 = (vp_cx_mm + (wx1 - cx) * inv_s) * PT_PER_MM;
        let py1 = (vp_cy_mm + (wy1 - cy) * inv_s) * PT_PER_MM;
        let px2 = (vp_cx_mm + (wx2 - cx) * inv_s) * PT_PER_MM;
        let py2 = (vp_cy_mm + (wy2 - cy) * inv_s) * PT_PER_MM;
        let r = f64::from(seg.color.r) / 255.0;
        let g = f64::from(seg.color.g) / 255.0;
        let b = f64::from(seg.color.b) / 255.0;
        let lw_pt = (f64::from(seg.lineweight_mm) * PT_PER_MM).max(0.45);
        writeln!(
            content,
            "{r:.3} {g:.3} {b:.3} RG {lw_pt:.3} w {} {px1:.3} {py1:.3} m {px2:.3} {py2:.3} l S",
            pdf_dash(seg.linetype)
        )?;
    }

    for txt in &scene.texts {
        let wx = f64::from(txt.position_gpu[0]) + doc.origin.offset_mm.x;
        let wy = f64::from(txt.position_gpu[1]) + doc.origin.offset_mm.y;
        let tx = (vp_cx_mm + (wx - cx) * inv_s) * PT_PER_MM;
        let ty = (vp_cy_mm + (wy - cy) * inv_s) * PT_PER_MM;
        let h_pt = (f64::from(txt.height_mm) * inv_s * PT_PER_MM).max(6.0);
        let r = f64::from(txt.color.r) / 255.0;
        let g = f64::from(txt.color.g) / 255.0;
        let b = f64::from(txt.color.b) / 255.0;
        let (sa, ca) = f64::from(txt.rotation_rad).sin_cos();
        let safe = pdf_escape_text(&txt.text);
        writeln!(
            content,
            "BT /F1 {h_pt:.2} Tf {r:.3} {g:.3} {b:.3} rg {ca:.5} {sa:.5} {:.5} {ca:.5} {tx:.3} {ty:.3} Tm ({safe}) Tj ET",
            -sa
        )?;
    }
    writeln!(content, "Q")?;

    // ISO/SNI Title Block (Etiket Gambar) bottom-right
    if layout.show_title_block {
        let tw = bw.min(175.0_f64) * PT_PER_MM;
        let th = bh.min(42.0_f64) * PT_PER_MM;
        let tx = (bx + bw) * PT_PER_MM - tw;
        let ty = by * PT_PER_MM;
        let r1 = ty + th * 0.26;
        let r2 = ty + th * 0.55;
        let c1 = tx + tw * 0.56;
        let c2 = tx + tw * 0.78;
        let proj = match doc.metadata.projection_angle {
            ProjectionAngle::FirstAngleIsoSni => "ISO/SNI (E)",
            ProjectionAngle::ThirdAngleAnsi => "ANSI (A)",
        };

        writeln!(
            content,
            "1 1 1 rg {tx:.2} {ty:.2} {tw:.2} {th:.2} re f 0.11 0.11 0.12 RG 0.11 0.11 0.12 rg [] 0 d 1.4 w {tx:.2} {ty:.2} {tw:.2} {th:.2} re S"
        )?;
        writeln!(
            content,
            "0.7 w {tx:.2} {r1:.2} m {:.2} {r1:.2} l {tx:.2} {r2:.2} m {:.2} {r2:.2} l {c1:.2} {ty:.2} m {c1:.2} {r2:.2} l {c2:.2} {ty:.2} m {c2:.2} {r2:.2} l S",
            tx + tw,
            tx + tw
        )?;
        writeln!(
            content,
            "BT /F1 13 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET",
            tx + 8.0,
            r2 + (ty + th - r2) * 0.42,
            pdf_escape_text(&doc.metadata.title)
        )?;
        writeln!(
            content,
            "BT /F1 8.5 Tf 1 0 0 1 {:.2} {:.2} Tm (Digambar: {}) Tj ET",
            tx + 8.0,
            r1 + (r2 - r1) * 0.36,
            pdf_escape_text(&layout.drawn_by)
        )?;
        writeln!(
            content,
            "BT /F1 8.5 Tf 1 0 0 1 {:.2} {:.2} Tm (Skala 1:{denom}) Tj ET",
            c1 + 6.0,
            r1 + (r2 - r1) * 0.36
        )?;
        writeln!(
            content,
            "BT /F1 8.5 Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj ET",
            c2 + 6.0,
            r1 + (r2 - r1) * 0.36,
            doc.metadata.paper_size.label()
        )?;
        writeln!(
            content,
            "BT /F1 8.5 Tf 1 0 0 1 {:.2} {:.2} Tm (No: {}) Tj ET",
            tx + 8.0,
            ty + (r1 - ty) * 0.36,
            pdf_escape_text(&layout.drawing_no)
        )?;
        writeln!(
            content,
            "BT /F1 8.5 Tf 1 0 0 1 {:.2} {:.2} Tm ({proj}) Tj ET",
            c1 + 6.0,
            ty + (r1 - ty) * 0.36
        )?;
        writeln!(
            content,
            "BT /F1 8.5 Tf 1 0 0 1 {:.2} {:.2} Tm (Rev {}) Tj ET",
            c2 + 6.0,
            ty + (r1 - ty) * 0.36,
            pdf_escape_text(&layout.revision)
        )?;
    }

    let content_bytes = content.as_bytes();
    let objects: Vec<String> = vec![
        "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_owned(),
        "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_owned(),
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {sheet_w_pt:.3} {sheet_h_pt:.3}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n"
        ),
        format!(
            "4 0 obj\n<< /Length {} >>\nstream\n{content}endstream\nendobj\n",
            content_bytes.len()
        ),
        "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_owned(),
    ];

    let mut pdf = Vec::with_capacity(content_bytes.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut offsets: Vec<usize> = Vec::with_capacity(objects.len() + 1);
    offsets.push(0);
    for obj in &objects {
        offsets.push(pdf.len());
        pdf.extend_from_slice(obj.as_bytes());
    }
    let xref_offset = pdf.len();
    let mut trailer = String::new();
    writeln!(trailer, "xref\n0 {}", objects.len() + 1)?;
    writeln!(trailer, "0000000000 65535 f ")?;
    for off in offsets.iter().skip(1) {
        writeln!(trailer, "{off:010} 00000 n ")?;
    }
    writeln!(
        trailer,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF",
        objects.len() + 1
    )?;
    pdf.extend_from_slice(trailer.as_bytes());
    Ok(pdf)
}
