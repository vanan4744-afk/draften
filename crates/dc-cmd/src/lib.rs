//! Draften Unified Command Bus crate.

pub mod bus;
pub mod command;
pub mod macro_log;

pub use bus::{CommandBus, CommandError};
pub use command::{CommandEnvelope, CommandOutcome, CommandPayload, CommandSource};
pub use macro_log::{MacroError, MacroRecorder, MacroScript, MACRO_FORMAT_VERSION};

#[cfg(test)]
mod tests {
    use super::*;
    use dc_doc::{Document, EntityId, ProjectionAngle};
    use dc_math::{DisplayUnit, Point2};

    #[test]
    fn command_bus_undo_redo_and_grouped_transactions() -> Result<(), Box<dyn std::error::Error>> {
        let mut bus = CommandBus::new(Document::new("Part A"));
        assert_eq!(bus.committed_document().entity_count(), 0);

        let line_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: line_id,
                layer_id: None,
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(100.0, 0.0)?,
                rationale: None,
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 1);
        assert_eq!(bus.undo_len(), 1);

        // Undo removes the line
        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 0);
        assert_eq!(bus.redo_len(), 1);

        // Redo restores it
        bus.redo()?;
        assert_eq!(bus.committed_document().entity_count(), 1);

        // Grouped transaction undoes in one step
        bus.begin_transaction_group(CommandSource::Cli, "Add pair")?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::AddCircle2D {
                id: EntityId::new(),
                layer_id: None,
                center: Point2::new(25.0, 25.0)?,
                radius_mm: 5.0,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::SetDisplayUnit {
                unit: DisplayUnit::In,
            },
        ))?;
        bus.commit_transaction_group()?;

        assert_eq!(bus.committed_document().entity_count(), 2);
        assert_eq!(
            bus.committed_document().metadata.display_unit,
            DisplayUnit::In
        );

        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 1);
        assert_eq!(
            bus.committed_document().metadata.display_unit,
            DisplayUnit::Mm
        );
        Ok(())
    }

    #[test]
    fn ai_preview_accept_and_cancel_never_corrupt_committed_state(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut bus = CommandBus::new(Document::new("AI Test"));

        // Cancel flow leaves committed document untouched
        bus.begin_preview(CommandSource::Ai, "Draft bracket")?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ai,
            CommandPayload::AddCircle2D {
                id: EntityId::new(),
                layer_id: None,
                center: Point2::new(0.0, 0.0)?,
                radius_mm: 15.0,
                rationale: None,
            },
        ))?;
        assert_eq!(bus.visible_document().entity_count(), 1);
        assert_eq!(bus.committed_document().entity_count(), 0);
        assert!(bus.undo().is_err());

        bus.cancel_preview()?;
        assert_eq!(bus.visible_document().entity_count(), 0);
        assert_eq!(bus.undo_len(), 0);

        // Accept flow commits as one undoable step
        bus.begin_preview(CommandSource::Ai, "Accept hole")?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ai,
            CommandPayload::AddCircle2D {
                id: EntityId::new(),
                layer_id: None,
                center: Point2::new(10.0, 20.0)?,
                radius_mm: 4.0,
                rationale: None,
            },
        ))?;
        let applied = bus.accept_preview()?;
        assert_eq!(applied, 1);
        assert_eq!(bus.committed_document().entity_count(), 1);

        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 0);
        Ok(())
    }

    #[test]
    fn macro_records_serializes_and_replays_cleanly() -> Result<(), Box<dyn std::error::Error>> {
        let mut bus = CommandBus::new(Document::new("Macro Src"));
        bus.start_macro_recording("Standard Setup")?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetProjectionAngle {
                angle: ProjectionAngle::ThirdAngleAnsi,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: EntityId::new(),
                layer_id: None,
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(50.0, 50.0)?,
                rationale: None,
            },
        ))?;
        let script = bus.stop_macro_recording()?;
        let json = script.to_json_pretty()?;
        let reloaded = MacroScript::from_json(&json)?;

        let mut target_bus = CommandBus::new(Document::new("Macro Dst"));
        let outcomes = target_bus.replay_macro(&reloaded)?;
        assert_eq!(outcomes.len(), 2);
        assert_eq!(target_bus.committed_document().entity_count(), 1);
        assert_eq!(
            target_bus.committed_document().metadata.projection_angle,
            ProjectionAngle::ThirdAngleAnsi
        );

        // Single undo reverts the whole macro
        target_bus.undo()?;
        assert_eq!(target_bus.committed_document().entity_count(), 0);
        assert_eq!(
            target_bus.committed_document().metadata.projection_angle,
            ProjectionAngle::FirstAngleIsoSni
        );
        Ok(())
    }

    #[test]
    fn deep_undo_stack_supports_thousands_of_steps() -> Result<(), Box<dyn std::error::Error>> {
        let mut bus = CommandBus::new(Document::new("Stress Undo"));
        for i in 0..1_200 {
            let x = i as f64;
            bus.execute(CommandEnvelope::new(
                CommandSource::Script,
                CommandPayload::AddLine2D {
                    id: EntityId::new(),
                    layer_id: None,
                    start: Point2::new(x, 0.0)?,
                    end: Point2::new(x + 1.0, 1.0)?,
                    rationale: None,
                },
            ))?;
        }
        assert_eq!(bus.committed_document().entity_count(), 1_200);
        assert_eq!(bus.undo_len(), 1_200);
        for _ in 0..1_200 {
            bus.undo()?;
        }
        assert_eq!(bus.committed_document().entity_count(), 0);
        Ok(())
    }
}
