//! Golden Geometry Regression Tests (`AGENTS.md` §4.13).
//!
//! Verifies volume, surface area, 2-manifoldness (`V - E + F = 2`, zero unmatched
//! half-edges), tessellation caching, Document DAG cycle rejection & incremental
//! recomputation, and persistent `TopoRef` stability across 3x consecutive
//! dimension edits.

use dc_doc::{DagError, DagNodeKind, FeatureDag, FeatureNodeId, PrimitiveSpec, TopoKind, TopoRole};
use dc_kernel_ffi::{
    compute_mesh_properties, verify_manifold, AnalyticalKernel, GeometryKernel, TessellationCache,
};
use dc_math::Point3;
use std::f64::consts::PI;

fn rel_err(actual: f64, expected: f64) -> f64 {
    ((actual - expected) / expected.max(1e-9)).abs()
}

#[test]
fn golden_box_volume_area_and_manifold() -> Result<(), Box<dyn std::error::Error>> {
    let kernel = AnalyticalKernel::new();
    let spec = PrimitiveSpec::Box {
        width_mm: 40.0,
        depth_mm: 25.0,
        height_mm: 12.5,
    };
    let solid = kernel.make_primitive(
        FeatureNodeId::new(),
        &spec,
        Point3::new(0.0, 0.0, 0.0)?,
        [100, 140, 210, 255],
        None,
    )?;
    let mesh = kernel.tessellate(&solid, 0.1)?;
    let report = verify_manifold(&mesh);
    assert!(report.is_manifold, "box must be 2-manifold: {report:?}");
    assert_eq!(report.unmatched_half_edges, 0);
    assert_eq!(report.euler_characteristic, 2);

    let (vol, area, bb_min, bb_max) = compute_mesh_properties(&mesh);
    let expected_vol = 40.0 * 25.0 * 12.5;
    let expected_area = 2.0 * (40.0 * 25.0 + 40.0 * 12.5 + 25.0 * 12.5);
    assert!(
        rel_err(vol, expected_vol) < 1e-9,
        "vol {vol} != {expected_vol}"
    );
    assert!(
        rel_err(area, expected_area) < 1e-9,
        "area {area} != {expected_area}"
    );
    assert!((bb_min.x - (-20.0)).abs() < 1e-9);
    assert!((bb_max.x - 20.0).abs() < 1e-9);
    assert!((bb_min.z - 0.0).abs() < 1e-9);
    assert!((bb_max.z - 12.5).abs() < 1e-9);
    Ok(())
}

#[test]
fn golden_cylinder_volume_area_and_manifold() -> Result<(), Box<dyn std::error::Error>> {
    let kernel = AnalyticalKernel::new();
    let r = 15.0;
    let h = 42.0;
    let spec = PrimitiveSpec::Cylinder {
        radius_mm: r,
        height_mm: h,
        segments: 64,
    };
    let solid = kernel.make_primitive(
        FeatureNodeId::new(),
        &spec,
        Point3::new(10.0, -5.0, 2.0)?,
        [100, 140, 210, 255],
        None,
    )?;
    let mesh = kernel.tessellate(&solid, 0.1)?;
    let report = verify_manifold(&mesh);
    assert!(
        report.is_manifold,
        "cylinder must be 2-manifold: {report:?}"
    );
    assert_eq!(report.unmatched_half_edges, 0);
    assert_eq!(report.euler_characteristic, 2);

    let props = kernel.mass_properties(&solid)?;
    let expected_vol = PI * r * r * h;
    let expected_area = 2.0 * PI * r * (r + h);
    assert!(
        rel_err(props.volume_mm3, expected_vol) < 0.01,
        "vol {} vs {}",
        props.volume_mm3,
        expected_vol
    );
    assert!(
        rel_err(props.surface_area_mm2, expected_area) < 0.01,
        "area {} vs {}",
        props.surface_area_mm2,
        expected_area
    );
    Ok(())
}

#[test]
fn golden_sphere_volume_area_and_manifold() -> Result<(), Box<dyn std::error::Error>> {
    let kernel = AnalyticalKernel::new();
    let r = 20.0;
    let spec = PrimitiveSpec::Sphere {
        radius_mm: r,
        rings: 24,
        segments: 48,
    };
    let solid = kernel.make_primitive(
        FeatureNodeId::new(),
        &spec,
        Point3::new(0.0, 0.0, 20.0)?,
        [100, 140, 210, 255],
        None,
    )?;
    let mesh = kernel.tessellate(&solid, 0.1)?;
    let report = verify_manifold(&mesh);
    assert!(report.is_manifold, "sphere must be 2-manifold: {report:?}");
    assert_eq!(report.unmatched_half_edges, 0);
    assert_eq!(report.euler_characteristic, 2);

    let props = kernel.mass_properties(&solid)?;
    let expected_vol = (4.0 / 3.0) * PI * r * r * r;
    let expected_area = 4.0 * PI * r * r;
    assert!(rel_err(props.volume_mm3, expected_vol) < 0.02);
    assert!(rel_err(props.surface_area_mm2, expected_area) < 0.02);
    Ok(())
}

