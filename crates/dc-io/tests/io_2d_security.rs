//! Stage 2C integration, security, corrupt-corpus, and fuzz tests for DXF, SVG, PDF, and LibreDWG bridge.

use dc_doc::{
    BlockDef, BlockId, ColorRgba, Document, EntityId, EntityKind, HatchPattern, LayerId, LineType,
    PaperOrientation, PaperSize,
};
use dc_io::{
    export_dxf, export_pdf, export_svg, import_dxf, import_svg, probe_libredwg, DxfError,
    SecurityLimits, SvgError,
};
use dc_math::Point2;

fn build_rich_doc() -> Result<Document, Box<dyn std::error::Error>> {
    let mut doc = Document::new("Pelat Uji 2C");
    doc.metadata.paper_size = PaperSize::A3;
    doc.metadata.paper_orientation = PaperOrientation::Landscape;
    doc.metadata.paper_layout.scale_denom = 1.0;
    doc.metadata.paper_layout.drawing_no = "DRF-2C-01".to_owned();
    doc.metadata.paper_layout.drawn_by = "Draften QA".to_owned();

    let red_layer = LayerId::new();
    doc.create_layer_raw(
        red_layer,
        "Sumbu".to_owned(),
        ColorRgba {
            r: 220,
            g: 38,
            b: 38,
            a: 255,
        },
        0.25,
        LineType::Center,
    )?;

    let main_layer = doc.active_layer_id;
    doc.insert_entity_raw(
        EntityId::new(),
        main_layer,
        EntityKind::Polyline2D {
            points: vec![
                Point2::new(-80.0, -40.0)?,
                Point2::new(80.0, -40.0)?,
                Point2::new(80.0, 40.0)?,
                Point2::new(-80.0, 40.0)?,
            ],
            closed: true,
        },
        None,
    )?;
    doc.insert_entity_raw(
        EntityId::new(),
        main_layer,
        EntityKind::Circle2D {
            center: Point2::new(-30.0, 0.0)?,
            radius_mm: 18.0,
        },
        None,
    )?;
    doc.insert_entity_raw(
        EntityId::new(),
        main_layer,
        EntityKind::Arc2D {
            center: Point2::new(35.0, 0.0)?,
            radius_mm: 20.0,
            start_angle_rad: 0.0,
            end_angle_rad: std::f64::consts::PI,
        },
        None,
    )?;
    doc.insert_entity_raw(
        EntityId::new(),
        red_layer,
        EntityKind::Line2D {
            start: Point2::new(-95.0, 0.0)?,
            end: Point2::new(95.0, 0.0)?,
        },
        None,
    )?;
    doc.insert_entity_raw(
        EntityId::new(),
        main_layer,
        EntityKind::DimensionLinear {
            p1: Point2::new(-80.0, -40.0)?,
            p2: Point2::new(80.0, -40.0)?,
            offset_mm: -14.0,
            text_override: None,
        },
        None,
    )?;
    doc.insert_entity_raw(
        EntityId::new(),
        main_layer,
        EntityKind::Hatch2D {
            boundary: vec![
                Point2::new(15.0, -20.0)?,
                Point2::new(55.0, -20.0)?,
                Point2::new(55.0, 20.0)?,
                Point2::new(15.0, 20.0)?,
            ],
            pattern: HatchPattern::Diagonal,
            spacing_mm: 6.0,
            angle_rad: 0.0,
        },
        None,
    )?;
    let bid = BlockId::new();
    doc.upsert_block_raw(BlockDef {
        id: bid,
        name: "Baut".to_owned(),
        base_point: Point2::ORIGIN,
        entities: vec![EntityKind::Polygon2D {
            center: Point2::ORIGIN,
            radius_mm: 7.0,
            sides: 6,
            rotation_rad: 0.0,
        }],
        description: None,
    })?;
    doc.insert_entity_raw(
        EntityId::new(),
        main_layer,
        EntityKind::BlockRef {
            block_id: bid,
            position: Point2::new(-65.0, 25.0)?,
            scale: 1.0,
            rotation_rad: 0.0,
        },
        None,
    )?;
    Ok(doc)
}

#[test]
fn dxf_roundtrip_preserves_geometry_and_layers() -> Result<(), Box<dyn std::error::Error>> {
    let doc = build_rich_doc()?;
    let dxf = export_dxf(&doc);
    assert!(dxf.contains("SECTION\n2\nENTITIES"));
    assert!(dxf.contains("Sumbu"));
    assert!(dxf.contains("CENTER"));
    assert!(dxf.contains("CIRCLE"));
    assert!(dxf.contains("ARC"));
    assert!(dxf.contains("POLYLINE"));

    let reimported = import_dxf(dxf.as_bytes(), SecurityLimits::default())?;
    assert!(reimported.entity_count() >= 5);
    assert!(reimported.layers.values().any(|l| l.name == "Sumbu"));
    Ok(())
}

#[test]
fn svg_export_is_clean_and_roundtrips() -> Result<(), Box<dyn std::error::Error>> {
    let doc = build_rich_doc()?;
    let svg = export_svg(&doc);
    assert!(svg.contains("<svg "));
    assert!(svg.contains("width=\"420mm\""));
    assert!(svg.contains("height=\"297mm\""));
    assert!(svg.contains("ISO/SNI (E)"));
    assert!(svg.contains("DRF-2C-01"));
    assert!(svg.contains("stroke-dasharray="));
    assert!(!svg.to_ascii_lowercase().contains("<script"));

    let reimported = import_svg(svg.as_bytes(), SecurityLimits::default())?;
    assert!(reimported.entity_count() >= 20);
    Ok(())
}

