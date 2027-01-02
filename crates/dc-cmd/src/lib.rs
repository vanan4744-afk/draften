//! Draften Unified Command Bus crate.

pub mod bus;
pub mod command;
pub mod macro_log;
pub mod modify;
pub mod osnap;

pub use bus::{CommandBus, CommandError};
pub use command::{CommandEnvelope, CommandOutcome, CommandPayload, CommandSource};
pub use macro_log::{MacroError, MacroRecorder, MacroScript, MACRO_FORMAT_VERSION};
pub use modify::ModifyError;
pub use osnap::{find_osnap, find_osnap_with_anchor, OsnapConfig, SnapCandidate, SnapKind};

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

    #[test]
    fn stage_2a_modify_tools_and_atomic_undo_work() -> Result<(), Box<dyn std::error::Error>> {
        use dc_doc::EntityKind;
        use dc_math::approx_eq_tol;

        let mut bus = CommandBus::new(Document::new("Modify 2A"));
        let id_a = EntityId::new();
        let id_b = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: id_a,
                layer_id: None,
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(100.0, 0.0)?,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: id_b,
                layer_id: None,
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(0.0, 100.0)?,
                rationale: None,
            },
        ))?;

        // Fillet corner with R=10 -> creates tangent arc + trims both lines in 1 undo step
        let fillet_arc = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::FilletLines {
                id_a,
                id_b,
                radius_mm: 10.0,
                arc_id: fillet_arc,
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 3);
        let arc_ent = bus
            .committed_document()
            .get_entity(fillet_arc)
            .ok_or("missing arc")?;
        assert!(
            matches!(arc_ent.kind, EntityKind::Arc2D { radius_mm, .. } if approx_eq_tol(radius_mm, 10.0, 1e-6))
        );
        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 2);

        // Chamfer 15x15
        let bevel_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::ChamferLines {
                id_a,
                id_b,
                dist_a_mm: 15.0,
                dist_b_mm: 15.0,
                chamfer_id: bevel_id,
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 3);
        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 2);

        // Copy + Move + Rotate + Scale + Mirror + Offset
        let copy_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::CopyEntity {
                source_id: id_a,
                new_id: copy_id,
                dx_mm: 0.0,
                dy_mm: 20.0,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::MoveEntity {
                id: copy_id,
                dx_mm: 10.0,
                dy_mm: 5.0,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::RotateEntity {
                id: copy_id,
                pivot: Point2::new(10.0, 25.0)?,
                angle_rad: std::f64::consts::FRAC_PI_2,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::ScaleEntity {
                id: copy_id,
                pivot: Point2::new(10.0, 25.0)?,
                factor: 0.5,
            },
        ))?;
        let mir_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::MirrorEntity {
                id: copy_id,
                axis_a: Point2::ORIGIN,
                axis_b: Point2::new(0.0, 100.0)?,
                keep_source: true,
                new_id: mir_id,
            },
        ))?;
        let off_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::OffsetEntity {
                source_id: id_a,
                new_id: off_id,
                distance_mm: 12.0,
                side_point: Point2::new(50.0, 50.0)?,
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 5);

        // Trim & Extend on crossing lines
        let cross_h = EntityId::new();
        let cross_v = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::AddLine2D {
                id: cross_h,
                layer_id: None,
                start: Point2::new(200.0, 0.0)?,
                end: Point2::new(300.0, 0.0)?,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::AddLine2D {
                id: cross_v,
                layer_id: None,
                start: Point2::new(250.0, -50.0)?,
                end: Point2::new(250.0, 50.0)?,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::TrimEntity {
                target_id: cross_h,
                cutter_id: cross_v,
                click_point: Point2::new(295.0, 0.0)?,
            },
        ))?;
        let trimmed = bus
            .committed_document()
            .get_entity(cross_h)
            .ok_or("missing trimmed")?;
        assert!(
            matches!(trimmed.kind, EntityKind::Line2D { end, .. } if approx_eq_tol(end.x, 250.0, 1e-6))
        );

        // Extend back to a boundary at x=320
        let bound = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::AddLine2D {
                id: bound,
                layer_id: None,
                start: Point2::new(320.0, -50.0)?,
                end: Point2::new(320.0, 50.0)?,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::ExtendEntity {
                target_id: cross_h,
                boundary_id: bound,
                click_point: Point2::new(249.0, 0.0)?,
            },
        ))?;
        let extended = bus
            .committed_document()
            .get_entity(cross_h)
            .ok_or("missing extended")?;
        assert!(
            matches!(extended.kind, EntityKind::Line2D { end, .. } if approx_eq_tol(end.x, 320.0, 1e-6))
        );
        Ok(())
    }

    #[test]
    fn osnap_detects_endpoint_midpoint_center_and_intersection(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut bus = CommandBus::new(Document::new("OSNAP Test"));
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: EntityId::new(),
                layer_id: None,
                start: Point2::new(0.0, 0.0)?,
                end: Point2::new(100.0, 0.0)?,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: EntityId::new(),
                layer_id: None,
                start: Point2::new(50.0, -40.0)?,
                end: Point2::new(50.0, 40.0)?,
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddCircle2D {
                id: EntityId::new(),
                layer_id: None,
                center: Point2::new(150.0, 20.0)?,
                radius_mm: 15.0,
                rationale: None,
            },
        ))?;

        let cfg = OsnapConfig::default();
        let doc = bus.committed_document();

        let ep = find_osnap(doc, Point2::new(2.0, 1.0)?, 6.0, cfg).ok_or("no endpoint")?;
        assert_eq!(ep.kind, SnapKind::Endpoint);

        let ix = find_osnap(doc, Point2::new(51.0, 1.0)?, 6.0, cfg).ok_or("no intersection")?;
        assert_eq!(ix.kind, SnapKind::Intersection);

        let ctr = find_osnap(doc, Point2::new(149.0, 21.0)?, 6.0, cfg).ok_or("no center")?;
        assert_eq!(ctr.kind, SnapKind::Center);

        let quad = find_osnap(doc, Point2::new(164.0, 20.5)?, 6.0, cfg).ok_or("no quadrant")?;
        assert_eq!(quad.kind, SnapKind::Quadrant);
        Ok(())
    }

    #[test]
    fn stage_2b_layers_blocks_dimensions_hatch_and_layout() -> Result<(), Box<dyn std::error::Error>>
    {
        use dc_doc::{
            BlockDef, BlockId, ColorRgba, EntityKind, HatchPattern, LayerId, LayoutMode, LineType,
            PaperLayout,
        };

        let mut bus = CommandBus::new(Document::new("Stage 2B Test"));
        let layer_id = LayerId::new();

        // Create dashed colored layer + toggle visibility/lock + switch active
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::CreateLayer {
                id: layer_id,
                name: "Sumbu".to_owned(),
                color: ColorRgba {
                    r: 37,
                    g: 99,
                    b: 235,
                    a: 255,
                },
                lineweight_mm: 0.35,
                linetype: LineType::Dashed,
            },
        ))?;
        assert_eq!(bus.committed_document().layer_count(), 2);

        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetActiveLayer { id: layer_id },
        ))?;
        assert_eq!(bus.committed_document().active_layer_id, layer_id);

        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::UpdateLayer {
                id: layer_id,
                name: None,
                color: None,
                visible: Some(false),
                locked: Some(true),
                lineweight_mm: None,
                linetype: Some(LineType::Center),
            },
        ))?;
        let lay = bus
            .committed_document()
            .get_layer(layer_id)
            .ok_or("missing layer")?;
        assert!(!lay.visible);
        assert!(lay.locked);
        assert_eq!(lay.linetype, LineType::Center);

        // Undo layer update -> visible & unlocked again
        bus.undo()?;
        let lay = bus
            .committed_document()
            .get_layer(layer_id)
            .ok_or("missing layer")?;
        assert!(lay.visible);
        assert!(!lay.locked);

        // Define & insert reusable block
        let blk_id = BlockId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::DefineBlock {
                block: BlockDef {
                    id: blk_id,
                    name: "BautM10".to_owned(),
                    base_point: Point2::ORIGIN,
                    entities: vec![
                        EntityKind::Polygon2D {
                            center: Point2::ORIGIN,
                            radius_mm: 8.0,
                            sides: 6,
                            rotation_rad: 0.0,
                        },
                        EntityKind::Circle2D {
                            center: Point2::ORIGIN,
                            radius_mm: 4.5,
                        },
                    ],
                    description: Some("Hex bolt head".to_owned()),
                },
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::InsertBlockRef {
                id: EntityId::new(),
                block_id: blk_id,
                layer_id: None,
                position: Point2::new(40.0, 25.0)?,
                scale: 1.5,
                rotation_rad: 0.0,
            },
        ))?;
        assert_eq!(bus.committed_document().blocks.len(), 1);
        assert_eq!(bus.committed_document().entity_count(), 1);

        // Dimension, Text, Leader, Hatch
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddEntity2D {
                id: EntityId::new(),
                layer_id: None,
                kind: EntityKind::DimensionLinear {
                    p1: Point2::new(0.0, 0.0)?,
                    p2: Point2::new(80.0, 0.0)?,
                    offset_mm: -12.0,
                    text_override: None,
                },
                rationale: None,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddEntity2D {
                id: EntityId::new(),
                layer_id: None,
                kind: EntityKind::Hatch2D {
                    boundary: vec![
                        Point2::new(0.0, 0.0)?,
                        Point2::new(40.0, 0.0)?,
                        Point2::new(40.0, 30.0)?,
                        Point2::new(0.0, 30.0)?,
                    ],
                    pattern: HatchPattern::Cross,
                    spacing_mm: 5.0,
                    angle_rad: 0.0,
                },
                rationale: None,
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 3);

        // Paper layout switch + undo
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetLayoutMode {
                mode: LayoutMode::Paper,
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetPaperLayout {
                layout: PaperLayout {
                    scale_denom: 2.0,
                    drawing_no: "DWG-2B".to_owned(),
                    ..PaperLayout::default()
                },
            },
        ))?;
        assert_eq!(
            bus.committed_document().metadata.layout_mode,
            LayoutMode::Paper
        );
        assert_eq!(
            bus.committed_document().metadata.paper_layout.scale_denom,
            2.0
        );
        bus.undo()?;
        assert_eq!(
            bus.committed_document().metadata.paper_layout.scale_denom,
            1.0
        );
        Ok(())
    }

    #[test]
    fn stage_3b_sketch_feature_solves_detects_loops_and_undoes(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use dc_doc::{DagNodeKind, FeatureNodeId, SketchData, SketchPlane};
        use dc_solver::{Constraint2D, PointVar, SketchPrimitive2D, SolveStatus};

        let mut bus = CommandBus::new(Document::new("Sketch 3B"));
        let sketch_id = FeatureNodeId::new();
        let sketch = SketchData {
            plane: SketchPlane::Xy,
            points: vec![
                PointVar {
                    id: 1,
                    x: 0.0,
                    y: 0.0,
                    fixed: true,
                },
                PointVar {
                    id: 2,
                    x: 42.0,
                    y: 3.0,
                    fixed: false,
                },
                PointVar {
                    id: 3,
                    x: 45.0,
                    y: 25.0,
                    fixed: false,
                },
                PointVar {
                    id: 4,
                    x: -2.0,
                    y: 23.0,
                    fixed: false,
                },
            ],
            circles: Vec::new(),
            entities: vec![
                SketchPrimitive2D::Line { id: 1, a: 1, b: 2 },
                SketchPrimitive2D::Line { id: 2, a: 2, b: 3 },
                SketchPrimitive2D::Line { id: 3, a: 3, b: 4 },
                SketchPrimitive2D::Line { id: 4, a: 4, b: 1 },
            ],
            constraints: vec![
                Constraint2D::Horizontal { id: 1, a: 1, b: 2 },
                Constraint2D::Distance {
                    id: 2,
                    a: 1,
                    b: 2,
                    length_mm: 50.0,
                },
                Constraint2D::Vertical { id: 3, a: 2, b: 3 },
                Constraint2D::Distance {
                    id: 4,
                    a: 2,
                    b: 3,
                    length_mm: 30.0,
                },
                Constraint2D::Horizontal { id: 5, a: 4, b: 3 },
                Constraint2D::Vertical { id: 6, a: 1, b: 4 },
            ],
            last_status: None,
            closed_loops: Vec::new(),
        };

        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddSketchFeature {
                id: sketch_id,
                name: "Base Profile".to_owned(),
                sketch: sketch.clone(),
                depends_on: Vec::new(),
            },
        ))?;

        let node = bus
            .committed_document()
            .feature_dag
            .nodes
            .get(&sketch_id)
            .ok_or("missing sketch node")?;
        if let DagNodeKind::SketchFeature { sketch: s } = &node.kind {
            assert_eq!(s.last_status, Some(SolveStatus::FullyConstrained));
            assert_eq!(s.closed_loops.len(), 1);
            assert!((s.closed_loops[0].signed_area_mm2.abs() - 1500.0).abs() < 1e-4);
        } else {
            return Err("expected SketchFeature node".into());
        }

        // Introduce a conflicting constraint (100 mm vs 50 mm on top edge / bottom edge)
        let mut bad = sketch;
        bad.constraints.push(Constraint2D::Distance {
            id: 7,
            a: 1,
            b: 2,
            length_mm: 90.0,
        });
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::UpdateSketchFeature {
                id: sketch_id,
                sketch: bad,
            },
        ))?;
        let n2 = bus
            .committed_document()
            .feature_dag
            .nodes
            .get(&sketch_id)
            .ok_or("missing updated sketch")?;
        if let DagNodeKind::SketchFeature { sketch: s } = &n2.kind {
            assert!(matches!(
                s.last_status,
                Some(SolveStatus::Conflicting { .. })
            ));
        }

        // Undo reverts cleanly to FullyConstrained
        bus.undo()?;
        let n3 = bus
            .committed_document()
            .feature_dag
            .nodes
            .get(&sketch_id)
            .ok_or("missing undone sketch")?;
        if let DagNodeKind::SketchFeature { sketch: s } = &n3.kind {
            assert_eq!(s.last_status, Some(SolveStatus::FullyConstrained));
        }

        // Undo again removes the sketch feature
        bus.undo()?;
        assert!(!bus
            .committed_document()
            .feature_dag
            .nodes
            .contains_key(&sketch_id));
        Ok(())
    }

    #[test]
    fn stage_3c1_parametric_feature_commands_undo_redo() -> Result<(), Box<dyn std::error::Error>> {
        use dc_doc::{
            BooleanKind, DagNodeKind, EdgeModifySpec, ExtrudeOp, FeatureNodeId, PrimitiveSpec,
            SketchData, SketchPlane, TopoKind, TopoRef, TopoRole,
        };
        use dc_math::Point3;
        use dc_solver::{PointVar, SketchPrimitive2D};

        let mut bus = CommandBus::new(Document::new("Stage 3C-1 Cmd"));
        let sk_id = FeatureNodeId::new();
        let sketch = SketchData {
            plane: SketchPlane::Xy,
            points: vec![
                PointVar {
                    id: 1,
                    x: 0.0,
                    y: 0.0,
                    fixed: true,
                },
                PointVar {
                    id: 2,
                    x: 40.0,
                    y: 0.0,
                    fixed: true,
                },
                PointVar {
                    id: 3,
                    x: 40.0,
                    y: 25.0,
                    fixed: true,
                },
                PointVar {
                    id: 4,
                    x: 0.0,
                    y: 25.0,
                    fixed: true,
                },
            ],
            circles: vec![],
            entities: vec![
                SketchPrimitive2D::Line { id: 1, a: 1, b: 2 },
                SketchPrimitive2D::Line { id: 2, a: 2, b: 3 },
                SketchPrimitive2D::Line { id: 3, a: 3, b: 4 },
                SketchPrimitive2D::Line { id: 4, a: 4, b: 1 },
            ],
            constraints: vec![],
            last_status: None,
            closed_loops: vec![],
        };
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddSketchFeature {
                id: sk_id,
                name: "Base Sketch".into(),
                sketch,
                depends_on: vec![],
            },
        ))?;

        let ext_id = FeatureNodeId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddExtrudeFeature {
                id: ext_id,
                name: "Pad 15mm".into(),
                sketch_node: sk_id,
                loop_index: 0,
                depth_mm: 15.0,
                op: ExtrudeOp::Pad,
                target_solid: None,
                color: [120, 148, 178, 255],
                depends_on: vec![],
            },
        ))?;

        // Auto-dependency on sketch_node must be recorded
        assert!(bus
            .committed_document()
            .feature_dag
            .nodes
            .get(&ext_id)
            .ok_or("missing extrude")?
            .depends_on
            .contains(&sk_id));

        // Update depth -> 22.5 mm, then undo back to 15.0 mm
        bus.execute(CommandEnvelope::new(
            CommandSource::Cli,
            CommandPayload::UpdateExtrudeFeature {
                id: ext_id,
                depth_mm: 22.5,
            },
        ))?;
        bus.undo()?;
        if let DagNodeKind::ExtrudeFeature { depth_mm, .. } = &bus
            .committed_document()
            .feature_dag
            .nodes
            .get(&ext_id)
            .ok_or("missing extrude")?
            .kind
        {
            assert!((*depth_mm - 15.0).abs() < 1e-9);
        } else {
            return Err("expected ExtrudeFeature".into());
        }

        // Add tool box + Boolean Subtract + EdgeModify Chamfer, then undo all
        let tool_id = FeatureNodeId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddSolidPrimitive {
                id: tool_id,
                name: "Tool".into(),
                primitive: PrimitiveSpec::Box {
                    width_mm: 10.0,
                    depth_mm: 10.0,
                    height_mm: 20.0,
                },
                origin_mm: Point3::new(20.0, 12.5, 0.0)?,
                color: [200, 100, 100, 255],
                depends_on: vec![],
            },
        ))?;
        let bool_id = FeatureNodeId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddBooleanFeature {
                id: bool_id,
                name: "Subtract".into(),
                kind: BooleanKind::Subtract,
                base_solid: ext_id,
                tool_solid: tool_id,
                color: [120, 148, 178, 255],
                depends_on: vec![],
            },
        ))?;
        let ch_id = FeatureNodeId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddEdgeModifyFeature {
                id: ch_id,
                name: "Chamfer 2mm".into(),
                target_solid: bool_id,
                target_edges: vec![TopoRef::new(
                    ext_id.0,
                    TopoKind::Edge,
                    TopoRole::CornerEdge,
                    0,
                )],
                spec: EdgeModifySpec::Chamfer { distance_mm: 2.0 },
                color: [120, 148, 178, 255],
                depends_on: vec![],
            },
        ))?;
        assert_eq!(bus.committed_document().feature_dag.nodes.len(), 5);

        bus.undo()?;
        bus.undo()?;
        assert_eq!(bus.committed_document().feature_dag.nodes.len(), 3);
        bus.redo()?;
        assert_eq!(bus.committed_document().feature_dag.nodes.len(), 4);
        Ok(())
    }

    #[test]
    fn stage_3c_ux_xline_ray_perp_tangent_clean_suppress_rollback(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use dc_doc::{
            BlockDef, BlockId, ColorRgba, EntityKind, FeatureNodeId, LayerId, LineType,
            PrimitiveSpec,
        };
        use dc_math::{approx_eq_tol, Point3};

        let mut bus = CommandBus::new(Document::new("3C-UX"));

        // 1. Xline2D, Ray2D, Line2D, and Circle2D + Perpendicular & Tangent OSNAP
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
        let dup_line_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddLine2D {
                id: dup_line_id,
                layer_id: None,
                start: Point2::new(100.0, 0.0)?,
                end: Point2::new(0.0, 0.0)?,
                rationale: None,
            },
        ))?;
        let xl_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddEntity2D {
                id: xl_id,
                layer_id: None,
                kind: EntityKind::Xline2D {
                    origin: Point2::new(40.0, -50.0)?,
                    direction: Point2::new(0.0, 1.0)?,
                },
                rationale: None,
            },
        ))?;
        let ray_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddEntity2D {
                id: ray_id,
                layer_id: None,
                kind: EntityKind::Ray2D {
                    origin: Point2::new(10.0, 10.0)?,
                    direction: Point2::new(1.0, 1.0)?,
                },
                rationale: None,
            },
        ))?;
        let cir_id = EntityId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddCircle2D {
                id: cir_id,
                layer_id: None,
                center: Point2::new(50.0, 50.0)?,
                radius_mm: 10.0,
                rationale: None,
            },
        ))?;

        // Intersection between horizontal segment (0..100, 0) and vertical Xline x=40 -> (40, 0)
        let ix = find_osnap_with_anchor(
            bus.committed_document(),
            Point2::new(40.2, 0.1)?,
            None,
            2.0,
            OsnapConfig::default(),
        )
        .ok_or("expected XLine intersection snap")?;
        assert_eq!(ix.kind, SnapKind::Intersection);
        assert!(approx_eq_tol(ix.point.x, 40.0, 1e-9) && approx_eq_tol(ix.point.y, 0.0, 1e-9));

        // Perpendicular foot from anchor (62, 35) onto segment y=0 -> (62, 0)
        let perp = find_osnap_with_anchor(
            bus.committed_document(),
            Point2::new(62.4, 0.3)?,
            Some(Point2::new(62.0, 35.0)?),
            2.0,
            OsnapConfig::default(),
        )
        .ok_or("expected Perpendicular snap")?;
        assert_eq!(perp.kind, SnapKind::Perpendicular);
        assert!(approx_eq_tol(perp.point.x, 62.0, 1e-9) && approx_eq_tol(perp.point.y, 0.0, 1e-9));

        // Tangent from external anchor (30, 50) to circle centered (50, 50) R=10:
        // d = 20, cos(delta) = 10/20 = 0.5 -> delta = 60 deg from angle pi -> pi - pi/3 = 2pi/3
        // T = (50 + 10*cos(120°), 50 + 10*sin(120°)) = (45.0, 58.660254...)
        let tan = find_osnap_with_anchor(
            bus.committed_document(),
            Point2::new(45.1, 58.6)?,
            Some(Point2::new(30.0, 50.0)?),
            2.0,
            OsnapConfig::default(),
        )
        .ok_or("expected Tangent snap")?;
        assert_eq!(tan.kind, SnapKind::Tangent);
        assert!(approx_eq_tol(tan.point.x, 45.0, 1e-6));
        assert!(approx_eq_tol(
            tan.point.y,
            50.0 + 10.0 * (3.0_f64.sqrt() * 0.5),
            1e-6
        ));

        // 2. Unused layer + unused block -> CleanDrawing removes duplicate line + purges both, Undo restores all!
        let empty_layer = LayerId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::CreateLayer {
                id: empty_layer,
                name: "UnusedLayer".into(),
                color: ColorRgba {
                    r: 200,
                    g: 50,
                    b: 50,
                    a: 255,
                },
                lineweight_mm: 0.35,
                linetype: LineType::Dashed,
            },
        ))?;
        let unused_blk = BlockId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::DefineBlock {
                block: BlockDef {
                    id: unused_blk,
                    name: "UnusedBlk".into(),
                    base_point: Point2::ORIGIN,
                    entities: vec![EntityKind::Circle2D {
                        center: Point2::ORIGIN,
                        radius_mm: 4.0,
                    }],
                    description: None,
                },
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 5);
        assert_eq!(bus.committed_document().layers.len(), 2);
        assert_eq!(bus.committed_document().blocks.len(), 1);

        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::CleanDrawing {
                remove_duplicates: true,
                purge_unused: true,
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 4);
        assert_eq!(bus.committed_document().layers.len(), 1);
        assert_eq!(bus.committed_document().blocks.len(), 0);

        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 5);
        assert_eq!(bus.committed_document().layers.len(), 2);
        assert_eq!(bus.committed_document().blocks.len(), 1);

        // 3. SetEntityLayer (Salin Gaya) & DeleteEntities (Window/Crossing multi-delete)
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetEntityLayer {
                ids: vec![xl_id, ray_id],
                layer_id: empty_layer,
            },
        ))?;
        assert_eq!(
            bus.committed_document()
                .entities
                .get(&xl_id)
                .map(|e| e.layer_id),
            Some(empty_layer)
        );
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::DeleteEntities {
                ids: vec![xl_id, ray_id],
            },
        ))?;
        assert_eq!(bus.committed_document().entity_count(), 3);
        bus.undo()?;
        assert_eq!(bus.committed_document().entity_count(), 5);

        // 4. DAG Suppress & Rollback Bar with Undo/Redo
        let f1 = FeatureNodeId::new();
        let f2 = FeatureNodeId::new();
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddSolidPrimitive {
                id: f1,
                name: "BaseBox".into(),
                primitive: PrimitiveSpec::Box {
                    width_mm: 20.0,
                    depth_mm: 20.0,
                    height_mm: 10.0,
                },
                origin_mm: Point3::ORIGIN,
                color: [100, 140, 200, 255],
                depends_on: vec![],
            },
        ))?;
        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::AddSolidPrimitive {
                id: f2,
                name: "BossCyl".into(),
                primitive: PrimitiveSpec::Cylinder {
                    radius_mm: 5.0,
                    height_mm: 15.0,
                    segments: 24,
                },
                origin_mm: Point3::ORIGIN,
                color: [80, 170, 140, 255],
                depends_on: vec![f1],
            },
        ))?;
        assert_eq!(
            bus.committed_document()
                .feature_dag
                .visible_primitives()
                .len(),
            2
        );

        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetFeatureSuppressed {
                id: f2,
                suppressed: true,
            },
        ))?;
        assert_eq!(
            bus.committed_document()
                .feature_dag
                .visible_primitives()
                .len(),
            1
        );
        bus.undo()?;
        assert_eq!(
            bus.committed_document()
                .feature_dag
                .visible_primitives()
                .len(),
            2
        );

        bus.execute(CommandEnvelope::new(
            CommandSource::Ui,
            CommandPayload::SetDagRollback { index: Some(1) },
        ))?;
        assert_eq!(bus.committed_document().feature_dag.rollback_index, Some(1));
        assert_eq!(
            bus.committed_document()
                .feature_dag
                .visible_primitives()
                .len(),
            1
        );
        bus.undo()?;
        assert_eq!(bus.committed_document().feature_dag.rollback_index, None);
        assert_eq!(
            bus.committed_document()
                .feature_dag
                .visible_primitives()
                .len(),
            2
        );

        Ok(())
    }
}
