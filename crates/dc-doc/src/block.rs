//! Reusable 2D block definitions (`f64`, internal `mm`) for Draften Stage 2B.

use crate::entity::EntityKind;
use dc_math::Point2;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BlockId(pub Uuid);

impl BlockId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for BlockId {
    fn default() -> Self {
        Self::new()
    }
}

/// A named, reusable collection of 2D geometry relative to `base_point`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockDef {
    pub id: BlockId,
    pub name: String,
    #[serde(default)]
    pub base_point: Point2,
    pub entities: Vec<EntityKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// Transform a child entity defined inside a block relative to `base_point`
/// into world coordinates for a `BlockRef` instance.
pub fn transform_block_child(
    kind: &EntityKind,
    base_point: Point2,
    position: Point2,
    scale: f64,
    rotation_rad: f64,
) -> Option<EntityKind> {
    let shifted = kind.translated(-base_point.x, -base_point.y).ok()?;
    let scaled = if (scale - 1.0).abs() > 1e-12 {
        shifted.scaled(Point2::ORIGIN, scale).ok()?
    } else {
        shifted
    };
    let rotated = if rotation_rad.abs() > 1e-12 {
        scaled.rotated(Point2::ORIGIN, rotation_rad).ok()?
    } else {
        scaled
    };
    rotated.translated(position.x, position.y).ok()
}
