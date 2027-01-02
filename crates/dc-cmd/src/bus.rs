//! Unified Command Bus owning document state, undo/redo, preview, and macro recording.
//!
//! Mandatory invariant (`AGENTS.md` §4.4): No UI, CLI, script, plugin, or AI
//! code may mutate `Document` directly. Everything goes through `CommandBus::execute`.

use crate::command::{CommandEnvelope, CommandOutcome, CommandPayload, CommandSource};
use crate::macro_log::{MacroRecorder, MacroScript};
use crate::modify::{
    compute_chamfer_lines, compute_extend_line, compute_fillet_lines, compute_offset,
    compute_trim_line, ModifyError,
};
use dc_doc::{
    BlockDef, BlockId, DagError, DagNodeKind, DocError, Document, Entity, EntityId, EntityKind,
    FeatureNode, FeatureNodeId, Layer, LayerId, LayoutMode, PaperLayout, PaperOrientation,
    PaperSize, ProjectionAngle,
};
use dc_math::{DisplayUnit, FloatingOrigin};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("document error: {0}")]
    Document(#[from] DocError),
    #[error("geometry error: {0}")]
    Geometry(#[from] dc_doc::GeometryError),
    #[error("DAG error: {0}")]
    Dag(#[from] DagError),
    #[error("sketch solver error: {0}")]
    SketchSolve(String),
    #[error("modify error: {0}")]
    Modify(#[from] ModifyError),
    #[error("a preview transaction is already active")]
    PreviewAlreadyActive,
    #[error("no preview transaction is active")]
    NoActivePreview,
    #[error("a transaction group is already active")]
    TransactionGroupAlreadyActive,
    #[error("no transaction group is active")]
    NoActiveTransactionGroup,
    #[error("cannot modify history while a preview transaction is active")]
    HistoryLockedDuringPreview,
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("macro is already recording")]
    MacroAlreadyRecording,
    #[error("macro is not recording")]
    MacroNotRecording,
}

/// Reversible atomic delta produced by executing a single command.
#[derive(Debug, Clone)]
enum InverseAction {
    RemoveEntity(EntityId),
    RestoreEntity(Entity),
    Batch(Vec<InverseAction>),
    RemoveLayer(LayerId),
    RestoreLayer(Layer),
    RestoreActiveLayer(LayerId),
    RemoveBlock(BlockId),
    RestoreBlock(BlockDef),
    RemoveFeature(FeatureNodeId),
    RestoreFeature(FeatureNode),
    RestoreLayoutMode(LayoutMode),
    RestorePaperLayout(PaperLayout),
    RestoreDisplayUnit(DisplayUnit),
    RestorePaper {
        size: PaperSize,
        orientation: PaperOrientation,
    },
    RestoreProjectionAngle(ProjectionAngle),
    RestoreOrigin(FloatingOrigin),
    RestoreFeatureSuppressed(FeatureNodeId, bool),
    RestoreDagRollback(Option<usize>),
}

#[derive(Debug, Clone)]
struct UndoEntry {
    label: String,
    source: CommandSource,
    /// Inverse operations applied in reverse order to undo this entry.
    inverses: Vec<InverseAction>,
    /// Forward commands re-applied in order to redo this entry.
    forward_envelopes: Vec<CommandEnvelope>,
}

#[derive(Debug)]
struct ActivePreview {
    label: String,
    source: CommandSource,
    working_doc: Document,
    inverses: Vec<InverseAction>,
    forward_envelopes: Vec<CommandEnvelope>,
}

#[derive(Debug)]
struct ActiveGroup {
    label: String,
    source: CommandSource,
    inverses: Vec<InverseAction>,
    forward_envelopes: Vec<CommandEnvelope>,
}

/// Central execution gateway for Draften.
#[derive(Debug)]
pub struct CommandBus {
    document: Document,
    undo_stack: Vec<UndoEntry>,
    redo_stack: Vec<UndoEntry>,
    active_preview: Option<ActivePreview>,
    active_group: Option<ActiveGroup>,
    macro_recorder: MacroRecorder,
    committed_log: Vec<CommandEnvelope>,
}

impl CommandBus {
    pub fn new(document: Document) -> Self {
        Self {
            document,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_preview: None,
            active_group: None,
            macro_recorder: MacroRecorder::default(),
            committed_log: Vec::new(),
        }
    }

    /// Read-only view of the currently visible document.
    /// During an active preview, returns the preview working copy so viewports render it immediately.
    pub fn visible_document(&self) -> &Document {
        match &self.active_preview {
            Some(preview) => &preview.working_doc,
            None => &self.document,
        }
    }

    /// Read-only view of the committed (accepted) document.
    pub fn committed_document(&self) -> &Document {
        &self.document
    }

    /// Replace the document completely (e.g. after loading a `.drf` file), resetting history.
    pub fn replace_document(&mut self, document: Document) {
        self.document = document;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.active_preview = None;
        self.active_group = None;
        self.committed_log.clear();
    }

    pub fn is_preview_active(&self) -> bool {
        self.active_preview.is_some()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    /// Audit log of all committed command envelopes (foundation for Stage 10 real-time collaboration).
    pub fn committed_log(&self) -> &[CommandEnvelope] {
        &self.committed_log
    }

    /// Execute a command envelope against the document (or the active preview buffer if one is open).
    pub fn execute(&mut self, envelope: CommandEnvelope) -> Result<CommandOutcome, CommandError> {
        let preview_mode = self.active_preview.is_some();
        let (target_doc, inverses_buf, envelopes_buf) = match &mut self.active_preview {
            Some(preview) => (
                &mut preview.working_doc,
                &mut preview.inverses,
                Some(&mut preview.forward_envelopes),
            ),
            None => (&mut self.document, &mut Vec::new(), None),
        };

        if let Some(preview_envelopes) = envelopes_buf {
            let (outcome, inv) = apply_payload(target_doc, &envelope)?;
            inverses_buf.push(inv);
            preview_envelopes.push(envelope);
            return Ok(CommandOutcome {
                preview: true,
                ..outcome
            });
        }

        // Committed path
        let (outcome, inv) = apply_payload(&mut self.document, &envelope)?;
        self.redo_stack.clear();
        self.committed_log.push(envelope.clone());
        self.macro_recorder.record(&envelope);

        if let Some(group) = &mut self.active_group {
            group.inverses.push(inv);
            group.forward_envelopes.push(envelope);
        } else {
            let label = envelope
                .label
                .clone()
                .unwrap_or_else(|| outcome.command_name.clone());
            self.undo_stack.push(UndoEntry {
                label,
                source: envelope.source,
                inverses: vec![inv],
                forward_envelopes: vec![envelope],
            });
        }

        let _ = preview_mode;
        Ok(outcome)
    }

    /// Begin a grouped transaction so multiple commands undo/redo as one atomic step.
    pub fn begin_transaction_group(
        &mut self,
        source: CommandSource,
        label: impl Into<String>,
    ) -> Result<(), CommandError> {
        if self.active_preview.is_some() {
            return Err(CommandError::HistoryLockedDuringPreview);
        }
        if self.active_group.is_some() {
            return Err(CommandError::TransactionGroupAlreadyActive);
        }
        self.active_group = Some(ActiveGroup {
            label: label.into(),
            source,
            inverses: Vec::new(),
            forward_envelopes: Vec::new(),
        });
        Ok(())
    }

    pub fn commit_transaction_group(&mut self) -> Result<(), CommandError> {
        let group = self
            .active_group
            .take()
            .ok_or(CommandError::NoActiveTransactionGroup)?;
        if !group.inverses.is_empty() {
            self.undo_stack.push(UndoEntry {
                label: group.label,
                source: group.source,
                inverses: group.inverses,
                forward_envelopes: group.forward_envelopes,
            });
        }
        Ok(())
    }

    /// Start a sandboxed preview transaction (mandatory for AI proposals and risky edits).
    pub fn begin_preview(
        &mut self,
        source: CommandSource,
        label: impl Into<String>,
    ) -> Result<(), CommandError> {
        if self.active_preview.is_some() {
            return Err(CommandError::PreviewAlreadyActive);
        }
        self.active_preview = Some(ActivePreview {
            label: label.into(),
            source,
            working_doc: self.document.clone(),
            inverses: Vec::new(),
            forward_envelopes: Vec::new(),
        });
        Ok(())
    }

    /// Commit the active preview into the real document as one undoable transaction.
    pub fn accept_preview(&mut self) -> Result<usize, CommandError> {
        let preview = self
            .active_preview
            .take()
            .ok_or(CommandError::NoActivePreview)?;
        let count = preview.forward_envelopes.len();
        if count == 0 {
            return Ok(0);
        }

        self.document = preview.working_doc;
        self.redo_stack.clear();
        for env in &preview.forward_envelopes {
            self.committed_log.push(env.clone());
            self.macro_recorder.record(env);
        }
        self.undo_stack.push(UndoEntry {
            label: preview.label,
            source: preview.source,
            inverses: preview.inverses,
            forward_envelopes: preview.forward_envelopes,
        });
        Ok(count)
    }

    /// Discard the active preview without modifying the committed document or undo history.
    pub fn cancel_preview(&mut self) -> Result<(), CommandError> {
        self.active_preview
            .take()
            .ok_or(CommandError::NoActivePreview)?;
        Ok(())
    }

    pub fn undo(&mut self) -> Result<String, CommandError> {
        if self.active_preview.is_some() {
            return Err(CommandError::HistoryLockedDuringPreview);
        }
        let entry = self.undo_stack.pop().ok_or(CommandError::NothingToUndo)?;
        for inv in entry.inverses.iter().rev() {
            apply_inverse(&mut self.document, inv)?;
        }
        let label = entry.label.clone();
        self.redo_stack.push(entry);
        Ok(label)
    }

    pub fn redo(&mut self) -> Result<String, CommandError> {
        if self.active_preview.is_some() {
            return Err(CommandError::HistoryLockedDuringPreview);
        }
        let entry = self.redo_stack.pop().ok_or(CommandError::NothingToRedo)?;
        let mut rebuilt_inverses = Vec::with_capacity(entry.forward_envelopes.len());
        for env in &entry.forward_envelopes {
            let (_, inv) = apply_payload(&mut self.document, env)?;
            rebuilt_inverses.push(inv);
        }
        let label = entry.label.clone();
        self.undo_stack.push(UndoEntry {
            label: entry.label,
            source: entry.source,
            inverses: rebuilt_inverses,
            forward_envelopes: entry.forward_envelopes,
        });
        Ok(label)
    }

    pub fn start_macro_recording(&mut self, name: impl Into<String>) -> Result<(), CommandError> {
        if self.macro_recorder.is_recording() {
            return Err(CommandError::MacroAlreadyRecording);
        }
        self.macro_recorder.start(name);
        Ok(())
    }

    pub fn stop_macro_recording(&mut self) -> Result<MacroScript, CommandError> {
        self.macro_recorder
            .stop()
            .ok_or(CommandError::MacroNotRecording)
    }

    /// Replay a recorded macro strictly through `CommandBus::execute` as one undoable group.
    pub fn replay_macro(
        &mut self,
        script: &MacroScript,
    ) -> Result<Vec<CommandOutcome>, CommandError> {
        self.begin_transaction_group(CommandSource::Macro, format!("Macro: {}", script.name))?;
        let mut outcomes = Vec::with_capacity(script.commands.len());
        for env in script.replay_envelopes() {
            match self.execute(env) {
                Ok(outcome) => outcomes.push(outcome),
                Err(err) => {
                    // Roll back partial group cleanly so macro failures never leave half-state.
                    if let Some(group) = self.active_group.take() {
                        for inv in group.inverses.iter().rev() {
                            let _ = apply_inverse(&mut self.document, inv);
                        }
                    }
                    return Err(err);
                }
            }
        }
        self.commit_transaction_group()?;
        Ok(outcomes)
    }
}

fn apply_payload(
    doc: &mut Document,
    envelope: &CommandEnvelope,
) -> Result<(CommandOutcome, InverseAction), CommandError> {
    let command_name = envelope.payload.name().to_owned();
    let mut created_entity = None;
    let mut created_layer = None;

    let inverse = match &envelope.payload {
        CommandPayload::AddLine2D {
            id,
            layer_id,
            start,
            end,
            rationale,
        } => {
            let target_layer = layer_id.unwrap_or(doc.active_layer_id);
            let entity = doc.insert_entity_raw(
                *id,
                target_layer,
                EntityKind::Line2D {
                    start: *start,
                    end: *end,
                },
                rationale.clone(),
            )?;
            created_entity = Some(entity.id);
            InverseAction::RemoveEntity(entity.id)
        }
        CommandPayload::AddCircle2D {
            id,
            layer_id,
            center,
            radius_mm,
            rationale,
        } => {
            let target_layer = layer_id.unwrap_or(doc.active_layer_id);
            let entity = doc.insert_entity_raw(
                *id,
                target_layer,
                EntityKind::Circle2D {
                    center: *center,
                    radius_mm: *radius_mm,
                },
                rationale.clone(),
            )?;
            created_entity = Some(entity.id);
            InverseAction::RemoveEntity(entity.id)
        }
        CommandPayload::AddEntity2D {
            id,
            layer_id,
            kind,
            rationale,
        } => {
            let target_layer = layer_id.unwrap_or(doc.active_layer_id);
            let entity =
                doc.insert_entity_raw(*id, target_layer, kind.clone(), rationale.clone())?;
            created_entity = Some(entity.id);
            InverseAction::RemoveEntity(entity.id)
        }
        CommandPayload::MoveEntity { id, dx_mm, dy_mm } => {
            let cur = doc.get_entity(*id).ok_or(DocError::EntityNotFound)?;
            let next_kind = cur.kind.translated(*dx_mm, *dy_mm)?;
            let prev = doc.replace_entity_raw(*id, next_kind)?;
            InverseAction::RestoreEntity(prev)
        }
        CommandPayload::CopyEntity {
            source_id,
            new_id,
            dx_mm,
            dy_mm,
        } => {
            let src = doc
                .get_entity(*source_id)
                .ok_or(DocError::EntityNotFound)?
                .clone();
            let next_kind = src.kind.translated(*dx_mm, *dy_mm)?;
            let inserted =
                doc.insert_entity_raw(*new_id, src.layer_id, next_kind, src.rationale)?;
            created_entity = Some(inserted.id);
            InverseAction::RemoveEntity(inserted.id)
        }
        CommandPayload::RotateEntity {
            id,
            pivot,
            angle_rad,
        } => {
            let cur = doc.get_entity(*id).ok_or(DocError::EntityNotFound)?;
            let next_kind = cur.kind.rotated(*pivot, *angle_rad)?;
            let prev = doc.replace_entity_raw(*id, next_kind)?;
            InverseAction::RestoreEntity(prev)
        }
        CommandPayload::ScaleEntity { id, pivot, factor } => {
            let cur = doc.get_entity(*id).ok_or(DocError::EntityNotFound)?;
            let next_kind = cur.kind.scaled(*pivot, *factor)?;
            let prev = doc.replace_entity_raw(*id, next_kind)?;
            InverseAction::RestoreEntity(prev)
        }
        CommandPayload::MirrorEntity {
            id,
            axis_a,
            axis_b,
            keep_source,
            new_id,
        } => {
            let src = doc.get_entity(*id).ok_or(DocError::EntityNotFound)?.clone();
            let mirrored_kind = src.kind.mirrored(*axis_a, *axis_b)?;
            if *keep_source {
                let inserted =
                    doc.insert_entity_raw(*new_id, src.layer_id, mirrored_kind, src.rationale)?;
                created_entity = Some(inserted.id);
                InverseAction::RemoveEntity(inserted.id)
            } else {
                let prev = doc.replace_entity_raw(*id, mirrored_kind)?;
                InverseAction::RestoreEntity(prev)
            }
        }
        CommandPayload::OffsetEntity {
            source_id,
            new_id,
            distance_mm,
            side_point,
        } => {
            let src = doc
                .get_entity(*source_id)
                .ok_or(DocError::EntityNotFound)?
                .clone();
            let next_kind = compute_offset(&src.kind, *distance_mm, *side_point)?;
            let inserted = doc.insert_entity_raw(*new_id, src.layer_id, next_kind, None)?;
            created_entity = Some(inserted.id);
            InverseAction::RemoveEntity(inserted.id)
        }
        CommandPayload::TrimEntity {
            target_id,
            cutter_id,
            click_point,
        } => {
            let target = doc
                .get_entity(*target_id)
                .ok_or(DocError::EntityNotFound)?
                .kind
                .clone();
            let cutter = doc
                .get_entity(*cutter_id)
                .ok_or(DocError::EntityNotFound)?
                .kind
                .clone();
            let trimmed = compute_trim_line(&target, &cutter, *click_point)?;
            let prev = doc.replace_entity_raw(*target_id, trimmed)?;
            InverseAction::RestoreEntity(prev)
        }
        CommandPayload::ExtendEntity {
            target_id,
            boundary_id,
            click_point,
        } => {
            let target = doc
                .get_entity(*target_id)
                .ok_or(DocError::EntityNotFound)?
                .kind
                .clone();
            let boundary = doc
                .get_entity(*boundary_id)
                .ok_or(DocError::EntityNotFound)?
                .kind
                .clone();
            let extended = compute_extend_line(&target, &boundary, *click_point)?;
            let prev = doc.replace_entity_raw(*target_id, extended)?;
            InverseAction::RestoreEntity(prev)
        }
        CommandPayload::FilletLines {
            id_a,
            id_b,
            radius_mm,
            arc_id,
        } => {
            let ent_a = doc
                .get_entity(*id_a)
                .ok_or(DocError::EntityNotFound)?
                .clone();
            let ent_b = doc
                .get_entity(*id_b)
                .ok_or(DocError::EntityNotFound)?
                .clone();
            let (new_a, new_b, arc_opt) =
                compute_fillet_lines(&ent_a.kind, &ent_b.kind, *radius_mm)?;
            let prev_a = doc.replace_entity_raw(*id_a, new_a)?;
            let prev_b = doc.replace_entity_raw(*id_b, new_b)?;
            let mut batch = vec![
                InverseAction::RestoreEntity(prev_a),
                InverseAction::RestoreEntity(prev_b),
            ];
            if let Some(arc_kind) = arc_opt {
                let inserted = doc.insert_entity_raw(*arc_id, ent_a.layer_id, arc_kind, None)?;
                created_entity = Some(inserted.id);
                batch.push(InverseAction::RemoveEntity(inserted.id));
            }
            InverseAction::Batch(batch)
        }
        CommandPayload::ChamferLines {
            id_a,
            id_b,
            dist_a_mm,
            dist_b_mm,
            chamfer_id,
        } => {
            let ent_a = doc
                .get_entity(*id_a)
                .ok_or(DocError::EntityNotFound)?
                .clone();
            let ent_b = doc
                .get_entity(*id_b)
                .ok_or(DocError::EntityNotFound)?
                .clone();
            let (new_a, new_b, bevel) =
                compute_chamfer_lines(&ent_a.kind, &ent_b.kind, *dist_a_mm, *dist_b_mm)?;
            let prev_a = doc.replace_entity_raw(*id_a, new_a)?;
            let prev_b = doc.replace_entity_raw(*id_b, new_b)?;
            let inserted = doc.insert_entity_raw(*chamfer_id, ent_a.layer_id, bevel, None)?;
            created_entity = Some(inserted.id);
            InverseAction::Batch(vec![
                InverseAction::RestoreEntity(prev_a),
                InverseAction::RestoreEntity(prev_b),
                InverseAction::RemoveEntity(inserted.id),
            ])
        }
        CommandPayload::DeleteEntity { id } => {
            let removed = doc.remove_entity_raw(*id)?;
            InverseAction::RestoreEntity(removed)
        }
        CommandPayload::CreateLayer {
            id,
            name,
            color,
            lineweight_mm,
            linetype,
        } => {
            let layer =
                doc.create_layer_raw(*id, name.clone(), *color, *lineweight_mm, *linetype)?;
            created_layer = Some(layer.id);
            InverseAction::RemoveLayer(layer.id)
        }
        CommandPayload::UpdateLayer {
            id,
            name,
            color,
            visible,
            locked,
            lineweight_mm,
            linetype,
        } => {
            let mut layer = doc.get_layer(*id).ok_or(DocError::LayerNotFound)?.clone();
            if let Some(n) = name {
                let trimmed = n.trim();
                if !trimmed.is_empty()
                    && trimmed != layer.name
                    && doc
                        .layers
                        .values()
                        .any(|l| l.name == trimmed && l.id != *id)
                {
                    return Err(DocError::DuplicateLayerName(trimmed.to_owned()).into());
                }
                if !trimmed.is_empty() {
                    layer.name = trimmed.to_owned();
                }
            }
            if let Some(c) = color {
                layer.color = *c;
            }
            if let Some(v) = visible {
                layer.visible = *v;
            }
            if let Some(l) = locked {
                layer.locked = *l;
            }
            if let Some(lw) = lineweight_mm {
                if lw.is_finite() && *lw >= 0.05 {
                    layer.lineweight_mm = *lw;
                }
            }
            if let Some(lt) = linetype {
                layer.linetype = *lt;
            }
            let prev = doc.replace_layer_raw(layer)?;
            InverseAction::RestoreLayer(prev)
        }
        CommandPayload::DeleteLayer { id } => {
            let removed = doc.remove_layer_raw(*id)?;
            InverseAction::RestoreLayer(removed)
        }
        CommandPayload::SetActiveLayer { id } => {
            let prev = doc.set_active_layer_raw(*id)?;
            InverseAction::RestoreActiveLayer(prev)
        }
        CommandPayload::DefineBlock { block } => {
            let prev = doc.upsert_block_raw(block.clone())?;
            match prev {
                Some(old) => InverseAction::RestoreBlock(old),
                None => InverseAction::RemoveBlock(block.id),
            }
        }
        CommandPayload::DeleteBlock { id } => {
            let removed = doc.remove_block_raw(*id)?;
            InverseAction::RestoreBlock(removed)
        }
        CommandPayload::InsertBlockRef {
            id,
            block_id,
            layer_id,
            position,
            scale,
            rotation_rad,
        } => {
            let target_layer = layer_id.unwrap_or(doc.active_layer_id);
            let entity = doc.insert_entity_raw(
                *id,
                target_layer,
                EntityKind::BlockRef {
                    block_id: *block_id,
                    position: *position,
                    scale: *scale,
                    rotation_rad: *rotation_rad,
                },
                None,
            )?;
            created_entity = Some(entity.id);
            InverseAction::RemoveEntity(entity.id)
        }
        CommandPayload::SetLayoutMode { mode } => {
            let prev = doc.metadata.layout_mode;
            doc.metadata.layout_mode = *mode;
            doc.touch();
            InverseAction::RestoreLayoutMode(prev)
        }
        CommandPayload::SetPaperLayout { layout } => {
            let prev = doc.metadata.paper_layout.clone();
            let mut next = layout.clone();
            if !next.scale_denom.is_finite() || next.scale_denom <= 0.0 {
                next.scale_denom = 1.0;
            }
            doc.metadata.paper_layout = next;
            doc.touch();
            InverseAction::RestorePaperLayout(prev)
        }
        CommandPayload::SetDisplayUnit { unit } => {
            let prev = doc.metadata.display_unit;
            doc.metadata.display_unit = *unit;
            doc.touch();
            InverseAction::RestoreDisplayUnit(prev)
        }
        CommandPayload::SetPaper { size, orientation } => {
            let prev_size = doc.metadata.paper_size;
            let prev_orientation = doc.metadata.paper_orientation;
            doc.metadata.paper_size = *size;
            doc.metadata.paper_orientation = *orientation;
            doc.touch();
            InverseAction::RestorePaper {
                size: prev_size,
                orientation: prev_orientation,
            }
        }
        CommandPayload::SetProjectionAngle { angle } => {
            let prev = doc.metadata.projection_angle;
            doc.metadata.projection_angle = *angle;
            doc.touch();
            InverseAction::RestoreProjectionAngle(prev)
        }
        CommandPayload::SetOriginOffset { origin } => {
            let prev = doc.origin;
            doc.origin = *origin;
            doc.touch();
            InverseAction::RestoreOrigin(prev)
        }
        CommandPayload::AddSolidPrimitive {
            id,
            name,
            primitive,
            origin_mm,
            color,
            depends_on,
        } => {
            doc.feature_dag.add_node(
                *id,
                name.clone(),
                DagNodeKind::SolidPrimitive {
                    primitive: primitive.clone(),
                    origin_mm: *origin_mm,
                    color: *color,
                },
                depends_on.clone(),
            )?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RemoveFeature(*id)
        }
        CommandPayload::UpdateSolidPrimitive {
            id,
            primitive,
            origin_mm,
        } => {
            let prev = doc
                .feature_dag
                .nodes
                .get(id)
                .cloned()
                .ok_or(DagError::UnknownNode(*id))?;
            doc.feature_dag
                .update_primitive(*id, primitive.clone(), *origin_mm)?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RestoreFeature(prev)
        }
        CommandPayload::DeleteFeature { id } => {
            let prev = doc
                .feature_dag
                .remove_node(*id)
                .ok_or(DagError::UnknownNode(*id))?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RestoreFeature(prev)
        }
        CommandPayload::SetParameter { id, value_mm } => {
            let prev = doc
                .feature_dag
                .nodes
                .get(id)
                .cloned()
                .ok_or(DagError::UnknownNode(*id))?;
            doc.feature_dag.set_parameter(*id, *value_mm)?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RestoreFeature(prev)
        }
        CommandPayload::AddSketchFeature {
            id,
            name,
            sketch,
            depends_on,
        } => {
            let mut solved = sketch.clone();
            solved
                .solve_and_update()
                .map_err(|e| CommandError::SketchSolve(e.to_string()))?;
            doc.feature_dag.add_node(
                *id,
                name.clone(),
                DagNodeKind::SketchFeature { sketch: solved },
                depends_on.clone(),
            )?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RemoveFeature(*id)
        }
        CommandPayload::UpdateSketchFeature { id, sketch } => {
            let prev = doc
                .feature_dag
                .nodes
                .get(id)
                .cloned()
                .ok_or(DagError::UnknownNode(*id))?;
            let mut solved = sketch.clone();
            solved
                .solve_and_update()
                .map_err(|e| CommandError::SketchSolve(e.to_string()))?;
            doc.feature_dag.update_sketch(*id, solved)?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RestoreFeature(prev)
        }
        CommandPayload::AddExtrudeFeature {
            id,
            name,
            sketch_node,
            loop_index,
            depth_mm,
            op,
            target_solid,
            color,
            depends_on,
        } => {
            doc.feature_dag.add_node(
                *id,
                name.clone(),
                DagNodeKind::ExtrudeFeature {
                    sketch_node: *sketch_node,
                    loop_index: *loop_index,
                    depth_mm: *depth_mm,
                    op: *op,
                    target_solid: *target_solid,
                    color: *color,
                },
                depends_on.clone(),
            )?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RemoveFeature(*id)
        }
        CommandPayload::UpdateExtrudeFeature { id, depth_mm } => {
            let prev = doc
                .feature_dag
                .nodes
                .get(id)
                .cloned()
                .ok_or(DagError::UnknownNode(*id))?;
            doc.feature_dag.update_extrude(*id, *depth_mm)?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RestoreFeature(prev)
        }
        CommandPayload::AddRevolveFeature {
            id,
            name,
            sketch_node,
            loop_index,
            axis,
            angle_rad,
            color,
            depends_on,
        } => {
            doc.feature_dag.add_node(
                *id,
                name.clone(),
                DagNodeKind::RevolveFeature {
                    sketch_node: *sketch_node,
                    loop_index: *loop_index,
                    axis: axis.clone(),
                    angle_rad: *angle_rad,
                    color: *color,
                },
                depends_on.clone(),
            )?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RemoveFeature(*id)
        }
        CommandPayload::AddBooleanFeature {
            id,
            name,
            kind,
            base_solid,
            tool_solid,
            color,
            depends_on,
        } => {
            doc.feature_dag.add_node(
                *id,
                name.clone(),
                DagNodeKind::BooleanFeature {
                    kind: *kind,
                    base_solid: *base_solid,
                    tool_solid: *tool_solid,
                    color: *color,
                },
                depends_on.clone(),
            )?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RemoveFeature(*id)
        }
        CommandPayload::AddEdgeModifyFeature {
            id,
            name,
            target_solid,
            target_edges,
            spec,
            color,
            depends_on,
        } => {
            doc.feature_dag.add_node(
                *id,
                name.clone(),
                DagNodeKind::EdgeModifyFeature {
                    target_solid: *target_solid,
                    target_edges: target_edges.clone(),
                    spec: spec.clone(),
                    color: *color,
                },
                depends_on.clone(),
            )?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RemoveFeature(*id)
        }
        CommandPayload::DeleteEntities { ids } => {
            let mut inverses = Vec::new();
            for id in ids {
                if let Some(ent) = doc.entities.get(id).cloned() {
                    if let Some(layer) = doc.layers.get(&ent.layer_id) {
                        if layer.locked {
                            continue;
                        }
                    }
                    let removed = doc.remove_entity_raw(*id)?;
                    inverses.push(InverseAction::RestoreEntity(removed));
                }
            }
            InverseAction::Batch(inverses)
        }
        CommandPayload::SetEntityLayer { ids, layer_id } => {
            if !doc.layers.contains_key(layer_id) {
                return Err(CommandError::Document(DocError::LayerNotFound));
            }
            let mut inverses = Vec::new();
            for id in ids {
                if let Some(ent) = doc.entities.get_mut(id) {
                    if ent.layer_id != *layer_id {
                        let prev = ent.clone();
                        ent.layer_id = *layer_id;
                        inverses.push(InverseAction::RestoreEntity(prev));
                    }
                }
            }
            if !inverses.is_empty() {
                doc.touch();
            }
            InverseAction::Batch(inverses)
        }
        CommandPayload::CleanDrawing {
            remove_duplicates,
            purge_unused,
        } => {
            let mut inverses = Vec::new();
            if *remove_duplicates {
                let mut seen = std::collections::BTreeSet::new();
                let mut dup_ids = Vec::new();
                for (id, ent) in &doc.entities {
                    if let Some(layer) = doc.layers.get(&ent.layer_id) {
                        if layer.locked {
                            continue;
                        }
                    }
                    if let Some(sig) = entity_dedup_key(ent) {
                        if !seen.insert(sig) {
                            dup_ids.push(*id);
                        }
                    }
                }
                for id in dup_ids {
                    let removed = doc.remove_entity_raw(id)?;
                    inverses.push(InverseAction::RestoreEntity(removed));
                }
            }
            if *purge_unused {
                let used_blocks: std::collections::BTreeSet<BlockId> = doc
                    .entities
                    .values()
                    .filter_map(|e| match &e.kind {
                        EntityKind::BlockRef { block_id, .. } => Some(*block_id),
                        _ => None,
                    })
                    .collect();
                let unused_blocks: Vec<BlockId> = doc
                    .blocks
                    .keys()
                    .copied()
                    .filter(|bid| !used_blocks.contains(bid))
                    .collect();
                for bid in unused_blocks {
                    let blk = doc.remove_block_raw(bid)?;
                    inverses.push(InverseAction::RestoreBlock(blk));
                }

                let used_layers: std::collections::BTreeSet<LayerId> =
                    doc.entities.values().map(|e| e.layer_id).collect();
                let empty_layers: Vec<LayerId> = doc
                    .layers
                    .values()
                    .filter(|l| {
                        l.id != doc.active_layer_id
                            && l.name != "0"
                            && !l.locked
                            && !used_layers.contains(&l.id)
                    })
                    .map(|l| l.id)
                    .collect();
                for lid in empty_layers {
                    let removed = doc.remove_layer_raw(lid)?;
                    inverses.push(InverseAction::RestoreLayer(removed));
                }
            }
            InverseAction::Batch(inverses)
        }
        CommandPayload::SetFeatureSuppressed { id, suppressed } => {
            let prev = doc.feature_dag.set_suppressed(*id, *suppressed)?;
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
            InverseAction::RestoreFeatureSuppressed(*id, prev)
        }
        CommandPayload::SetDagRollback { index } => {
            let prev = doc.feature_dag.set_rollback(*index);
            doc.touch();
            InverseAction::RestoreDagRollback(prev)
        }
    };

    Ok((
        CommandOutcome {
            envelope_id: envelope.id,
            command_name,
            preview: false,
            created_entity,
            created_layer,
        },
        inverse,
    ))
}

fn quantize_tol(v: f64) -> i64 {
    (v / dc_math::tolerance::MERGE_TOL_MM).round() as i64
}

fn entity_dedup_key(ent: &Entity) -> Option<String> {
    let lid = ent.layer_id.0;
    match &ent.kind {
        EntityKind::Line2D { start, end } => {
            let mut p1 = (quantize_tol(start.x), quantize_tol(start.y));
            let mut p2 = (quantize_tol(end.x), quantize_tol(end.y));
            if p2 < p1 {
                std::mem::swap(&mut p1, &mut p2);
            }
            Some(format!("L:{lid}:{p1:?}:{p2:?}"))
        }
        EntityKind::Circle2D { center, radius_mm } => Some(format!(
            "C:{lid}:{}:{}:{}",
            quantize_tol(center.x),
            quantize_tol(center.y),
            quantize_tol(*radius_mm)
        )),
        EntityKind::Arc2D {
            center,
            radius_mm,
            start_angle_rad,
            end_angle_rad,
        } => Some(format!(
            "A:{lid}:{}:{}:{}:{}:{}",
            quantize_tol(center.x),
            quantize_tol(center.y),
            quantize_tol(*radius_mm),
            quantize_tol(*start_angle_rad),
            quantize_tol(*end_angle_rad)
        )),
        EntityKind::Polyline2D { points, closed } => {
            let q: Vec<(i64, i64)> = points
                .iter()
                .map(|p| (quantize_tol(p.x), quantize_tol(p.y)))
                .collect();
            Some(format!("PL:{lid}:{closed}:{q:?}"))
        }
        EntityKind::Xline2D { origin, direction } => {
            let len = direction.x.hypot(direction.y).max(1e-12);
            let mut dx = direction.x / len;
            let mut dy = direction.y / len;
            if dx < -1e-9 || (dx.abs() <= 1e-9 && dy < 0.0) {
                dx = -dx;
                dy = -dy;
            }
            // Signed perpendicular distance from (0,0) identifies the same infinite line
            let c_perp = origin.x * dy - origin.y * dx;
            Some(format!(
                "XL:{lid}:{}:{}:{}",
                quantize_tol(dx),
                quantize_tol(dy),
                quantize_tol(c_perp)
            ))
        }
        EntityKind::Ray2D { origin, direction } => {
            let len = direction.x.hypot(direction.y).max(1e-12);
            Some(format!(
                "RY:{lid}:{}:{}:{}:{}",
                quantize_tol(origin.x),
                quantize_tol(origin.y),
                quantize_tol(direction.x / len),
                quantize_tol(direction.y / len)
            ))
        }
        _ => None,
    }
}

fn apply_inverse(doc: &mut Document, inverse: &InverseAction) -> Result<(), CommandError> {
    match inverse {
        InverseAction::RemoveEntity(id) => {
            doc.remove_entity_raw(*id)?;
        }
        InverseAction::RestoreEntity(entity) => {
            doc.entities.insert(entity.id, entity.clone());
            doc.touch();
        }
        InverseAction::Batch(actions) => {
            for act in actions.iter().rev() {
                apply_inverse(doc, act)?;
            }
        }
        InverseAction::RemoveLayer(id) => {
            let _layer: Layer = doc.remove_layer_raw(*id)?;
        }
        InverseAction::RestoreLayer(layer) => {
            doc.layers.insert(layer.id, layer.clone());
            doc.touch();
        }
        InverseAction::RestoreActiveLayer(id) => {
            doc.active_layer_id = *id;
            doc.touch();
        }
        InverseAction::RemoveBlock(id) => {
            let _ = doc.remove_block_raw(*id)?;
        }
        InverseAction::RestoreBlock(block) => {
            doc.blocks.insert(block.id, block.clone());
            doc.touch();
        }
        InverseAction::RemoveFeature(id) => {
            let _ = doc.feature_dag.remove_node(*id);
            doc.touch();
        }
        InverseAction::RestoreFeature(node) => {
            doc.feature_dag.nodes.insert(node.id, node.clone());
            if !doc.feature_dag.order.contains(&node.id) {
                doc.feature_dag.order.push(node.id);
            }
            doc.feature_dag.mark_dirty_with_dependents(node.id);
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
        }
        InverseAction::RestoreLayoutMode(mode) => {
            doc.metadata.layout_mode = *mode;
            doc.touch();
        }
        InverseAction::RestorePaperLayout(layout) => {
            doc.metadata.paper_layout = layout.clone();
            doc.touch();
        }
        InverseAction::RestoreDisplayUnit(unit) => {
            doc.metadata.display_unit = *unit;
            doc.touch();
        }
        InverseAction::RestorePaper { size, orientation } => {
            doc.metadata.paper_size = *size;
            doc.metadata.paper_orientation = *orientation;
            doc.touch();
        }
        InverseAction::RestoreProjectionAngle(angle) => {
            doc.metadata.projection_angle = *angle;
            doc.touch();
        }
        InverseAction::RestoreOrigin(origin) => {
            doc.origin = *origin;
            doc.touch();
        }
        InverseAction::RestoreFeatureSuppressed(id, prev) => {
            let _ = doc.feature_dag.set_suppressed(*id, *prev);
            let _ = doc.feature_dag.recompute_dirty()?;
            doc.touch();
        }
        InverseAction::RestoreDagRollback(prev) => {
            let _ = doc.feature_dag.set_rollback(*prev);
            doc.touch();
        }
    }
    Ok(())
}
