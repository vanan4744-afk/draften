//! Floating origin (Relative-to-Eye) helper for kilometer/UTM-scale projects.
//!
//! Mandatory invariant (`AGENTS.md` §4.1): GPU rendering buffers convert world
//! `f64` coordinates to `f32` ONLY AFTER subtracting `origin_offset_mm`.

use crate::tolerance::FLOATING_ORIGIN_RECENTER_MM;
use crate::vec::{MathError, Point2, Point3};
use serde::{Deserialize, Serialize};

/// World-space offset (in millimeters, `f64`) subtracted before emitting GPU `f32` vertices.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct FloatingOrigin {
    pub offset_mm: Point3,
}

impl FloatingOrigin {
    /// Creates a new floating origin offset at `offset_mm`.
    pub fn new(offset_mm: Point3) -> Result<Self, MathError> {
        if !offset_mm.x.is_finite() {
            return Err(MathError::NonFiniteCoordinate(offset_mm.x));
        }
        if !offset_mm.y.is_finite() {
            return Err(MathError::NonFiniteCoordinate(offset_mm.y));
        }
        if !offset_mm.z.is_finite() {
            return Err(MathError::NonFiniteCoordinate(offset_mm.z));
        }
        Ok(Self { offset_mm })
    }

    /// Converts a world `f64` 3D point (mm) into camera/origin-relative `f32` GPU coordinates.
    #[inline]
    pub fn to_gpu_f32(&self, world_mm: Point3) -> [f32; 3] {
        [
            (world_mm.x - self.offset_mm.x) as f32,
            (world_mm.y - self.offset_mm.y) as f32,
            (world_mm.z - self.offset_mm.z) as f32,
        ]
    }

    /// Converts a world `f64` 2D point (mm) into origin-relative `f32` GPU coordinates.
    #[inline]
    pub fn to_gpu_f32_2d(&self, world_mm: Point2) -> [f32; 2] {
        [
            (world_mm.x - self.offset_mm.x) as f32,
            (world_mm.y - self.offset_mm.y) as f32,
        ]
    }

    /// Reconstructs a world `f64` 3D point (mm) from an origin-relative `f32` GPU coordinate.
    #[inline]
    pub fn from_gpu_f32(&self, local_gpu: [f32; 3]) -> Result<Point3, MathError> {
        Point3::new(
            self.offset_mm.x + f64::from(local_gpu[0]),
            self.offset_mm.y + f64::from(local_gpu[1]),
            self.offset_mm.z + f64::from(local_gpu[2]),
        )
    }

    /// Recenters the origin to `focus_world_mm` if the focus drifts beyond
    /// `FLOATING_ORIGIN_RECENTER_MM`. Returns `true` if recentered.
    pub fn recenter_if_needed(&mut self, focus_world_mm: Point3) -> Result<bool, MathError> {
        if !focus_world_mm.is_finite() {
            return Err(MathError::NonFiniteCoordinate(f64::NAN));
        }
        if self.offset_mm.distance_to(focus_world_mm) > FLOATING_ORIGIN_RECENTER_MM {
            self.offset_mm = focus_world_mm;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}