#[test]
fn svg_security_blocks_xss_xxe_and_external_resources() {
    let limits = SecurityLimits::default();
    let payloads = [
        r#"<svg><script>alert(1)</script></svg>"#,
        r#"<svg onload="alert(1)"><line x1="0" y1="0" x2="10" y2="10"/></svg>"#,
        r#"<svg><rect onclick="evil()" width="10" height="10"/></svg>"#,
        r#"<svg><foreignObject><body/></foreignObject></svg>"#,
        r#"<svg><iframe src="foo"></iframe></svg>"#,
        r#"<!DOCTYPE svg [<!ENTITY xxe SYSTEM "file:///etc/passwd">]><svg>&xxe;</svg>"#,
        r#"<svg><image href="https://evil.example/a.png"/></svg>"#,
        r#"<svg><image xlink:href="x.png"/></svg>"#,
        r#"<svg><a href="javascript:alert(1)"><line x1="0" y1="0" x2="5" y2="5"/></a></svg>"#,
        r#"<svg><image href="data:image/png;base64,AAAA"/></svg>"#,
    ];

    for bad in payloads {
        let res = import_svg(bad.as_bytes(), limits);
        assert!(
            matches!(res, Err(SvgError::SecurityViolation(_))),
            "expected SecurityViolation for: {bad}, got: {res:?}"
        );
    }

    // Deep nesting bomb
    let deep = format!("{}<svg/>{}", "<g>".repeat(80), "</g>".repeat(80));
    assert!(matches!(
        import_svg(deep.as_bytes(), limits),
        Err(SvgError::NestingTooDeep { .. })
    ));

    // Size limit enforcement
    let tight = SecurityLimits {
        max_entry_uncompressed_bytes: 32,
        ..SecurityLimits::default()
    };
    assert!(matches!(
        import_svg(
            b"<svg><line x1=\"0\" y1=\"0\" x2=\"10\" y2=\"10\"/></svg>",
            tight
        ),
        Err(SvgError::FileTooLarge { .. })
    ));
}

#[test]
fn dxf_rejects_binary_invalid_utf8_and_oversized() {
    let limits = SecurityLimits::default();
    assert!(matches!(
        import_dxf(b"AutoCAD Binary DXF\r\n\x1a\x00", limits),
        Err(DxfError::BinaryDxfUnsupported)
    ));
    assert!(matches!(
        import_dxf(&[0xFF, 0xFE, 0xFD], limits),
        Err(DxfError::InvalidUtf8)
    ));
    assert!(matches!(
        import_dxf(b"not\na\ndxf", limits),
        Err(DxfError::Malformed(_))
    ));
    let tight = SecurityLimits {
        max_entry_uncompressed_bytes: 16,
        ..SecurityLimits::default()
    };
    assert!(matches!(
        import_dxf(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n", tight),
        Err(DxfError::FileTooLarge { .. })
    ));
}

#[test]
fn deterministic_fuzz_dxf_and_svg_1000_iterations_never_panics() {
    let limits = SecurityLimits::default();
    let seed_dxf = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n1.0\n20\n2.0\n11\n30.0\n21\n40.0\n0\nENDSEC\n0\nEOF\n";
    let seed_svg = br#"<svg width="100mm" height="100mm"><line x1="0" y1="0" x2="50" y2="50"/><circle cx="20" cy="20" r="10"/></svg>"#;

    let mut state: u64 = 0xD2AF_7E2C_5EED_2027;
    let mut next_u64 = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        state
    };

    for i in 0..500 {
        let mut dxf_mut = seed_dxf.to_vec();
        let pos = (next_u64() as usize) % dxf_mut.len();
        dxf_mut[pos] ^= (next_u64() & 0xFF) as u8;
        if i % 5 == 0 {
            dxf_mut.truncate((next_u64() as usize) % dxf_mut.len().max(1));
        }
        let _ = import_dxf(&dxf_mut, limits);

        let mut svg_mut = seed_svg.to_vec();
        let spos = (next_u64() as usize) % svg_mut.len();
        svg_mut[spos] ^= (next_u64() & 0xFF) as u8;
        if i % 5 == 0 {
            svg_mut.truncate((next_u64() as usize) % svg_mut.len().max(1));
        }
        let _ = import_svg(&svg_mut, limits);
    }
}

#[test]
fn vector_pdf_has_valid_a3_mediabox_and_title_block() -> Result<(), Box<dyn std::error::Error>> {
    let doc = build_rich_doc()?;
    let pdf = export_pdf(&doc)?;
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.starts_with("%PDF-1.4\n"));
    // A3 landscape: 420 mm * 72/25.4 ≈ 1190.551 pt, 297 mm ≈ 841.890 pt
    assert!(text.contains("/MediaBox [0 0 1190.551 841.890]"));
    assert!(text.contains("Pelat Uji 2C"));
    assert!(text.contains("DRF-2C-01"));
    assert!(text.contains("ISO/SNI (E)"));
    assert!(text.contains("Skala 1:1"));
    assert!(text.contains("xref\n0 6"));
    assert!(text.trim_end().ends_with("%%EOF"));
    Ok(())
}

#[test]
fn dwg_bridge_probe_is_honest_and_never_panics() {
    let status = probe_libredwg();
    assert!(status.license_note.contains("GPL-3.0"));
    assert!(!status.message_id.is_empty());
    assert!(!status.message_en.is_empty());
}
