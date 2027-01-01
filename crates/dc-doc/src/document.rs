//! Root document structure for Draften (`f64`, internal `mm`).
//!
//! All mutations in production MUST flow through `dc_cmd::CommandBus::execute`.

use crate::block::{BlockDef, BlockId};
use crate::dag::FeatureDag;
use crate::drafting::{LayoutMode, PaperLayout, PaperOrientation, PaperSize, ProjectionAngle};
use crate::entity::{
    ColorRgba, Entity, EntityId, EntityKind, GeometryError, Layer, LayerId, LineType, RationaleNote,
};
use chrono::{DateTime, Utc};
use dc_math::{BBox2, DisplayUnit, FloatingOrigin};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Current native `.drf` schema version produced by this build.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Oldest schema version this reader guarantees compatibility with (via migrations).
pub const MIN_READER_VERSION: u32 = 1;

#[derive(Debug, Error, PartialEq)]
pub enum DocError {
    #[error("layer not found")]
    LayerNotFound,
    #[error("layer '{0}' already exists")]
    DuplicateLayerName(String),
    #[error("cannot delete default or active layer")]
    CannotDeleteLayer,
    #[error("layer is locked")]
    LayerLocked,
    #[error("block not found")]
    BlockNotFound,
    #[error("block '{0}' already exists")]
    DuplicateBlockName(String),
    #[error("block definition cannot be empty")]
    EmptyBlock,
    #[error("entity not found")]
    EntityNotFound,
    #[error("invalid geometry: {0}")]
    InvalidGeometry(#[from] GeometryError),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub title: String,
    pub author: String,
    pub schema_version: u32,
    pub created_at: DateTime<Utc>,
    pub modified_at: DateTime<Utc>,
    /// Internal geometry is always millimeters (`mm`); this only controls display formatting.
    pub display_unit: DisplayUnit,
    pub paper_size: PaperSize,
    pub paper_orientation: PaperOrientation,
    pub projection_angle: ProjectionAngle,
    #[serde(default)]
    pub layout_mode: LayoutMode,
    #[serde(default)]
    pub paper_layout: PaperLayout,
}

impl DocumentMetadata {
    pub fn new(title: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            title: title.into(),
            author: String::new(),
            schema_version: CURRENT_SCHEMA_VERSION,
            created_at: now,
            modified_at: now,
            display_unit: DisplayUnit::Mm,
            paper_size: PaperSize::A3,
            paper_orientation: PaperOrientation::Landscape,
            projection_angle: ProjectionAngle::FirstAngleIsoSni,
            layout_mode: LayoutMode::Model,
            paper_layout: PaperLayout::default(),
        }
    }
}

/// Canonical in-memory CAD document state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub metadata: DocumentMetadata,
    pub origin: FloatingOrigin,
    pub active_layer_id: LayerId,
    pub layers: BTreeMap<LayerId, Layer>,
    pub entities: BTreeMap<EntityId, Entity>,
    #[serde(default)]
    pub blocks: BTreeMap<BlockId, BlockDef>,
    #[serde(default)]
    pub feature_dag: FeatureDag,
}

impl Document {
    pub fn new(title: impl Into<String>) -> Self {
        let default_layer_id = LayerId::new();
        let mut layers = BTreeMap::new();
        layers.insert(default_layer_id, Layer::default_layer(default_layer_id));

        Self {
            metadata: DocumentMetadata::new(title),
            origin: FloatingOrigin::default(),
            active_layer_id: default_layer_id,
            layers,
            entities: BTreeMap::new(),
            blocks: BTreeMap::new(),
            feature_dag: FeatureDag::new(),
        }
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }

    pub fn get_entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }

    pub fn get_layer(&self, id: LayerId) -> Option<&Layer> {
        self.layers.get(&id)
    }

    pub fn get_block(&self, id: BlockId) -> Option<&BlockDef> {
        self.blocks.get(&id)
    }

    pub fn bounding_box_2d(&self) -> Option<BBox2> {
        let mut iter = self.entities.values().map(|e| e.kind.bounding_box_2d());
        let first = iter.next()?;
        Some(iter.fold(first, BBox2::union))
    }

    /// Touch modification timestamp.
    pub fn touch(&mut self) {
        self.metadata.modified_at = Utc::now();
    }

    /// Low-level insert used exclusively by `dc-cmd` command handlers.
    pub fn insert_entity_raw(
        &mut self,
        id: EntityId,
        layer_id: LayerId,
        kind: EntityKind,
        rationale: Option<RationaleNote>,
    ) -> Result<Entity, DocError> {
        kind.validate()?;
        if let EntityKind::BlockRef { block_id, .. } = &kind {
            if !self.blocks.contains_key(block_id) {
                return Err(DocError::BlockNotFound);
            }
        }
        let layer = self.layers.get(&layer_id).ok_or(DocError::LayerNotFound)?;
        if layer.locked {
            return Err(DocError::LayerLocked);
        }
        let entity = Entity {
            id,
            layer_id,
            kind,
            rationale,
        };
        self.entities.insert(id, entity.clone());
        self.touch();
        Ok(entity)
    }

    /// Low-level delete used exclusively by `dc-cmd` command handlers.
    pub fn remove_entity_raw(&mut self, id: EntityId) -> Result<Entity, DocError> {
        let existing = self.entities.get(&id).ok_or(DocError::EntityNotFound)?;
        if let Some(layer) = self.layers.get(&existing.layer_id) {
            if layer.locked {
                return Err(DocError::LayerLocked);
            }
        }
        let removed = self.entities.remove(&id).ok_or(DocError::EntityNotFound)?;
        self.touch();
        Ok(removed)
    }

    /// Low-level replace used exclusively by `dc-cmd` modify handlers (returns previous entity).
    pub fn replace_entity_raw(
        &mut self,
        id: EntityId,
        new_kind: EntityKind,
    ) -> Result<Entity, DocError> {
        new_kind.validate()?;
        let existing = self
            .entities
            .get(&id)
            .ok_or(DocError::EntityNotFound)?
            .clone();
        if let Some(layer) = self.layers.get(&existing.layer_id) {
            if layer.locked {
                return Err(DocError::LayerLocked);
            }
        }
        let updated = Entity {
            kind: new_kind,
            ..existing.clone()
        };
        self.entities.insert(id, updated);
        self.touch();
        Ok(existing)
    }

    /// Low-level layer creation used exclusively by `dc-cmd` command handlers.
    pub fn create_layer_raw(
        &mut self,
        id: LayerId,
        name: String,
        color: ColorRgba,
        lineweight_mm: f64,
        linetype: LineType,
    ) -> Result<Layer, DocError> {
        if self.layers.values().any(|l| l.name == name) {
            return Err(DocError::DuplicateLayerName(name));
        }
        let layer = Layer {
            id,
            name,
            color,
            visible: true,
            locked: false,
            lineweight_mm: lineweight_mm.max(0.05),
            linetype,
        };
        self.layers.insert(id, layer.clone());
        self.touch();
        Ok(layer)
    }

    /// Low-level layer replacement used exclusively by `dc-cmd` command handlers.
    pub fn replace_layer_raw(&mut self, updated: Layer) -> Result<Layer, DocError> {
        if !self.layers.contains_key(&updated.id) {
            return Err(DocError::LayerNotFound);
        }
        let prev = self
            .layers
            .insert(updated.id, updated)
            .ok_or(DocError::LayerNotFound)?;
        self.touch();
        Ok(prev)
    }

    /// Low-level active layer switch used exclusively by `dc-cmd` command handlers.
    pub fn set_active_layer_raw(&mut self, id: LayerId) -> Result<LayerId, DocError> {
        if !self.layers.contains_key(&id) {
            return Err(DocError::LayerNotFound);
        }
        let prev = self.active_layer_id;
        self.active_layer_id = id;
        self.touch();
        Ok(prev)
    }

    /// Low-level layer removal used exclusively by `dc-cmd` command handlers.
    pub fn remove_layer_raw(&mut self, id: LayerId) -> Result<Layer, DocError> {
        if id == self.active_layer_id || self.layers.len() <= 1 {
            return Err(DocError::CannotDeleteLayer);
        }
        let removed = self.layers.remove(&id).ok_or(DocError::LayerNotFound)?;
        self.touch();
        Ok(removed)
    }

    /// Low-level block creation/replacement used exclusively by `dc-cmd` command handlers.
    pub fn upsert_block_raw(&mut self, def: BlockDef) -> Result<Option<BlockDef>, DocError> {
        if def.entities.is_empty() {
            return Err(DocError::EmptyBlock);
        }
        for e in &def.entities {
            e.validate()?;
        }
        if self
            .blocks
            .values()
            .any(|b| b.name == def.name && b.id != def.id)
        {
            return Err(DocError::DuplicateBlockName(def.name));
        }
        let prev = self.blocks.insert(def.id, def);
        self.touch();
        Ok(prev)
    }

    /// Low-level block deletion used exclusively by `dc-cmd` command handlers.
    pub fn remove_block_raw(&mut self, id: BlockId) -> Result<BlockDef, DocError> {
        let removed = self.blocks.remove(&id).ok_or(DocError::BlockNotFound)?;
        self.touch();
        Ok(removed)
    }
}