#[test]
fn golden_cone_and_frustum_volume_area_and_manifold() -> Result<(), Box<dyn std::error::Error>> {
    let kernel = AnalyticalKernel::new();
    // 1. Pure cone (top_radius = 0)
    let r1 = 14.0;
    let h = 30.0;
    let cone_spec = PrimitiveSpec::Cone {
        base_radius_mm: r1,
        top_radius_mm: 0.0,
        height_mm: h,
        segments: 64,
    };
    let cone = kernel.make_primitive(
        FeatureNodeId::new(),
        &cone_spec,
        Point3::new(0.0, 0.0, 0.0)?,
        [100, 140, 210, 255],
        None,
    )?;
    let cone_mesh = kernel.tessellate(&cone, 0.1)?;
    let cone_report = verify_manifold(&cone_mesh);
    assert!(
        cone_report.is_manifold,
        "cone must be 2-manifold: {cone_report:?}"
    );
    assert_eq!(cone_report.unmatched_half_edges, 0);
    assert_eq!(cone_report.euler_characteristic, 2);
    let cone_props = kernel.mass_properties(&cone)?;
    let slant = (r1 * r1 + h * h).sqrt();
    assert!(rel_err(cone_props.volume_mm3, (1.0 / 3.0) * PI * r1 * r1 * h) < 0.01);
    assert!(rel_err(cone_props.surface_area_mm2, PI * r1 * (r1 + slant)) < 0.01);

    // 2. Frustum (top_radius > 0)
    let r2 = 6.0;
    let frustum_spec = PrimitiveSpec::Cone {
        base_radius_mm: r1,
        top_radius_mm: r2,
        height_mm: h,
        segments: 64,
    };
    let frustum = kernel.make_primitive(
        FeatureNodeId::new(),
        &frustum_spec,
        Point3::new(0.0, 0.0, 0.0)?,
        [100, 140, 210, 255],
        None,
    )?;
    let frustum_mesh = kernel.tessellate(&frustum, 0.1)?;
    let f_report = verify_manifold(&frustum_mesh);
    assert!(
        f_report.is_manifold,
        "frustum must be 2-manifold: {f_report:?}"
    );
    assert_eq!(f_report.euler_characteristic, 2);
    let f_props = kernel.mass_properties(&frustum)?;
    let f_vol = (1.0 / 3.0) * PI * h * (r1 * r1 + r1 * r2 + r2 * r2);
    let f_slant = ((r1 - r2) * (r1 - r2) + h * h).sqrt();
    let f_area = PI * (r1 * r1 + r2 * r2 + (r1 + r2) * f_slant);
    assert!(rel_err(f_props.volume_mm3, f_vol) < 0.01);
    assert!(rel_err(f_props.surface_area_mm2, f_area) < 0.01);
    Ok(())
}

#[test]
fn golden_three_consecutive_dimension_edits_preserve_topo_ref_and_cache(
) -> Result<(), Box<dyn std::error::Error>> {
    let kernel = AnalyticalKernel::new();
    let cache = TessellationCache::new();
    let mut dag = FeatureDag::new();

    let box_id = FeatureNodeId::new();
    dag.add_node(
        box_id,
        "Parametric Block",
        DagNodeKind::SolidPrimitive {
            primitive: PrimitiveSpec::Box {
                width_mm: 20.0,
                depth_mm: 20.0,
                height_mm: 10.0,
            },
            origin_mm: Point3::new(0.0, 0.0, 0.0)?,
            color: [90, 130, 200, 255],
        },
        Vec::new(),
    )?;
    let untouched_id = FeatureNodeId::new();
    dag.add_node(
        untouched_id,
        "Untouched Cylinder",
        DagNodeKind::SolidPrimitive {
            primitive: PrimitiveSpec::Cylinder {
                radius_mm: 5.0,
                height_mm: 15.0,
                segments: 24,
            },
            origin_mm: Point3::new(50.0, 0.0, 0.0)?,
            color: [180, 120, 90, 255],
        },
        Vec::new(),
    )?;
    assert_eq!(dag.recompute_dirty()?.len(), 2);

    let initial_solid = kernel.make_primitive(
        box_id,
        &PrimitiveSpec::Box {
            width_mm: 20.0,
            depth_mm: 20.0,
            height_mm: 10.0,
        },
        Point3::new(0.0, 0.0, 0.0)?,
        [90, 130, 200, 255],
        None,
    )?;
    let top_cap_ref = initial_solid
        .topo_refs
        .iter()
        .find(|r| r.kind == TopoKind::Face && r.role == TopoRole::TopCap)
        .ok_or("missing TopCap TopoRef")?
        .clone();

    let ref_node_id = FeatureNodeId::new();
    dag.add_node(
        ref_node_id,
        "Top Face Datum",
        DagNodeKind::ReferenceFeature {
            target: top_cap_ref.clone(),
        },
        vec![box_id],
    )?;
    assert_eq!(dag.recompute_dirty()?.len(), 1);

    // Cache hit check on untouched cylinder
    let cyl_solid = kernel.make_primitive(
        untouched_id,
        &PrimitiveSpec::Cylinder {
            radius_mm: 5.0,
            height_mm: 15.0,
            segments: 24,
        },
        Point3::new(50.0, 0.0, 0.0)?,
        [180, 120, 90, 255],
        None,
    )?;
    let _ = cache.get_or_tessellate(&kernel, &cyl_solid, 0.1)?;
    let _ = cache.get_or_tessellate(&kernel, &cyl_solid, 0.1)?;
    let (hits, misses, _) = cache.stats();
    assert_eq!((hits, misses), (1, 1));

    // Edit dimensions 3x consecutively and verify DAG incremental recomputation,
    // exact golden volume, manifoldness, and persistent TopoRef resolution.
    let edits = [(30.0, 25.0, 15.0), (55.5, 18.0, 8.0), (12.0, 40.0, 22.0)];
    let mut prev_solid = initial_solid;
    for (w, d, h) in edits {
        let new_spec = PrimitiveSpec::Box {
            width_mm: w,
            depth_mm: d,
            height_mm: h,
        };
        dag.update_primitive(box_id, new_spec.clone(), None)?;
        let recomputed = dag.recompute_dirty()?;
        assert_eq!(
            recomputed.len(),
            2,
            "only edited box and its dependent reference feature should recompute"
        );
        assert!(!recomputed.contains(&untouched_id));

        let next_solid = kernel.make_primitive(
            box_id,
            &new_spec,
            Point3::new(0.0, 0.0, 0.0)?,
            [90, 130, 200, 255],
            Some(&prev_solid.topo_refs),
        )?;
        let resolved = next_solid
            .history
            .resolve(&top_cap_ref, &next_solid.topo_refs)
            .ok_or("TopCap TopoRef lost after edit")?;
        assert_eq!(resolved.signature_hash, top_cap_ref.signature_hash);

        let props = kernel.mass_properties(&next_solid)?;
        assert!(props.is_manifold);
        assert_eq!(props.euler_characteristic, 2);
        assert!(rel_err(props.volume_mm3, w * d * h) < 1e-9);
        prev_solid = next_solid;
    }

    let untouched_node = dag
        .nodes
        .get(&untouched_id)
        .ok_or("missing untouched node")?;
    assert_eq!(
        untouched_node.eval_count, 1,
        "unrelated node must never be recomputed"
    );
    Ok(())
}

