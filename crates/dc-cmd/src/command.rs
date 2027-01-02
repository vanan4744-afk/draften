//! Typed command envelopes routed through Draften's Unified Command Bus.

use chrono::{DateTime, Utc};
use dc_doc::{
    BlockDef, BlockId, BooleanKind, ColorRgba, EdgeModifySpec, EntityId, EntityKind, ExtrudeOp,
    FeatureNodeId, LayerId, LayoutMode, LineType, PaperLayout, PaperOrientation, PaperSize,
    PrimitiveSpec, ProjectionAngle, RationaleNote, RevolveAxis, SketchData, TopoRef,
};
use dc_math::{DisplayUnit, FloatingOrigin, Point2, Point3};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Origin of a mutation request. All sources share the exact same bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandSource {
    Ui,
    Cli,
    Script,
    Plugin,
    Ai,
    Macro,
    Remote,
}

/// Serializable command payload (expanded across Stages 2–10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum CommandPayload {
    AddLine2D {
        #[serde(default = "EntityId::new")]
        id: EntityId,
        layer_id: Option<LayerId>,
        start: Point2,
        end: Point2,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rationale: Option<RationaleNote>,
    },
    AddCircle2D {
        #[serde(default = "EntityId::new")]
        id: EntityId,
        layer_id: Option<LayerId>,
        center: Point2,
        radius_mm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rationale: Option<RationaleNote>,
    },
    AddEntity2D {
        #[serde(default = "EntityId::new")]
        id: EntityId,
        layer_id: Option<LayerId>,
        kind: EntityKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rationale: Option<RationaleNote>,
    },
    MoveEntity {
        id: EntityId,
        dx_mm: f64,
        dy_mm: f64,
    },
    CopyEntity {
        source_id: EntityId,
        #[serde(default = "EntityId::new")]
        new_id: EntityId,
        dx_mm: f64,
        dy_mm: f64,
    },
    RotateEntity {
        id: EntityId,
        pivot: Point2,
        angle_rad: f64,
    },
    ScaleEntity {
        id: EntityId,
        pivot: Point2,
        factor: f64,
    },
    MirrorEntity {
        id: EntityId,
        axis_a: Point2,
        axis_b: Point2,
        #[serde(default = "default_true")]
        keep_source: bool,
        #[serde(default = "EntityId::new")]
        new_id: EntityId,
    },
    OffsetEntity {
        source_id: EntityId,
        #[serde(default = "EntityId::new")]
        new_id: EntityId,
        distance_mm: f64,
        side_point: Point2,
    },
    TrimEntity {
        target_id: EntityId,
        cutter_id: EntityId,
        click_point: Point2,
    },
    ExtendEntity {
        target_id: EntityId,
        boundary_id: EntityId,
        click_point: Point2,
    },
    FilletLines {
        id_a: EntityId,
        id_b: EntityId,
        radius_mm: f64,
        #[serde(default = "EntityId::new")]
        arc_id: EntityId,
    },
    ChamferLines {
        id_a: EntityId,
        id_b: EntityId,
        dist_a_mm: f64,
        dist_b_mm: f64,
        #[serde(default = "EntityId::new")]
        chamfer_id: EntityId,
    },
    DeleteEntity {
        id: EntityId,
    },
    CreateLayer {
        #[serde(default = "LayerId::new")]
        id: LayerId,
        name: String,
        #[serde(default)]
        color: ColorRgba,
        #[serde(default = "default_lineweight_mm")]
        lineweight_mm: f64,
        #[serde(default)]
        linetype: LineType,
    },
    UpdateLayer {
        id: LayerId,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        color: Option<ColorRgba>,
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        locked: Option<bool>,
        #[serde(default)]
        lineweight_mm: Option<f64>,
        #[serde(default)]
        linetype: Option<LineType>,
    },
    DeleteLayer {
        id: LayerId,
    },
    SetActiveLayer {
        id: LayerId,
    },
    DefineBlock {
        block: BlockDef,
    },
    DeleteBlock {
        id: BlockId,
    },
    InsertBlockRef {
        #[serde(default = "EntityId::new")]
        id: EntityId,
        block_id: BlockId,
        layer_id: Option<LayerId>,
        position: Point2,
        #[serde(default = "default_one")]
        scale: f64,
        #[serde(default)]
        rotation_rad: f64,
    },
    SetLayoutMode {
        mode: LayoutMode,
    },
    SetPaperLayout {
        layout: PaperLayout,
    },
    SetDisplayUnit {
        unit: DisplayUnit,
    },
    SetPaper {
        size: PaperSize,
        orientation: PaperOrientation,
    },
    SetProjectionAngle {
        angle: ProjectionAngle,
    },
    SetOriginOffset {
        origin: FloatingOrigin,
    },
    AddSolidPrimitive {
        #[serde(default = "FeatureNodeId::new")]
        id: FeatureNodeId,
        name: String,
        primitive: PrimitiveSpec,
        #[serde(default)]
        origin_mm: Point3,
        #[serde(default = "default_solid_color")]
        color: [u8; 4],
        #[serde(default)]
        depends_on: Vec<FeatureNodeId>,
    },
    UpdateSolidPrimitive {
        id: FeatureNodeId,
        primitive: PrimitiveSpec,
        #[serde(default)]
        origin_mm: Option<Point3>,
    },
    DeleteFeature {
        id: FeatureNodeId,
    },
    SetParameter {
        id: FeatureNodeId,
        value_mm: f64,
    },
    AddSketchFeature {
        #[serde(default = "FeatureNodeId::new")]
        id: FeatureNodeId,
        name: String,
        sketch: SketchData,
        #[serde(default)]
        depends_on: Vec<FeatureNodeId>,
    },
    UpdateSketchFeature {
        id: FeatureNodeId,
        sketch: SketchData,
    },
    AddExtrudeFeature {
        #[serde(default = "FeatureNodeId::new")]
        id: FeatureNodeId,
        name: String,
        sketch_node: FeatureNodeId,
        #[serde(default)]
        loop_index: usize,
        depth_mm: f64,
        #[serde(default)]
        op: ExtrudeOp,
        #[serde(default)]
        target_solid: Option<FeatureNodeId>,
        #[serde(default = "default_solid_color")]
        color: [u8; 4],
        #[serde(default)]
        depends_on: Vec<FeatureNodeId>,
    },
    UpdateExtrudeFeature {
        id: FeatureNodeId,
        depth_mm: f64,
    },
    AddRevolveFeature {
        #[serde(default = "FeatureNodeId::new")]
        id: FeatureNodeId,
        name: String,
        sketch_node: FeatureNodeId,
        #[serde(default)]
        loop_index: usize,
        #[serde(default)]
        axis: RevolveAxis,
        #[serde(default = "default_revolve_angle")]
        angle_rad: f64,
        #[serde(default = "default_solid_color")]
        color: [u8; 4],
        #[serde(default)]
        depends_on: Vec<FeatureNodeId>,
    },
    AddBooleanFeature {
        #[serde(default = "FeatureNodeId::new")]
        id: FeatureNodeId,
        name: String,
        kind: BooleanKind,
        base_solid: FeatureNodeId,
        tool_solid: FeatureNodeId,
        #[serde(default = "default_solid_color")]
        color: [u8; 4],
        #[serde(default)]
        depends_on: Vec<FeatureNodeId>,
    },
    AddEdgeModifyFeature {
        #[serde(default = "FeatureNodeId::new")]
        id: FeatureNodeId,
        name: String,
        target_solid: FeatureNodeId,
        #[serde(default)]
        target_edges: Vec<TopoRef>,
        spec: EdgeModifySpec,
        #[serde(default = "default_solid_color")]
        color: [u8; 4],
        #[serde(default)]
        depends_on: Vec<FeatureNodeId>,
    },
    DeleteEntities {
        ids: Vec<EntityId>,
    },
    SetEntityLayer {
        ids: Vec<EntityId>,
        layer_id: LayerId,
    },
    CleanDrawing {
        #[serde(default = "default_true")]
        remove_duplicates: bool,
        #[serde(default = "default_true")]
        purge_unused: bool,
    },
    SetFeatureSuppressed {
        id: FeatureNodeId,
        suppressed: bool,
    },
    SetDagRollback {
        #[serde(default)]
        index: Option<usize>,
    },
}

