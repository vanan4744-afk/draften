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