#[test]
fn dag_rejects_cycles() -> Result<(), Box<dyn std::error::Error>> {
    let mut dag = FeatureDag::new();
    let a = FeatureNodeId::new();
    let b = FeatureNodeId::new();
    dag.add_node(
        a,
        "A",
        DagNodeKind::Parameter { value_mm: 10.0 },
        Vec::new(),
    )?;
    dag.add_node(b, "B", DagNodeKind::Parameter { value_mm: 20.0 }, vec![a])?;
    let err = dag.add_dependency(a, b);
    assert_eq!(err, Err(DagError::CycleDetected));
    Ok(())
}

fn build_constrained_rect_sketch(
    width_mm: f64,
    depth_mm: f64,
) -> Result<dc_doc::SketchData, Box<dyn std::error::Error>> {
    use dc_doc::{SketchData, SketchPlane};
    use dc_solver::{Constraint2D, PointVar, SketchPrimitive2D, SolveStatus};

    let mut sk = SketchData {
        plane: SketchPlane::Xy,
        points: vec![
            PointVar {
                id: 1,
                x: 0.0,
                y: 0.0,
                fixed: true,
            },
            PointVar {
                id: 2,
                x: width_mm * 0.9,
                y: 1.5,
                fixed: false,
            },
            PointVar {
                id: 3,
                x: width_mm * 1.05,
                y: depth_mm * 0.95,
                fixed: false,
            },
            PointVar {
                id: 4,
                x: -1.0,
                y: depth_mm * 1.02,
                fixed: false,
            },
        ],
        circles: vec![],
        entities: vec![
            SketchPrimitive2D::Line { id: 1, a: 1, b: 2 },
            SketchPrimitive2D::Line { id: 2, a: 2, b: 3 },
            SketchPrimitive2D::Line { id: 3, a: 3, b: 4 },
            SketchPrimitive2D::Line { id: 4, a: 4, b: 1 },
        ],
        constraints: vec![
            Constraint2D::Horizontal { id: 1, a: 1, b: 2 },
            Constraint2D::Horizontal { id: 2, a: 4, b: 3 },
            Constraint2D::Vertical { id: 3, a: 2, b: 3 },
            Constraint2D::Vertical { id: 4, a: 1, b: 4 },
            Constraint2D::Distance {
                id: 5,
                a: 1,
                b: 2,
                length_mm: width_mm,
            },
            Constraint2D::Distance {
                id: 6,
                a: 2,
                b: 3,
                length_mm: depth_mm,
            },
        ],
        last_status: None,
        closed_loops: vec![],
    };
    let rep = sk.solve_and_update()?;
    assert_eq!(rep.result.status, SolveStatus::FullyConstrained);
    assert_eq!(sk.closed_loops.len(), 1);
    Ok(sk)
}

fn build_constrained_circle_sketch_on_face(
    target_face: dc_doc::TopoRef,
    face_z_mm: f64,
    cx_mm: f64,
    cy_mm: f64,
    radius_mm: f64,
) -> Result<dc_doc::SketchData, Box<dyn std::error::Error>> {
    use dc_doc::{SketchData, SketchPlane};
    use dc_solver::{CircleVar, Constraint2D, PointVar, SketchPrimitive2D, SolveStatus};

    let mut sk = SketchData {
        plane: SketchPlane::PlanarFace {
            target: target_face,
            origin_mm: Point3::new(0.0, 0.0, face_z_mm)?,
            normal: [0.0, 0.0, 1.0],
        },
        points: vec![PointVar {
            id: 1,
            x: cx_mm,
            y: cy_mm,
            fixed: true,
        }],
        circles: vec![CircleVar {
            id: 1,
            center: 1,
            radius_mm: radius_mm * 0.8,
            fixed_radius: false,
        }],
        entities: vec![SketchPrimitive2D::Circle {
            id: 1,
            center: 1,
            circle_var: 1,
            radius_mm: radius_mm * 0.8,
        }],
        constraints: vec![Constraint2D::Radius {
            id: 1,
            circle: 1,
            radius_mm,
        }],
        last_status: None,
        closed_loops: vec![],
    };
    let rep = sk.solve_and_update()?;
    assert_eq!(rep.result.status, SolveStatus::FullyConstrained);
    assert_eq!(sk.closed_loops.len(), 1);
    assert!(sk.closed_loops[0].is_circle);
    Ok(sk)
}