fn default_lineweight_mm() -> f64 {
    0.25
}

fn default_true() -> bool {
    true
}

fn default_one() -> f64 {
    1.0
}

fn default_solid_color() -> [u8; 4] {
    [120, 148, 178, 255]
}

fn default_revolve_angle() -> f64 {
    std::f64::consts::TAU
}

impl CommandPayload {
    pub fn name(&self) -> &'static str {
        match self {
            Self::AddLine2D { .. } => "add_line_2d",
            Self::AddCircle2D { .. } => "add_circle_2d",
            Self::AddEntity2D { kind, .. } => kind.type_name(),
            Self::MoveEntity { .. } => "move_entity",
            Self::CopyEntity { .. } => "copy_entity",
            Self::RotateEntity { .. } => "rotate_entity",
            Self::ScaleEntity { .. } => "scale_entity",
            Self::MirrorEntity { .. } => "mirror_entity",
            Self::OffsetEntity { .. } => "offset_entity",
            Self::TrimEntity { .. } => "trim_entity",
            Self::ExtendEntity { .. } => "extend_entity",
            Self::FilletLines { .. } => "fillet_lines",
            Self::ChamferLines { .. } => "chamfer_lines",
            Self::DeleteEntity { .. } => "delete_entity",
            Self::CreateLayer { .. } => "create_layer",
            Self::UpdateLayer { .. } => "update_layer",
            Self::DeleteLayer { .. } => "delete_layer",
            Self::SetActiveLayer { .. } => "set_active_layer",
            Self::DefineBlock { .. } => "define_block",
            Self::DeleteBlock { .. } => "delete_block",
            Self::InsertBlockRef { .. } => "insert_block_ref",
            Self::SetLayoutMode { .. } => "set_layout_mode",
            Self::SetPaperLayout { .. } => "set_paper_layout",
            Self::SetDisplayUnit { .. } => "set_display_unit",
            Self::SetPaper { .. } => "set_paper",
            Self::SetProjectionAngle { .. } => "set_projection_angle",
            Self::SetOriginOffset { .. } => "set_origin_offset",
            Self::AddSolidPrimitive { .. } => "add_solid_primitive",
            Self::UpdateSolidPrimitive { .. } => "update_solid_primitive",
            Self::DeleteFeature { .. } => "delete_feature",
            Self::SetParameter { .. } => "set_parameter",
            Self::AddSketchFeature { .. } => "add_sketch_feature",
            Self::UpdateSketchFeature { .. } => "update_sketch_feature",
            Self::AddExtrudeFeature { .. } => "add_extrude_feature",
            Self::UpdateExtrudeFeature { .. } => "update_extrude_feature",
            Self::AddRevolveFeature { .. } => "add_revolve_feature",
            Self::AddBooleanFeature { .. } => "add_boolean_feature",
            Self::AddEdgeModifyFeature { .. } => "add_edge_modify_feature",
            Self::DeleteEntities { .. } => "delete_entities",
            Self::SetEntityLayer { .. } => "set_entity_layer",
            Self::CleanDrawing { .. } => "clean_drawing",
            Self::SetFeatureSuppressed { .. } => "set_feature_suppressed",
            Self::SetDagRollback { .. } => "set_dag_rollback",
        }
    }
}

/// Complete transaction envelope carrying audit metadata and payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandEnvelope {
    pub id: Uuid,
    pub source: CommandSource,
    pub timestamp: DateTime<Utc>,
    pub payload: CommandPayload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl CommandEnvelope {
    pub fn new(source: CommandSource, payload: CommandPayload) -> Self {
        Self {
            id: Uuid::new_v4(),
            source,
            timestamp: Utc::now(),
            payload,
            label: None,
        }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// Structured result emitted after executing a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub envelope_id: Uuid,
    pub command_name: String,
    pub preview: bool,
    pub created_entity: Option<EntityId>,
    pub created_layer: Option<LayerId>,
}
