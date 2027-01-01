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
    #[error("circle or arc radius must be positive and greater than linear tolerance (got {0})")]
    InvalidRadius(f64),
    #[error("ellipse semi-axes must be positive and greater than linear tolerance")]
    InvalidEllipseAxes,
    #[error("polyline requires at least 2 distinct points")]
    InvalidPolyline,
    #[error("polygon requires at least 3 sides (got {0})")]
    InvalidPolygonSides(u32),
    #[error("spline requires at least 2 control points")]
    InvalidSpline,
    #[error("degenerate mirror axis")]
    DegenerateMirrorAxis,
    #[error("scale factor must be finite and non-zero (got {0})")]
    InvalidScaleFactor(f64),
}

/// Core 2D geometric entities stored in internal millimeters (`f64`).
/// Expanded in Stages 3–4 (3D solids, surfaces, meshes, sheet metal).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EntityKind {
    Line2D {
        start: Point2,
        end: Point2,
    },
    Circle2D {
        center: Point2,
        radius_mm: f64,
    },
    Polyline2D {
        points: Vec<Point2>,
        #[serde(default)]
        closed: bool,
    },
    Arc2D {
        center: Point2,
        radius_mm: f64,
        start_angle_rad: f64,
        end_angle_rad: f64,
    },
    Ellipse2D {
        center: Point2,
        rx_mm: f64,
        ry_mm: f64,
        #[serde(default)]
        rotation_rad: f64,
    },
    Polygon2D {
        center: Point2,
        radius_mm: f64,
        sides: u32,
        #[serde(default)]
        rotation_rad: f64,
    },
    Spline2D {
        control_points: Vec<Point2>,
        #[serde(default)]
        closed: bool,
    },
}