#[test]
fn golden_parametric_chain_extrude_topface_sketch_cut_three_edits(
) -> Result<(), Box<dyn std::error::Error>> {
    use dc_doc::{ExtrudeOp, TopoRef};
    use dc_kernel_ffi::evaluate_dag_solids;

    let kernel = AnalyticalKernel::new();
    let mut dag = FeatureDag::new();

    // Unrelated primitive node to prove incremental DAG dirty-set isolation
    let untouched_id = FeatureNodeId::new();
    dag.add_node(
        untouched_id,
        "Untouched Sphere",
        DagNodeKind::SolidPrimitive {
            primitive: PrimitiveSpec::Sphere {
                radius_mm: 6.0,
                rings: 12,
                segments: 24,
            },
            origin_mm: Point3::new(-40.0, -40.0, 0.0)?,
            color: [160, 160, 160, 255],
        },
        vec![],
    )?;

    // 1. Constrained rectangular sketch (60 x 40 mm) on XY
    let sk1_id = FeatureNodeId::new();
    let h_mm = 12.0;
    let hole_cx = 25.0;
    let hole_cy = 20.0;
    let hole_r = 8.0;

    dag.add_node(
        sk1_id,
        "Base Rect Sketch",
        DagNodeKind::SketchFeature {
            sketch: build_constrained_rect_sketch(60.0, 40.0)?,
        },
        vec![],
    )?;

    // 2. Extrude Pad (H = 12 mm)
    let pad_id = FeatureNodeId::new();
    dag.add_node(
        pad_id,
        "Base Pad",
        DagNodeKind::ExtrudeFeature {
            sketch_node: sk1_id,
            loop_index: 0,
            depth_mm: h_mm,
            op: ExtrudeOp::Pad,
            target_solid: None,
            color: [110, 150, 200, 255],
        },
        vec![],
    )?;
    let _ = dag.recompute_dirty()?;

    let eval0 = evaluate_dag_solids(&dag, &kernel)?;
    let pad_solid = eval0.solids.get(&pad_id).ok_or("missing pad solid")?;
    let top_cap_ref = pad_solid
        .topo_refs
        .iter()
        .find(|r| r.kind == TopoKind::Face && r.role == TopoRole::TopCap)
        .ok_or("missing Pad TopCap TopoRef")?
        .clone();

    // 3. Constrained circle sketch (R = 8 mm at (25, 20)) mounted on Pad TopCap via TopoRef
    let sk2_id = FeatureNodeId::new();
    dag.add_node(
        sk2_id,
        "TopFace Hole Sketch",
        DagNodeKind::SketchFeature {
            sketch: build_constrained_circle_sketch_on_face(
                top_cap_ref,
                h_mm,
                hole_cx,
                hole_cy,
                hole_r,
            )?,
        },
        vec![],
    )?;

    // 4. Extrude Cut (through-hole, depth = 12 mm)
    let cut_id = FeatureNodeId::new();
    dag.add_node(
        cut_id,
        "Through Hole Cut",
        DagNodeKind::ExtrudeFeature {
            sketch_node: sk2_id,
            loop_index: 0,
            depth_mm: h_mm,
            op: ExtrudeOp::Cut,
            target_solid: Some(pad_id),
            color: [110, 150, 200, 255],
        },
        vec![],
    )?;
    let _ = dag.recompute_dirty()?;

    // Verify initial + 3x consecutive dimension edits on Sketch 1
    let states = [
        (60.0_f64, 40.0_f64, false),
        (80.0_f64, 50.0_f64, true),
        (100.0_f64, 60.0_f64, true),
        (55.0_f64, 42.0_f64, true),
    ];

    let bore_face_id = TopoRef::new(cut_id.0, TopoKind::Face, TopoRole::SideFace, 0).gpu_face_id();

    for (w, d, is_edit) in states {
        if is_edit {
            let updated_sk = build_constrained_rect_sketch(w, d)?;
            dag.update_sketch(sk1_id, updated_sk)?;
            let dirty_recomputed = dag.recompute_dirty()?;
            assert!(dirty_recomputed.contains(&sk1_id));
            assert!(dirty_recomputed.contains(&pad_id));
            assert!(dirty_recomputed.contains(&sk2_id));
            assert!(dirty_recomputed.contains(&cut_id));
            assert!(
                !dirty_recomputed.contains(&untouched_id),
                "unrelated node must not recompute"
            );
        }

        let eval = evaluate_dag_solids(&dag, &kernel)?;
        assert!(
            eval.consumed.contains(&pad_id),
            "base pad must be consumed by cut"
        );
        assert_eq!(eval.active_bodies.len(), 2);

        let cut_solid = eval
            .active_bodies
            .iter()
            .find(|s| s.feature_id == cut_id)
            .ok_or("missing active cut solid")?;
        let mesh = kernel.tessellate(cut_solid, 0.1)?;
        let report = verify_manifold(&mesh);
        assert!(
            report.is_manifold,
            "cut solid ({w}x{d}) must be watertight 2-manifold: {report:?}"
        );
        assert_eq!(report.unmatched_half_edges, 0);
        // Through-hole creates a genus-1 body: V - E + F = 2 - 2*1 = 0.
        assert_eq!(report.euler_characteristic, 0);

        let (vol, area, bb_min, bb_max) = compute_mesh_properties(&mesh);
        let expected_vol = w * d * h_mm - PI * hole_r * hole_r * h_mm;
        let expected_area = 2.0 * (w * d + w * h_mm + d * h_mm) - 2.0 * PI * hole_r * hole_r
            + 2.0 * PI * hole_r * h_mm;
        assert!(
            rel_err(vol, expected_vol) < 0.004,
            "({w}x{d}) vol={vol} vs expected={expected_vol}"
        );
        assert!(
            rel_err(area, expected_area) < 0.004,
            "({w}x{d}) area={area} vs expected={expected_area}"
        );
        assert!((bb_min.x - 0.0).abs() < 1e-5 && (bb_max.x - w).abs() < 1e-5);
        assert!((bb_min.y - 0.0).abs() < 1e-5 && (bb_max.y - d).abs() < 1e-5);
        assert!((bb_min.z - 0.0).abs() < 1e-5 && (bb_max.z - h_mm).abs() < 1e-5);

        // Verify cylindrical bore vertices remain centered at (25, 20) with R = 8 across all edits!
        let chord_min_r = hole_r * (PI / 96.0).cos() - 1e-4;
        let mut top_corner_pts: Vec<(f64, f64)> = Vec::new();
        let mut bot_ring_count = 0usize;
        for vi in 0..mesh.vertex_count() {
            if mesh.face_ids[vi] == bore_face_id {
                let x = mesh.positions_f64[vi * 3];
                let y = mesh.positions_f64[vi * 3 + 1];
                let z = mesh.positions_f64[vi * 3 + 2];
                if (z - h_mm).abs() < 1e-4 {
                    let r_actual = (x - hole_cx).hypot(y - hole_cy);
                    assert!(
                        r_actual >= chord_min_r && r_actual <= hole_r + 1e-4,
                        "bore radius outside 96-gon chord envelope: {r_actual} vs {hole_r}"
                    );
                    if (r_actual - hole_r).abs() < 1e-4 {
                        top_corner_pts.push((x, y));
                    }
                } else if z.abs() < 1e-4 {
                    bot_ring_count += 1;
                }
            }
        }
        assert!(
            top_corner_pts.len() >= 96 && bot_ring_count >= 96,
            "bore must pierce both top and bottom faces with all 96 ring corners"
        );
        // Deduplicate corner positions before computing ring centroid so split-quad corners don't skew weight
        top_corner_pts.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        top_corner_pts.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1e-4);
        let mean_x =
            top_corner_pts.iter().map(|p| p.0).sum::<f64>() / (top_corner_pts.len() as f64);
        let mean_y =
            top_corner_pts.iter().map(|p| p.1).sum::<f64>() / (top_corner_pts.len() as f64);
        assert!(
            (mean_x - hole_cx).hypot(mean_y - hole_cy) < 1e-4,
            "hole center drifted to ({mean_x}, {mean_y})"
        );
    }

    assert_eq!(
        dag.nodes.get(&untouched_id).ok_or("missing")?.eval_count,
        1,
        "untouched sphere must have eval_count == 1 after 3 edits"
    );
    Ok(())
}

