//! Draften document model crate.

pub mod block;
pub mod dag;
pub mod document;
pub mod drafting;
pub mod entity;
pub mod sketch;
pub mod topo_ref;

pub use block::{transform_block_child, BlockDef, BlockId};
pub use dag::{
    BooleanKind, DagError, DagNodeKind, EdgeModifySpec, ExtrudeOp, FeatureDag, FeatureNode,
    FeatureNodeId, PrimitiveSpec, RevolveAxis,
};
pub use document::{
    DocError, Document, DocumentMetadata, CURRENT_SCHEMA_VERSION, MIN_READER_VERSION,
};
pub use drafting::{LayoutMode, PaperLayout, PaperOrientation, PaperSize, ProjectionAngle};
pub use entity::{
    ColorRgba, Entity, EntityId, EntityKind, GeometryError, HatchPattern, Layer, LayerId, LineType,
    RationaleNote,
};
pub use sketch::{SketchData, SketchPlane, SketchSolveReport};
pub use topo_ref::{
    compute_topo_signature, HistoryEntry, HistoryMapping, HistoryTransition, TopoKind, TopoRef,
    TopoRole,
};

#[cfg(test)]
mod tests {
    use super::*;
    use dc_math::{approx_eq, Point2};

    #[test]
    fn paper_sizes_match_iso_216() {
        assert_eq!(PaperSize::A4.dimensions_mm(), (210.0, 297.0));
        assert_eq!(
            PaperSize::A3.oriented_mm(PaperOrientation::Landscape),
            (420.0, 297.0)
        );
        assert_eq!(PaperSize::A0.dimensions_mm(), (841.0, 1189.0));
    }

    #[test]
    fn document_defaults_and_geometry_validation() -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = Document::new("Uji");
        assert_eq!(doc.metadata.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(
            doc.metadata.projection_angle,
            ProjectionAngle::FirstAngleIsoSni
        );
        assert_eq!(doc.layer_count(), 1);

        let layer_id = doc.active_layer_id;
        // Degenerate zero-length line must fail
        let bad_line = EntityKind::Line2D {
            start: Point2::new(10.0, 10.0)?,
            end: Point2::new(10.0, 10.0)?,
        };
        assert!(doc
            .insert_entity_raw(EntityId::new(), layer_id, bad_line, None)
            .is_err());

        // Valid circle updates bbox cleanly
        let circle = EntityKind::Circle2D {
            center: Point2::new(50.0, 25.0)?,
            radius_mm: 10.0,
        };
        doc.insert_entity_raw(EntityId::new(), layer_id, circle, None)?;
        let bb = doc.bounding_box_2d().ok_or("missing bbox")?;
        assert!(approx_eq(bb.width(), 20.0));
        assert!(approx_eq(bb.height(), 20.0));
        Ok(())
    }
}