impl EntityKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Line2D { .. } => "line_2d",
            Self::Circle2D { .. } => "circle_2d",
            Self::Polyline2D { .. } => "polyline_2d",
            Self::Arc2D { .. } => "arc_2d",
            Self::Ellipse2D { .. } => "ellipse_2d",
            Self::Polygon2D { .. } => "polygon_2d",
            Self::Spline2D { .. } => "spline_2d",
        }
    }

    pub fn validate(&self) -> Result<(), GeometryError> {
        match self {
            Self::Line2D { start, end } => {
                if !start.is_finite() || !end.is_finite() {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if is_zero_linear(start.distance_to(*end)) || start.approx_eq(*end) {
                    return Err(GeometryError::DegenerateLine);
                }
                Ok(())
            }
            Self::Circle2D { center, radius_mm } => {
                if !center.is_finite() || !radius_mm.is_finite() {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if *radius_mm <= 0.0 || approx_eq(*radius_mm, 0.0) {
                    return Err(GeometryError::InvalidRadius(*radius_mm));
                }
                Ok(())
            }
            Self::Polyline2D { points, .. } => {
                if points.len() < 2 {
                    return Err(GeometryError::InvalidPolyline);
                }
                if points.iter().any(|p| !p.is_finite()) {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                let has_span = points
                    .windows(2)
                    .any(|w| !is_zero_linear(w[0].distance_to(w[1])));
                if !has_span {
                    return Err(GeometryError::InvalidPolyline);
                }
                Ok(())
            }
            Self::Arc2D {
                center,
                radius_mm,
                start_angle_rad,
                end_angle_rad,
            } => {
                if !center.is_finite()
                    || !radius_mm.is_finite()
                    || !start_angle_rad.is_finite()
                    || !end_angle_rad.is_finite()
                {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if *radius_mm <= 0.0 || approx_eq(*radius_mm, 0.0) {
                    return Err(GeometryError::InvalidRadius(*radius_mm));
                }
                Ok(())
            }
            Self::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => {
                if !center.is_finite()
                    || !rx_mm.is_finite()
                    || !ry_mm.is_finite()
                    || !rotation_rad.is_finite()
                {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if *rx_mm <= 0.0
                    || *ry_mm <= 0.0
                    || approx_eq(*rx_mm, 0.0)
                    || approx_eq(*ry_mm, 0.0)
                {
                    return Err(GeometryError::InvalidEllipseAxes);
                }
                Ok(())
            }
            Self::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => {
                if !center.is_finite() || !radius_mm.is_finite() || !rotation_rad.is_finite() {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                if *sides < 3 {
                    return Err(GeometryError::InvalidPolygonSides(*sides));
                }
                if *radius_mm <= 0.0 || approx_eq(*radius_mm, 0.0) {
                    return Err(GeometryError::InvalidRadius(*radius_mm));
                }
                Ok(())
            }
            Self::Spline2D { control_points, .. } => {
                if control_points.len() < 2 {
                    return Err(GeometryError::InvalidSpline);
                }
                if control_points.iter().any(|p| !p.is_finite()) {
                    return Err(GeometryError::NonFiniteCoordinate);
                }
                Ok(())
            }
        }
    }

    pub fn bounding_box_2d(&self) -> BBox2 {
        match self {
            Self::Line2D { start, end } => BBox2::from_points(*start, *end),
            Self::Circle2D { center, radius_mm }
            | Self::Arc2D {
                center, radius_mm, ..
            } => BBox2 {
                min: Point2 {
                    x: center.x - radius_mm,
                    y: center.y - radius_mm,
                },
                max: Point2 {
                    x: center.x + radius_mm,
                    y: center.y + radius_mm,
                },
            },
            Self::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                ..
            } => {
                let r = rx_mm.max(*ry_mm);
                BBox2 {
                    min: Point2 {
                        x: center.x - r,
                        y: center.y - r,
                    },
                    max: Point2 {
                        x: center.x + r,
                        y: center.y + r,
                    },
                }
            }
            Self::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => {
                let verts =
                    dc_math::regular_polygon_vertices(*center, *radius_mm, *sides, *rotation_rad);
                let mut bb = BBox2::from_points(verts[0], verts[0]);
                for v in verts.iter().skip(1) {
                    bb.expand(*v);
                }
                bb
            }
            Self::Polyline2D { points, .. }
            | Self::Spline2D {
                control_points: points,
                ..
            } => {
                let first = points.first().copied().unwrap_or(Point2::ORIGIN);
                let mut bb = BBox2::from_points(first, first);
                for p in points.iter().skip(1) {
                    bb.expand(*p);
                }
                bb
            }
        }
    }

    /// Translate entity by `(dx_mm, dy_mm)`.
    pub fn translated(&self, dx_mm: f64, dy_mm: f64) -> Result<Self, GeometryError> {
        if !dx_mm.is_finite() || !dy_mm.is_finite() {
            return Err(GeometryError::NonFiniteCoordinate);
        }
        let next = match self {
            Self::Line2D { start, end } => Self::Line2D {
                start: dc_math::translate_point(*start, dx_mm, dy_mm),
                end: dc_math::translate_point(*end, dx_mm, dy_mm),
            },
            Self::Circle2D { center, radius_mm } => Self::Circle2D {
                center: dc_math::translate_point(*center, dx_mm, dy_mm),
                radius_mm: *radius_mm,
            },
            Self::Polyline2D { points, closed } => Self::Polyline2D {
                points: points
                    .iter()
                    .map(|p| dc_math::translate_point(*p, dx_mm, dy_mm))
                    .collect(),
                closed: *closed,
            },
            Self::Arc2D {
                center,
                radius_mm,
                start_angle_rad,
                end_angle_rad,
            } => Self::Arc2D {
                center: dc_math::translate_point(*center, dx_mm, dy_mm),
                radius_mm: *radius_mm,
                start_angle_rad: *start_angle_rad,
                end_angle_rad: *end_angle_rad,
            },
            Self::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => Self::Ellipse2D {
                center: dc_math::translate_point(*center, dx_mm, dy_mm),
                rx_mm: *rx_mm,
                ry_mm: *ry_mm,
                rotation_rad: *rotation_rad,
            },
            Self::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => Self::Polygon2D {
                center: dc_math::translate_point(*center, dx_mm, dy_mm),
                radius_mm: *radius_mm,
                sides: *sides,
                rotation_rad: *rotation_rad,
            },
            Self::Spline2D {
                control_points,
                closed,
            } => Self::Spline2D {
                control_points: control_points
                    .iter()
                    .map(|p| dc_math::translate_point(*p, dx_mm, dy_mm))
                    .collect(),
                closed: *closed,
            },
        };
        next.validate()?;
        Ok(next)
    }

    /// Rotate entity around `pivot` by `angle_rad` (CCW positive).
    pub fn rotated(&self, pivot: Point2, angle_rad: f64) -> Result<Self, GeometryError> {
        if !pivot.is_finite() || !angle_rad.is_finite() {
            return Err(GeometryError::NonFiniteCoordinate);
        }
        let next = match self {
            Self::Line2D { start, end } => Self::Line2D {
                start: dc_math::rotate_point(*start, pivot, angle_rad),
                end: dc_math::rotate_point(*end, pivot, angle_rad),
            },
            Self::Circle2D { center, radius_mm } => Self::Circle2D {
                center: dc_math::rotate_point(*center, pivot, angle_rad),
                radius_mm: *radius_mm,
            },
            Self::Polyline2D { points, closed } => Self::Polyline2D {
                points: points
                    .iter()
                    .map(|p| dc_math::rotate_point(*p, pivot, angle_rad))
                    .collect(),
                closed: *closed,
            },
            Self::Arc2D {
                center,
                radius_mm,
                start_angle_rad,
                end_angle_rad,
            } => Self::Arc2D {
                center: dc_math::rotate_point(*center, pivot, angle_rad),
                radius_mm: *radius_mm,
                start_angle_rad: dc_math::normalize_angle(*start_angle_rad + angle_rad),
                end_angle_rad: dc_math::normalize_angle(*end_angle_rad + angle_rad),
            },
            Self::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => Self::Ellipse2D {
                center: dc_math::rotate_point(*center, pivot, angle_rad),
                rx_mm: *rx_mm,
                ry_mm: *ry_mm,
                rotation_rad: dc_math::normalize_angle(*rotation_rad + angle_rad),
            },
            Self::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => Self::Polygon2D {
                center: dc_math::rotate_point(*center, pivot, angle_rad),
                radius_mm: *radius_mm,
                sides: *sides,
                rotation_rad: dc_math::normalize_angle(*rotation_rad + angle_rad),
            },
            Self::Spline2D {
                control_points,
                closed,
            } => Self::Spline2D {
                control_points: control_points
                    .iter()
                    .map(|p| dc_math::rotate_point(*p, pivot, angle_rad))
                    .collect(),
                closed: *closed,
            },
        };
        next.validate()?;
        Ok(next)
    }

    /// Scale entity uniformly around `pivot` by `factor` (must be positive & finite).
    pub fn scaled(&self, pivot: Point2, factor: f64) -> Result<Self, GeometryError> {
        if !pivot.is_finite() {
            return Err(GeometryError::NonFiniteCoordinate);
        }
        if !factor.is_finite() || factor <= 0.0 || approx_eq(factor, 0.0) {
            return Err(GeometryError::InvalidScaleFactor(factor));
        }
        let next = match self {
            Self::Line2D { start, end } => Self::Line2D {
                start: dc_math::scale_point(*start, pivot, factor),
                end: dc_math::scale_point(*end, pivot, factor),
            },
            Self::Circle2D { center, radius_mm } => Self::Circle2D {
                center: dc_math::scale_point(*center, pivot, factor),
                radius_mm: *radius_mm * factor,
            },
            Self::Polyline2D { points, closed } => Self::Polyline2D {
                points: points
                    .iter()
                    .map(|p| dc_math::scale_point(*p, pivot, factor))
                    .collect(),
                closed: *closed,
            },
            Self::Arc2D {
                center,
                radius_mm,
                start_angle_rad,
                end_angle_rad,
            } => Self::Arc2D {
                center: dc_math::scale_point(*center, pivot, factor),
                radius_mm: *radius_mm * factor,
                start_angle_rad: *start_angle_rad,
                end_angle_rad: *end_angle_rad,
            },
            Self::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => Self::Ellipse2D {
                center: dc_math::scale_point(*center, pivot, factor),
                rx_mm: *rx_mm * factor,
                ry_mm: *ry_mm * factor,
                rotation_rad: *rotation_rad,
            },
            Self::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => Self::Polygon2D {
                center: dc_math::scale_point(*center, pivot, factor),
                radius_mm: *radius_mm * factor,
                sides: *sides,
                rotation_rad: *rotation_rad,
            },
            Self::Spline2D {
                control_points,
                closed,
            } => Self::Spline2D {
                control_points: control_points
                    .iter()
                    .map(|p| dc_math::scale_point(*p, pivot, factor))
                    .collect(),
                closed: *closed,
            },
        };
        next.validate()?;
        Ok(next)
    }

    /// Mirror entity across the infinite axis line passing through `axis_a` and `axis_b`.
    pub fn mirrored(&self, axis_a: Point2, axis_b: Point2) -> Result<Self, GeometryError> {
        if !axis_a.is_finite() || !axis_b.is_finite() {
            return Err(GeometryError::NonFiniteCoordinate);
        }
        let mirror_pt = |p: Point2| {
            dc_math::mirror_point(p, axis_a, axis_b).ok_or(GeometryError::DegenerateMirrorAxis)
        };
        let axis_angle = (axis_b.y - axis_a.y).atan2(axis_b.x - axis_a.x);

        let next = match self {
            Self::Line2D { start, end } => Self::Line2D {
                start: mirror_pt(*start)?,
                end: mirror_pt(*end)?,
            },
            Self::Circle2D { center, radius_mm } => Self::Circle2D {
                center: mirror_pt(*center)?,
                radius_mm: *radius_mm,
            },
            Self::Polyline2D { points, closed } => {
                let mut pts = Vec::with_capacity(points.len());
                for p in points {
                    pts.push(mirror_pt(*p)?);
                }
                Self::Polyline2D {
                    points: pts,
                    closed: *closed,
                }
            }
            Self::Arc2D {
                center,
                radius_mm,
                start_angle_rad,
                end_angle_rad,
            } => {
                // Mirroring reverses orientation: swap start/end angles reflected across axis
                let new_start = dc_math::normalize_angle(2.0 * axis_angle - *end_angle_rad);
                let new_end = dc_math::normalize_angle(2.0 * axis_angle - *start_angle_rad);
                Self::Arc2D {
                    center: mirror_pt(*center)?,
                    radius_mm: *radius_mm,
                    start_angle_rad: new_start,
                    end_angle_rad: new_end,
                }
            }
            Self::Ellipse2D {
                center,
                rx_mm,
                ry_mm,
                rotation_rad,
            } => Self::Ellipse2D {
                center: mirror_pt(*center)?,
                rx_mm: *rx_mm,
                ry_mm: *ry_mm,
                rotation_rad: dc_math::normalize_angle(2.0 * axis_angle - *rotation_rad),
            },
            Self::Polygon2D {
                center,
                radius_mm,
                sides,
                rotation_rad,
            } => Self::Polygon2D {
                center: mirror_pt(*center)?,
                radius_mm: *radius_mm,
                sides: *sides,
                rotation_rad: dc_math::normalize_angle(2.0 * axis_angle - *rotation_rad),
            },
            Self::Spline2D {
                control_points,
                closed,
            } => {
                let mut pts = Vec::with_capacity(control_points.len());
                for p in control_points {
                    pts.push(mirror_pt(*p)?);
                }
                Self::Spline2D {
                    control_points: pts,
                    closed: *closed,
                }
            }
        };
        next.validate()?;
        Ok(next)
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
