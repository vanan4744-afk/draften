//! Draften core math crate (`f64` precision, floating origin, internal `mm` units,
//! and centralized geometric tolerances).

pub mod origin;
pub mod tolerance;
pub mod units;
pub mod vec;

pub use origin::FloatingOrigin;
pub use tolerance::{
    approx_eq, approx_eq_angle, approx_eq_tol, is_zero_linear, ANGULAR_EPS_RAD, AREA_EPS_MM2,
    FLOATING_ORIGIN_RECENTER_MM, LINEAR_EPS_MM, MERGE_TOL_MM, SKETCH_SOLVER_TOL,
};
pub use units::{DisplayUnit, UnitError};
pub use vec::{BBox2, MathError, Point2, Point3, Vec2, Vec3};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utm_coordinates_preserve_sub_mm_precision_with_floating_origin() -> Result<(), MathError> {
        // Real-world UTM Zone 48S example (Jakarta-ish), converted to millimeters.
        let easting_mm = 785_432.125 * 1_000.0;
        let northing_mm = 9_215_678.500 * 1_000.0;
        let elev_mm = 25.350 * 1_000.0;

        let site_base = Point3::new(easting_mm, northing_mm, elev_mm)?;
        let bolt_a = Point3::new(easting_mm + 12.345, northing_mm + 0.500, elev_mm)?;
        let bolt_b = Point3::new(easting_mm + 12.445, northing_mm + 0.500, elev_mm)?;

        // Without floating origin, direct f32 cast destroys 0.1 mm resolution!
        let direct_a = bolt_a.x as f32;
        let direct_b = bolt_b.x as f32;
        assert_eq!(
            direct_a, direct_b,
            "expected raw f32 to lose 0.1 mm precision at UTM scale"
        );

        // With floating origin, GPU f32 vertices keep full millimeter/sub-mm distinction.
        let mut origin = FloatingOrigin::default();
        assert!(origin.recenter_if_needed(site_base)?);

        let gpu_a = origin.to_gpu_f32(bolt_a);
        let gpu_b = origin.to_gpu_f32(bolt_b);
        let dx_gpu = (gpu_b[0] - gpu_a[0]) as f64;
        assert!(approx_eq_tol(dx_gpu, 0.100, 1e-4));

        // Round-trip back to world f64 stays within sub-micrometer precision.
        let back_a = origin.from_gpu_f32(gpu_a)?;
        assert!(approx_eq_tol(back_a.x, bolt_a.x, 1e-3));
        assert!(approx_eq_tol(back_a.y, bolt_a.y, 1e-3));
        Ok(())
    }

    #[test]
    fn unit_conversions_round_trip_losslessly() -> Result<(), UnitError> {
        let length_mm = 254.0;
        assert!(approx_eq(DisplayUnit::Mm.from_mm(length_mm)?, 254.0));
        assert!(approx_eq(DisplayUnit::Cm.from_mm(length_mm)?, 25.4));
        assert!(approx_eq(DisplayUnit::M.from_mm(length_mm)?, 0.254));
        assert!(approx_eq(DisplayUnit::In.from_mm(length_mm)?, 10.0));
        assert!(approx_eq(DisplayUnit::Ft.from_mm(304.8)?, 1.0));
        assert!(approx_eq(DisplayUnit::In.to_mm(10.0)?, 254.0));
        assert!(approx_eq(DisplayUnit::Ft.to_mm(2.0)?, 609.6));
        assert_eq!(DisplayUnit::In.format_mm(25.4, 2)?, "1.00 in");
        assert_eq!(DisplayUnit::parse_symbol("CM")?, DisplayUnit::Cm);
        assert!(DisplayUnit::parse_symbol("lightyear").is_err());
        Ok(())
    }

    #[test]
    fn non_finite_coordinates_are_rejected() {
        assert!(Point2::new(f64::NAN, 0.0).is_err());
        assert!(Point3::new(0.0, f64::INFINITY, 0.0).is_err());
        assert!(Vec2::new(0.0, 0.0).and_then(Vec2::normalized).is_err());
        assert!(DisplayUnit::Mm.to_mm(f64::NEG_INFINITY).is_err());
    }

    #[test]
    fn bbox_and_vector_math_work_accurately() -> Result<(), MathError> {
        let a = Point2::new(10.0, -5.0)?;
        let b = Point2::new(-2.0, 7.0)?;
        let bb = BBox2::from_points(a, b);
        assert!(approx_eq(bb.width(), 12.0));
        assert!(approx_eq(bb.height(), 12.0));
        assert!(bb.center().approx_eq(Point2::new(4.0, 1.0)?));

        let v1 = Vec3::new(1.0, 0.0, 0.0)?;
        let v2 = Vec3::new(0.0, 1.0, 0.0)?;
        assert!(approx_eq(v1.cross(v2).z, 1.0));
        assert!(approx_eq(v1.dot(v2), 0.0));
        Ok(())
    }
}