#[test]
fn golden_revolve_full_torus_ring_and_partial_sector() -> Result<(), Box<dyn std::error::Error>> {
    use dc_doc::{RevolveAxis, SketchData, SketchPlane};
    use dc_kernel_ffi::evaluate_dag_solids;
    use dc_solver::{PointVar, SketchPrimitive2D};

    let kernel = AnalyticalKernel::new();
    // Rectangle [15, 25] x [0, 12] (width=10, height=12, centroid radius Rc=20) revolved around SketchY
    let mut sk = SketchData {
        plane: SketchPlane::Xy,
        points: vec![
            PointVar {
                id: 1,
                x: 15.0,
                y: 0.0,
                fixed: true,
            },
            PointVar {
                id: 2,
                x: 25.0,
                y: 0.0,
                fixed: true,
            },
            PointVar {
                id: 3,
                x: 25.0,
                y: 12.0,
                fixed: true,
            },
            PointVar {
                id: 4,
                x: 15.0,
                y: 12.0,
                fixed: true,
            },
        ],
        circles: vec![],
        entities: vec![
            SketchPrimitive2D::Line { id: 1, a: 1, b: 2 },
            SketchPrimitive2D::Line { id: 2, a: 2, b: 3 },
            SketchPrimitive2D::Line { id: 3, a: 3, b: 4 },
            SketchPrimitive2D::Line { id: 4, a: 4, b: 1 },
        ],
        constraints: vec![],
        last_status: None,
        closed_loops: vec![],
    };
    let _ = sk.solve_and_update()?;

    // 1. Full 360-degree revolve (genus-1 ring, Euler = 0)
    let mut dag_full = FeatureDag::new();
    let sk_id = FeatureNodeId::new();
    let rev_id = FeatureNodeId::new();
    dag_full.add_node(
        sk_id,
        "Ring Profile",
        DagNodeKind::SketchFeature { sketch: sk.clone() },
        vec![],
    )?;
    dag_full.add_node(
        rev_id,
        "Full Revolve",
        DagNodeKind::RevolveFeature {
            sketch_node: sk_id,
            loop_index: 0,
            axis: RevolveAxis::SketchY,
            angle_rad: 2.0 * PI,
            color: [120, 160, 210, 255],
        },
        vec![],
    )?;
    let eval_full = evaluate_dag_solids(&dag_full, &kernel)?;
    let full_solid = &eval_full.active_bodies[0];
    let full_mesh = kernel.tessellate(full_solid, 0.1)?;
    let full_rep = verify_manifold(&full_mesh);
    assert!(full_rep.is_manifold, "full revolve manifold: {full_rep:?}");
    assert_eq!(full_rep.unmatched_half_edges, 0);
    assert_eq!(full_rep.euler_characteristic, 0);
    let full_props = kernel.mass_properties(full_solid)?;
    // Exact cylindrical shell volume = pi * (25^2 - 15^2) * 12 = 4800 * pi
    assert!(rel_err(full_props.volume_mm3, 4800.0 * PI) < 0.01);

    // 2. Partial 180-degree revolve (genus-0 capped sector, Euler = 2)
    let mut dag_half = FeatureDag::new();
    dag_half.add_node(
        sk_id,
        "Ring Profile",
        DagNodeKind::SketchFeature { sketch: sk },
        vec![],
    )?;
    dag_half.add_node(
        rev_id,
        "Half Revolve",
        DagNodeKind::RevolveFeature {
            sketch_node: sk_id,
            loop_index: 0,
            axis: RevolveAxis::SketchY,
            angle_rad: PI,
            color: [120, 160, 210, 255],
        },
        vec![],
    )?;
    let eval_half = evaluate_dag_solids(&dag_half, &kernel)?;
    let half_solid = &eval_half.active_bodies[0];
    let half_mesh = kernel.tessellate(half_solid, 0.1)?;
    let half_rep = verify_manifold(&half_mesh);
    assert!(half_rep.is_manifold, "half revolve manifold: {half_rep:?}");
    assert_eq!(half_rep.unmatched_half_edges, 0);
    assert_eq!(half_rep.euler_characteristic, 2);
    let half_props = kernel.mass_properties(half_solid)?;
    assert!(rel_err(half_props.volume_mm3, 2400.0 * PI) < 0.01);
    Ok(())
}

