//! Unified Command Bus owning document state, undo/redo, preview, and macro recording.
//!
//! Mandatory invariant (`AGENTS.md` §4.4): No UI, CLI, script, plugin, or AI
//! code may mutate `Document` directly. Everything goes through `CommandBus::execute`.

use crate::command::{CommandEnvelope, CommandOutcome, CommandPayload, CommandSource};
use crate::macro_log::{MacroRecorder, MacroScript};
use dc_doc::{
    DocError, Document, Entity, EntityId, EntityKind, Layer, LayerId, PaperOrientation, PaperSize,
    ProjectionAngle,
};
use dc_math::{DisplayUnit, FloatingOrigin};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("document error: {0}")]
    Document(#[from] DocError),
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
    RemoveLayer(LayerId),
    RestoreDisplayUnit(DisplayUnit),
    RestorePaper {
        size: PaperSize,
        orientation: PaperOrientation,
    },
    RestoreProjectionAngle(ProjectionAngle),
    RestoreOrigin(FloatingOrigin),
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

    /// Replace the document completely (e.g. after loading a `.dcore` file), resetting history.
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
        CommandPayload::DeleteEntity { id } => {
            let removed = doc.remove_entity_raw(*id)?;
            InverseAction::RestoreEntity(removed)
        }
        CommandPayload::CreateLayer {
            id,
            name,
            color,
            lineweight_mm,
        } => {
            let layer = doc.create_layer_raw(*id, name.clone(), *color, *lineweight_mm)?;
            created_layer = Some(layer.id);
            InverseAction::RemoveLayer(layer.id)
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

fn apply_inverse(doc: &mut Document, inverse: &InverseAction) -> Result<(), CommandError> {
    match inverse {
        InverseAction::RemoveEntity(id) => {
            doc.remove_entity_raw(*id)?;
        }
        InverseAction::RestoreEntity(entity) => {
            doc.entities.insert(entity.id, entity.clone());
            doc.touch();
        }
        InverseAction::RemoveLayer(id) => {
            let _layer: Layer = doc.remove_layer_raw(*id)?;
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
    }
    Ok(())
}
