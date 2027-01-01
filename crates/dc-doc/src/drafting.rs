//! Standard drafting sheet sizes (ISO 216 A4–A0) and projection conventions.

use serde::{Deserialize, Serialize};

/// ISO 216 sheet formats supported from Stage 1 (`mm`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PaperSize {
    A4,
    #[default]
    A3,
    A2,
    A1,
    A0,
}

/// Sheet orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaperOrientation {
    Portrait,
    #[default]
    Landscape,
}

impl PaperSize {
    /// Returns `(short_side_mm, long_side_mm)` per ISO 216.
    pub const fn dimensions_mm(self) -> (f64, f64) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::A3 => (297.0, 420.0),
            Self::A2 => (420.0, 594.0),
            Self::A1 => (594.0, 841.0),
            Self::A0 => (841.0, 1189.0),
        }
    }

    /// Returns `(width_mm, height_mm)` for the specified orientation.
    pub const fn oriented_mm(self, orientation: PaperOrientation) -> (f64, f64) {
        let (short, long) = self.dimensions_mm();
        match orientation {
            PaperOrientation::Portrait => (short, long),
            PaperOrientation::Landscape => (long, short),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A2 => "A2",
            Self::A1 => "A1",
            Self::A0 => "A0",
        }
    }
}

/// Technical drawing orthographic projection standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectionAngle {
    /// First-angle projection (ISO / SNI — default in Indonesia & Europe).
    #[default]
    FirstAngleIsoSni,
    /// Third-angle projection (ANSI / ASME).
    ThirdAngleAnsi,
}

/// Active viewport space mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    #[default]
    Model,
    Paper,
}

/// Paper space layout settings for ISO 216 A4–A0 sheets (border, title block, plot scale).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperLayout {
    /// Scale denominator `N` representing `1:N` (e.g. `1.0` = `1:1`, `2.0` = `1:2`, `5.0` = `1:5`).
    #[serde(default = "default_scale_denom")]
    pub scale_denom: f64,
    #[serde(default)]
    pub viewport_center_mm: dc_math::Point2,
    #[serde(default = "default_true")]
    pub show_border: bool,
    #[serde(default = "default_true")]
    pub show_title_block: bool,
    #[serde(default)]
    pub drawn_by: String,
    #[serde(default = "default_drawing_no")]
    pub drawing_no: String,
    #[serde(default = "default_revision")]
    pub revision: String,
}

fn default_scale_denom() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_drawing_no() -> String {
    "DRF-001".to_owned()
}

fn default_revision() -> String {
    "R0".to_owned()
}

impl Default for PaperLayout {
    fn default() -> Self {
        Self {
            scale_denom: 1.0,
            viewport_center_mm: dc_math::Point2::ORIGIN,
            show_border: true,
            show_title_block: true,
            drawn_by: "Draften User".to_owned(),
            drawing_no: default_drawing_no(),
            revision: default_revision(),
        }
    }
}
