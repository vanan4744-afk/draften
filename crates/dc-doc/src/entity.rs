//! Core entity and layer definitions for Draften documents (`f64`, internal `mm`).

use dc_math::{approx_eq, is_zero_linear, BBox2, Point2};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntityId(pub Uuid);

impl EntityId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for EntityId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LayerId(pub Uuid);

impl LayerId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for LayerId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const DARK_INK: Self = Self {
        r: 28,
        g: 28,
        b: 30,
        a: 255,
    };
}

impl Default for ColorRgba {
    fn default() -> Self {
        Self::DARK_INK
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    pub color: ColorRgba,
    pub visible: bool,
    pub locked: bool,
    pub lineweight_mm: f64,
}

impl Layer {
    pub fn default_layer(id: LayerId) -> Self {
        Self {
            id,
            name: "0".to_owned(),
            color: ColorRgba::DARK_INK,
            visible: true,
            locked: false,
            lineweight_mm: 0.25,
        }
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum GeometryError {
    #[error("coordinate must be finite")]
    NonFiniteCoordinate,
    #[error("line length must be greater than linear tolerance")]
    DegenerateLine,
    #[error("circle radius must be positive and greater than linear tolerance (got {0})")]
    InvalidRadius(f64),
}

/// Core 2D geometric entities stored in internal millimeters (`f64`).
/// Expanded in Stages 2–4 (polylines, arcs, splines, solids, meshes, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityKind {
    Line2D { start: Point2, end: Point2 },
    Circle2D { center: Point2, radius_mm: f64 },
}

impl EntityKind {
    pub fn validate(&self) -> Result<(), GeometryError> {
        match *self {
            Self::Line2D { start, end } => {
                if !start.is_finite() || !end.is_finite() {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if is_zero_linear(start.distance_to(end)) || start.approx_eq(end) {
                    return Err(GeometryError::DegenerateLine);
                }
                Ok(())
            }
            Self::Circle2D { center, radius_mm } => {
                if !center.is_finite() || !radius_mm.is_finite() {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if radius_mm <= 0.0 || approx_eq(radius_mm, 0.0) {
                    return Err(GeometryError::InvalidRadius(radius_mm));
                }
                Ok(())
            }
        }
    }

    pub fn bounding_box_2d(&self) -> BBox2 {
        match *self {
            Self::Line2D { start, end } => BBox2::from_points(start, end),
            Self::Circle2D { center, radius_mm } => BBox2 {
                min: Point2 {
                    x: center.x - radius_mm,
                    y: center.y - radius_mm,
                },
                max: Point2 {
                    x: center.x + radius_mm,
                    y: center.y + radius_mm,
                },
            },
        }
    }
}

/// Optional design rationale metadata (supports §8D "Jejak Alasan" forward-compatibly).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RationaleNote {
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_ref: Option<String>,
    #[serde(default)]
    pub warn_on_change: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub layer_id: LayerId,
    pub kind: EntityKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<RationaleNote>,
}
