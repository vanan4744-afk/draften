//! Internal unit invariant (`mm`) and lossless display unit conversions.
//!
//! Mandatory invariant (`AGENTS.md` §4.2): All geometry inside Draften is
//! stored in millimeters (`f64`). Switching `DisplayUnit` ONLY formats inputs
//! and outputs; stored coordinates are never rewritten.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact factor: 1 international inch = 25.4 mm.
pub const MM_PER_INCH: f64 = 25.4;
/// Exact factor: 1 international foot = 12 inches = 304.8 mm.
pub const MM_PER_FOOT: f64 = 304.8;
/// Exact factor: 1 centimeter = 10 mm.
pub const MM_PER_CM: f64 = 10.0;
/// Exact factor: 1 meter = 1000 mm.
pub const MM_PER_METER: f64 = 1_000.0;

#[derive(Debug, Error, PartialEq)]
pub enum UnitError {
    #[error("value must be finite (got {0})")]
    NonFiniteValue(f64),
    #[error("unsupported unit string: {0}")]
    UnsupportedUnit(String),
}

/// Supported display units. Internal storage is always `DisplayUnit::Mm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayUnit {
    #[default]
    Mm,
    Cm,
    M,
    In,
    Ft,
}

impl DisplayUnit {
    /// Returns the number of internal millimeters represented by 1 of this unit.
    #[inline]
    pub const fn mm_per_unit(self) -> f64 {
        match self {
            Self::Mm => 1.0,
            Self::Cm => MM_PER_CM,
            Self::M => MM_PER_METER,
            Self::In => MM_PER_INCH,
            Self::Ft => MM_PER_FOOT,
        }
    }

    /// Short suffix label for UI and annotations.
    #[inline]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::In => "in",
            Self::Ft => "ft",
        }
    }

    /// Convert an internal millimeter value to this display unit.
    #[inline]
    pub fn from_mm(self, value_mm: f64) -> Result<f64, UnitError> {
        if !value_mm.is_finite() {
            return Err(UnitError::NonFiniteValue(value_mm));
        }
        Ok(value_mm / self.mm_per_unit())
    }

    /// Convert a value entered in this display unit to internal millimeters.
    #[inline]
    pub fn to_mm(self, display_value: f64) -> Result<f64, UnitError> {
        if !display_value.is_finite() {
            return Err(UnitError::NonFiniteValue(display_value));
        }
        let mm = display_value * self.mm_per_unit();
        if !mm.is_finite() {
            return Err(UnitError::NonFiniteValue(mm));
        }
        Ok(mm)
    }

    /// Format an internal millimeter value for display with the requested decimal places.
    pub fn format_mm(self, value_mm: f64, decimals: usize) -> Result<String, UnitError> {
        let converted = self.from_mm(value_mm)?;
        Ok(format!("{converted:.decimals$} {}", self.symbol()))
    }

    /// Parse a unit symbol case-insensitively.
    pub fn parse_symbol(input: &str) -> Result<Self, UnitError> {
        match input.trim().to_ascii_lowercase().as_str() {
            "mm" | "millimeter" | "millimeters" => Ok(Self::Mm),
            "cm" | "centimeter" | "centimeters" => Ok(Self::Cm),
            "m" | "meter" | "meters" => Ok(Self::M),
            "in" | "inch" | "inches" => Ok(Self::In),
            "ft" | "foot" | "feet" => Ok(Self::Ft),
            other => Err(UnitError::UnsupportedUnit(other.to_owned())),
        }
    }
}