#[test]
fn golden_boolean_union_subtract_intersect_watertight() -> Result<(), Box<dyn std::error::Error>> {
    use dc_doc::BooleanKind;

    let kernel = AnalyticalKernel::new();
    let spec = PrimitiveSpec::Box {
        width_mm: 20.0,
        depth_mm: 20.0,
        height_mm: 20.0,
    };
    let base = kernel.make_primitive(
        FeatureNodeId::new(),
        &spec,
        Point3::new(0.0, 0.0, 0.0)?,
        [100, 150, 210, 255],
        None,
    )?;
    let tool = kernel.make_primitive(
        FeatureNodeId::new(),
        &spec,
        Point3::new(10.0, 0.0, 0.0)?,
        [200, 120, 100, 255],
        None,
    )?;

    for (kind, exp_vol, exp_area) in [
        (BooleanKind::Union, 12_000.0, 3_200.0),
        (BooleanKind::Subtract, 4_000.0, 1_600.0),
        (BooleanKind::Intersect, 4_000.0, 1_600.0),
    ] {
        let res = kernel.boolean_op(
            FeatureNodeId::new(),
            kind,
            &base,
            &tool,
            [120, 170, 220, 255],
        )?;
        let mesh = kernel.tessellate(&res, 0.1)?;
        let rep = verify_manifold(&mesh);
        assert!(rep.is_manifold, "{kind:?} must be 2-manifold: {rep:?}");
        assert_eq!(rep.unmatched_half_edges, 0);
        assert_eq!(rep.euler_characteristic, 2);
        let (vol, area, _, _) = compute_mesh_properties(&mesh);
        assert!(
            rel_err(vol, exp_vol) < 1e-6,
            "{kind:?} vol={vol} vs {exp_vol}"
        );
        assert!(
            rel_err(area, exp_area) < 1e-6,
            "{kind:?} area={area} vs {exp_area}"
        );
    }
    Ok(())
}

#[test]
fn golden_fillet_and_chamfer_topo_ref_and_manifold() -> Result<(), Box<dyn std::error::Error>> {
    use dc_doc::EdgeModifySpec;

    let kernel = AnalyticalKernel::new();
    // 30 x 20 x 15 block (volume = 9000); pick a top 20 mm edge (along Y, where x_len == 0 && y_len == 20)
    let base_id = FeatureNodeId::new();
    let base = kernel.make_primitive(
        base_id,
        &PrimitiveSpec::Box {
            width_mm: 30.0,
            depth_mm: 20.0,
            height_mm: 15.0,
        },
        Point3::new(0.0, 0.0, 0.0)?,
        [110, 150, 210, 255],
        None,
    )?;
    let target_edge = base
        .sharp_edges
        .iter()
        .find(|e| {
            let len = ((e.p1[0] - e.p0[0]).powi(2)
                + (e.p1[1] - e.p0[1]).powi(2)
                + (e.p1[2] - e.p0[2]).powi(2))
            .sqrt();
            (len - 20.0).abs() < 1e-5 && (e.p0[2] - 15.0).abs() < 1e-5
        })
        .ok_or("missing top 20mm edge")?
        .topo_ref
        .clone();
    let top_cap_ref = base
        .topo_refs
        .iter()
        .find(|r| r.kind == TopoKind::Face && r.role == TopoRole::TopCap)
        .ok_or("missing TopCap")?
        .clone();

    // 1. Symmetric Chamfer d = 3 mm along 20 mm edge -> removes 0.5 * 3 * 3 * 20 = 90 mm^3 -> 8910 mm^3
    let chamfered = kernel.modify_edges(
        FeatureNodeId::new(),
        &base,
        std::slice::from_ref(&target_edge),
        &EdgeModifySpec::Chamfer { distance_mm: 3.0 },
        [110, 150, 210, 255],
    )?;
    let ch_mesh = kernel.tessellate(&chamfered, 0.1)?;
    let ch_rep = verify_manifold(&ch_mesh);
    assert!(ch_rep.is_manifold, "chamfer manifold: {ch_rep:?}");
    assert_eq!(ch_rep.unmatched_half_edges, 0);
    assert_eq!(ch_rep.euler_characteristic, 2);
    let (ch_vol, _, _, _) = compute_mesh_properties(&ch_mesh);
    assert!(
        rel_err(ch_vol, 8910.0) < 1e-6,
        "chamfer vol={ch_vol} vs 8910"
    );
    assert!(
        chamfered
            .history
            .resolve(&top_cap_ref, &chamfered.topo_refs)
            .is_some(),
        "TopCap TopoRef must survive Chamfer via HistoryMapping"
    );
    assert!(
        chamfered
            .history
            .resolve(&target_edge, &chamfered.topo_refs)
            .is_some(),
        "Chamfered edge must resolve to Generated bevel face TopoRef"
    );

    // 2. Fillet R = 4 mm (16 segments) along 20 mm edge -> 9000 - (1 - pi/4) * 16 * 20
    let filleted = kernel.modify_edges(
        FeatureNodeId::new(),
        &base,
        std::slice::from_ref(&target_edge),
        &EdgeModifySpec::Fillet {
            radius_mm: 4.0,
            segments: 16,
        },
        [110, 150, 210, 255],
    )?;
    let fi_mesh = kernel.tessellate(&filleted, 0.1)?;
    let fi_rep = verify_manifold(&fi_mesh);
    assert!(fi_rep.is_manifold, "fillet manifold: {fi_rep:?}");
    assert_eq!(fi_rep.unmatched_half_edges, 0);
    assert_eq!(fi_rep.euler_characteristic, 2);
    let (fi_vol, _, _, _) = compute_mesh_properties(&fi_mesh);
    let exp_fillet_vol = 9000.0 - (1.0 - PI / 4.0) * 16.0 * 20.0;
    assert!(
        rel_err(fi_vol, exp_fillet_vol) < 0.001,
        "fillet vol={fi_vol} vs {exp_fillet_vol}"
    );
    assert!(
        filleted
            .history
            .resolve(&target_edge, &filleted.topo_refs)
            .is_some(),
        "Filleted edge must resolve to Generated fillet face TopoRef"
    );
    Ok(())
}

