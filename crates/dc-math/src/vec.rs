//! Core double-precision (`f64`) geometric primitives.

use crate::tolerance::{approx_eq, is_zero_linear};
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum MathError {
    #[error("coordinate must be finite (got {0})")]
    NonFiniteCoordinate(f64),
    #[error("degenerate zero-length vector")]
    ZeroLengthVector,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point2 {
    pub x: f64,
    pub y: f64,
}

impl Point2 {
    pub const ORIGIN: Self = Self { x: 0.0, y: 0.0 };

    pub fn new(x: f64, y: f64) -> Result<Self, MathError> {
        if !x.is_finite() {
            return Err(MathError::NonFiniteCoordinate(x));
        }
        if !y.is_finite() {
            return Err(MathError::NonFiniteCoordinate(y));
        }
        Ok(Self { x, y })
    }

    pub fn distance_to(self, other: Self) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }

    pub fn approx_eq(self, other: Self) -> bool {
        approx_eq(self.x, other.x) && approx_eq(self.y, other.y)
    }

    pub fn midpoint(self, other: Self) -> Self {
        Self {
            x: 0.5 * (self.x + other.x),
            y: 0.5 * (self.y + other.y),
        }
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn to_point3(self, z: f64) -> Result<Point3, MathError> {
        Point3::new(self.x, self.y, z)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Point3 {
    pub const ORIGIN: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn new(x: f64, y: f64, z: f64) -> Result<Self, MathError> {
        if !x.is_finite() {
            return Err(MathError::NonFiniteCoordinate(x));
        }
        if !y.is_finite() {
            return Err(MathError::NonFiniteCoordinate(y));
        }
        if !z.is_finite() {
            return Err(MathError::NonFiniteCoordinate(z));
        }
        Ok(Self { x, y, z })
    }

    pub fn distance_to(self, other: Self) -> f64 {
        let dx = other.x - self.x;
        let dy = other.y - self.y;
        let dz = other.z - self.z;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    pub fn approx_eq(self, other: Self) -> bool {
        approx_eq(self.x, other.x) && approx_eq(self.y, other.y) && approx_eq(self.z, other.z)
    }

    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub fn new(x: f64, y: f64) -> Result<Self, MathError> {
        if !x.is_finite() {
            return Err(MathError::NonFiniteCoordinate(x));
        }
        if !y.is_finite() {
            return Err(MathError::NonFiniteCoordinate(y));
        }
        Ok(Self { x, y })
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    pub fn normalized(self) -> Result<Self, MathError> {
        let len = self.length();
        if is_zero_linear(len) {
            return Err(MathError::ZeroLengthVector);
        }
        Ok(Self {
            x: self.x / len,
            y: self.y / len,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub fn new(x: f64, y: f64, z: f64) -> Result<Self, MathError> {
        if !x.is_finite() {
            return Err(MathError::NonFiniteCoordinate(x));
        }
        if !y.is_finite() {
            return Err(MathError::NonFiniteCoordinate(y));
        }
        if !z.is_finite() {
            return Err(MathError::NonFiniteCoordinate(z));
        }
        Ok(Self { x, y, z })
    }

    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub fn normalized(self) -> Result<Self, MathError> {
        let len = self.length();
        if is_zero_linear(len) {
            return Err(MathError::ZeroLengthVector);
        }
        Ok(Self {
            x: self.x / len,
            y: self.y / len,
            z: self.z / len,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox2 {
    pub min: Point2,
    pub max: Point2,
}

impl BBox2 {
    pub fn from_points(a: Point2, b: Point2) -> Self {
        Self {
            min: Point2 {
                x: a.x.min(b.x),
                y: a.y.min(b.y),
            },
            max: Point2 {
                x: a.x.max(b.x),
                y: a.y.max(b.y),
            },
        }
    }

    pub fn expand(&mut self, p: Point2) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: Point2 {
                x: self.min.x.min(other.min.x),
                y: self.min.y.min(other.min.y),
            },
            max: Point2 {
                x: self.max.x.max(other.max.x),
                y: self.max.y.max(other.max.y),
            },
        }
    }

    pub fn width(self) -> f64 {
        self.max.x - self.min.x
    }

    pub fn height(self) -> f64 {
        self.max.y - self.min.y
    }

    pub fn center(self) -> Point2 {
        self.min.midpoint(self.max)
    }
}
