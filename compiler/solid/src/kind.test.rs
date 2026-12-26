use std::f64::consts::TAU;

use super::{FeatureKind, compact_kinds};
use crate::body::{Leaf, Trim};
use crate::curve::Curve;
use crate::outline::Outline;
use crate::shape::Shape;
use crate::vector::{Pose, V3};

#[test]
fn plain_kind_skips_serialization_and_defaults_on_read() {
    let shape = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
        length: 5.0,
    };
    let leaf = Leaf::new("p", shape.clone(), Pose::default());
    let bytes = arc_syntax::store::write(&leaf).unwrap_or_default();
    assert!(!bytes.windows(4).any(|w| w == b"kind"));
    assert!(!bytes.windows(10).any(|w| w == b"edge_kinds"));
    let back: Option<Leaf> = arc_syntax::store::read(&bytes).ok();
    assert_eq!(
        back.as_ref().map(|item| item.kind),
        Some(FeatureKind::Plain)
    );

    let trim = Trim {
        shape: shape.clone(),
        pose: Pose::default(),
        kind: FeatureKind::Plain,
    };
    let trim_bytes = arc_syntax::store::write(&trim).unwrap_or_default();
    assert!(!trim_bytes.windows(4).any(|w| w == b"kind"));
    let trim_back: Option<Trim> = arc_syntax::store::read(&trim_bytes).ok();
    assert_eq!(
        trim_back.as_ref().map(|item| item.kind),
        Some(FeatureKind::Plain)
    );

    let tagged_trim = Trim {
        shape,
        pose: Pose::default(),
        kind: FeatureKind::Chamfer,
    };
    let tagged_bytes = arc_syntax::store::write(&tagged_trim).unwrap_or_default();
    assert!(tagged_bytes.windows(7).any(|w| w == b"chamfer"));
    let tagged_back: Option<Trim> = arc_syntax::store::read(&tagged_bytes).ok();
    assert_eq!(
        tagged_back.as_ref().map(|item| item.kind),
        Some(FeatureKind::Chamfer)
    );
    assert!(compact_kinds(vec![FeatureKind::Plain, FeatureKind::Plain]).is_empty());
}

#[test]
fn tagged_edges_and_silhouettes_preserve_provenance() {
    let shape = Shape::Turn {
        outline: Outline::polygon(&[
            (0.0, 0.0),
            (0.0, 8.0),
            (2.0, 10.0),
            (20.0, 10.0),
            (20.0, 0.0),
        ]),
        sweep: TAU,
    };
    let leaf = Leaf::new("rod", shape, Pose::default()).with_edge_kinds(vec![
        FeatureKind::Plain,
        FeatureKind::Chamfer,
        FeatureKind::Plain,
        FeatureKind::Plain,
        FeatureKind::Plain,
    ]);
    let edges = leaf.tagged_edges();
    let chamfer_rings: Vec<_> = edges
        .iter()
        .filter(|item| item.kind == FeatureKind::Chamfer)
        .collect();
    let plain_rings: Vec<_> = edges
        .iter()
        .filter(|item| item.kind == FeatureKind::Plain)
        .collect();
    assert_eq!(chamfer_rings.len(), 2);
    assert_eq!(plain_rings.len(), 1);

    let silhouettes = leaf.tagged_silhouettes(V3::Z);
    let chamfer_lines = silhouettes
        .iter()
        .filter(|item| {
            item.kind == FeatureKind::Chamfer && matches!(item.curve, Curve::Line { .. })
        })
        .count();
    let plain_lines = silhouettes
        .iter()
        .filter(|item| item.kind == FeatureKind::Plain && matches!(item.curve, Curve::Line { .. }))
        .count();
    assert!(chamfer_lines >= 2);
    assert!(plain_lines >= 2);
    assert_eq!(leaf.edges().len(), edges.len());
}

#[test]
fn trims_propagate_feature_kind_to_child_leaves() {
    let shape = Shape::Extrude {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
        length: 5.0,
    };
    let trim = Trim {
        shape: shape.clone(),
        pose: Pose::default(),
        kind: FeatureKind::Draft,
    };
    let leaf = Leaf::new("body", shape, Pose::default()).trimmed(&[trim]);
    assert_eq!(leaf.trims.len(), 1);
    assert_eq!(leaf.trims[0].kind, FeatureKind::Draft);
    assert!(
        leaf.trims[0]
            .tagged_edges()
            .iter()
            .all(|edge| edge.kind == FeatureKind::Draft)
    );
}