#[cfg(feature = "occt")]
#[test]
fn occt_real_parametric_chain_boolean_fillet_chamfer() -> Result<(), Box<dyn std::error::Error>> {
    use dc_doc::{BooleanKind, EdgeModifySpec, ExtrudeOp};
    use dc_kernel_ffi::evaluate_dag_solids;
    use dc_kernel_ffi::ffi::OcctKernel;

    assert!(
        OcctKernel::is_runtime_available(),
        "OpenCASCADE runtime must be active when compiled with --features occt"
    );
    let kernel = OcctKernel::new();

    // 1. Parametric chain (Rect Sketch -> Extrude Pad -> TopFace Circle Sketch -> Extrude Cut -> 3x Edits)
    let mut dag = FeatureDag::new();
    let sk1_id = FeatureNodeId::new();
    let pad_id = FeatureNodeId::new();
    let sk2_id = FeatureNodeId::new();
    let cut_id = FeatureNodeId::new();
    let h_mm = 12.0;
    let hole_r = 8.0;

    dag.add_node(
        sk1_id,
        "OCCT Base Sketch",
        DagNodeKind::SketchFeature {
            sketch: build_constrained_rect_sketch(60.0, 40.0)?,
        },
        vec![],
    )?;
    dag.add_node(
        pad_id,
        "OCCT Pad",
        DagNodeKind::ExtrudeFeature {
            sketch_node: sk1_id,
            loop_index: 0,
            depth_mm: h_mm,
            op: ExtrudeOp::Pad,
            target_solid: None,
            color: [110, 150, 200, 255],
        },
        vec![],
    )?;
    let eval0 = evaluate_dag_solids(&dag, &kernel)?;
    let top_ref = eval0.solids[&pad_id]
        .topo_refs
        .iter()
        .find(|r| r.kind == TopoKind::Face && r.role == TopoRole::TopCap)
        .ok_or("missing OCCT TopCap")?
        .clone();

    dag.add_node(
        sk2_id,
        "OCCT Hole Sketch",
        DagNodeKind::SketchFeature {
            sketch: build_constrained_circle_sketch_on_face(top_ref, h_mm, 25.0, 20.0, hole_r)?,
        },
        vec![],
    )?;
    dag.add_node(
        cut_id,
        "OCCT Cut",
        DagNodeKind::ExtrudeFeature {
            sketch_node: sk2_id,
            loop_index: 0,
            depth_mm: h_mm,
            op: ExtrudeOp::Cut,
            target_solid: Some(pad_id),
            color: [110, 150, 200, 255],
        },
        vec![],
    )?;

    for (w, d) in [(60.0, 40.0), (80.0, 50.0), (100.0, 60.0), (55.0, 42.0)] {
        dag.update_sketch(sk1_id, build_constrained_rect_sketch(w, d)?)?;
        let _ = dag.recompute_dirty()?;
        let eval = evaluate_dag_solids(&dag, &kernel)?;
        let body = &eval.active_bodies[0];
        let props = kernel.mass_properties(body)?;
        assert!(props.is_manifold, "OCCT BRepCheck_Analyzer must pass");
        let exp_vol = w * d * h_mm - PI * hole_r * hole_r * h_mm;
        let exp_area = 2.0 * (w * d + w * h_mm + d * h_mm) - 2.0 * PI * hole_r * hole_r
            + 2.0 * PI * hole_r * h_mm;
        assert!(
            rel_err(props.volume_mm3, exp_vol) < 1e-6,
            "OCCT exact B-Rep vol={} vs {exp_vol}",
            props.volume_mm3
        );
        assert!(
            rel_err(props.surface_area_mm2, exp_area) < 1e-6,
            "OCCT exact B-Rep area={} vs {exp_area}",
            props.surface_area_mm2
        );
        let mesh = kernel.tessellate(body, 0.2)?;
        assert!(mesh.triangle_count() > 20);
    }

    // 2. Real OCCT Boolean Union / Subtract / Intersect
    let b_spec = PrimitiveSpec::Box {
        width_mm: 20.0,
        depth_mm: 20.0,
        height_mm: 20.0,
    };
    let b1 = kernel.make_primitive(
        FeatureNodeId::new(),
        &b_spec,
        Point3::new(0.0, 0.0, 0.0)?,
        [100, 140, 200, 255],
        None,
    )?;
    let b2 = kernel.make_primitive(
        FeatureNodeId::new(),
        &b_spec,
        Point3::new(10.0, 0.0, 0.0)?,
        [200, 120, 100, 255],
        None,
    )?;
    for (k, ev) in [
        (BooleanKind::Union, 12_000.0),
        (BooleanKind::Subtract, 4_000.0),
        (BooleanKind::Intersect, 4_000.0),
    ] {
        let r = kernel.boolean_op(FeatureNodeId::new(), k, &b1, &b2, [120, 160, 210, 255])?;
        let p = kernel.mass_properties(&r)?;
        assert!(p.is_manifold);
        assert!(rel_err(p.volume_mm3, ev) < 1e-6);
    }

    // 3. Real OCCT BRepFilletAPI_MakeChamfer & BRepFilletAPI_MakeFillet
    let blk = kernel.make_primitive(
        FeatureNodeId::new(),
        &PrimitiveSpec::Box {
            width_mm: 30.0,
            depth_mm: 20.0,
            height_mm: 15.0,
        },
        Point3::new(0.0, 0.0, 0.0)?,
        [110, 150, 210, 255],
        None,
    )?;
    let edge_20 = blk
        .sharp_edges
        .iter()
        .find(|e| {
            let len = ((e.p1[0] - e.p0[0]).powi(2)
                + (e.p1[1] - e.p0[1]).powi(2)
                + (e.p1[2] - e.p0[2]).powi(2))
            .sqrt();
            (len - 20.0).abs() < 1e-5 && (e.p0[2] - 15.0).abs() < 1e-5
        })
        .ok_or("missing 20mm edge")?
        .topo_ref
        .clone();

    let ch = kernel.modify_edges(
        FeatureNodeId::new(),
        &blk,
        std::slice::from_ref(&edge_20),
        &EdgeModifySpec::Chamfer { distance_mm: 3.0 },
        [110, 150, 210, 255],
    )?;
    let ch_p = kernel.mass_properties(&ch)?;
    assert!(ch_p.is_manifold);
    assert!(rel_err(ch_p.volume_mm3, 8910.0) < 1e-6);

    let fi = kernel.modify_edges(
        FeatureNodeId::new(),
        &blk,
        std::slice::from_ref(&edge_20),
        &EdgeModifySpec::Fillet {
            radius_mm: 4.0,
            segments: 12,
        },
        [110, 150, 210, 255],
    )?;
    let fi_p = kernel.mass_properties(&fi)?;
    assert!(fi_p.is_manifold);
    let exp_fi = 9000.0 - (1.0 - PI / 4.0) * 16.0 * 20.0;
    assert!(rel_err(fi_p.volume_mm3, exp_fi) < 1e-5);
    Ok(())
}

#[test]
fn dag_suppress_and_rollback_preserve_manifold_bodies() -> Result<(), Box<dyn std::error::Error>> {
    use dc_doc::{EdgeModifySpec, ExtrudeOp, TopoRef};
    use dc_kernel_ffi::evaluate_dag_solids;

    let kernel = AnalyticalKernel;
    let mut dag = FeatureDag::new();

    let sk_base_id = FeatureNodeId::new();
    let pad_id = FeatureNodeId::new();
    let sk_hole_id = FeatureNodeId::new();
    let cut_id = FeatureNodeId::new();
    let chamfer_id = FeatureNodeId::new();

    dag.add_node(
        sk_base_id,
        "Base Sketch",
        DagNodeKind::SketchFeature {
            sketch: build_constrained_rect_sketch(50.0, 40.0)?,
        },
        vec![],
    )?;
    dag.add_node(
        pad_id,
        "Pad 15mm",
        DagNodeKind::ExtrudeFeature {
            sketch_node: sk_base_id,
            loop_index: 0,
            depth_mm: 15.0,
            op: ExtrudeOp::Pad,
            target_solid: None,
            color: [100, 150, 210, 255],
        },
        vec![],
    )?;
    let top_ref = TopoRef::new(pad_id.0, TopoKind::Face, TopoRole::TopCap, 1);
    dag.add_node(
        sk_hole_id,
        "Hole Sketch",
        DagNodeKind::SketchFeature {
            sketch: build_constrained_circle_sketch_on_face(top_ref, 15.0, 25.0, 20.0, 6.0)?,
        },
        vec![],
    )?;
    dag.add_node(
        cut_id,
        "Cut Hole",
        DagNodeKind::ExtrudeFeature {
            sketch_node: sk_hole_id,
            loop_index: 0,
            depth_mm: 20.0,
            op: ExtrudeOp::Cut,
            target_solid: Some(pad_id),
            color: [100, 150, 210, 255],
        },
        vec![],
    )?;
    dag.add_node(
        chamfer_id,
        "Chamfer Edge",
        DagNodeKind::EdgeModifyFeature {
            target_solid: cut_id,
            target_edges: vec![TopoRef::new(
                pad_id.0,
                TopoKind::Edge,
                TopoRole::CornerEdge,
                0,
            )],
            spec: EdgeModifySpec::Chamfer { distance_mm: 2.0 },
            color: [100, 150, 210, 255],
        },
        vec![],
    )?;

    // Full stack: 50*40*15 = 30000 minus hole minus chamfer
    let full = evaluate_dag_solids(&dag, &kernel)?;
    assert_eq!(full.active_bodies.len(), 1);
    let full_props = kernel.mass_properties(&full.active_bodies[0])?;
    assert!(full_props.is_manifold);
    assert!(full_props.volume_mm3 < 28_500.0);

    // Suppress Cut Hole ONLY: Chamfer automatically passes through to uncut Pad 15mm!
    dag.set_suppressed(cut_id, true)?;
    let sup = evaluate_dag_solids(&dag, &kernel)?;
    assert_eq!(sup.active_bodies.len(), 1);
    let sup_props = kernel.mass_properties(&sup.active_bodies[0])?;
    assert!(sup_props.is_manifold);
    assert!(sup_props.volume_mm3 > 29_800.0 && sup_props.volume_mm3 < 30_000.0);

    // Unsuppress Cut Hole, then Rollback Bar to index 2 (only Base Sketch + Pad 15mm active!)
    dag.set_suppressed(cut_id, false)?;
    dag.set_rollback(Some(2));
    let rb = evaluate_dag_solids(&dag, &kernel)?;
    assert_eq!(rb.active_bodies.len(), 1);
    let rb_props = kernel.mass_properties(&rb.active_bodies[0])?;
    assert!(rb_props.is_manifold);
    assert!(rel_err(rb_props.volume_mm3, 30_000.0) < 1e-9);

    Ok(())
}
