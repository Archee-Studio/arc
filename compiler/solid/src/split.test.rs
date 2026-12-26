use super::{MoldHalf, PartingSplit, SplitError};
use crate::body::{Body, Leaf, overlap};
use crate::outline::Outline;
use crate::shape::Shape;
use crate::vector::{Pose, V3};

fn block(x: f64, y: f64, z: f64) -> Body {
    Body {
        path: "part".to_owned(),
        leaves: vec![Leaf::new(
            "part.box",
            Shape::Extrude {
                outline: Outline::polygon(&[
                    (-y * 0.5, -z * 0.5),
                    (y * 0.5, -z * 0.5),
                    (y * 0.5, z * 0.5),
                    (-y * 0.5, z * 0.5),
                ]),
                length: x,
            },
            Pose::default(),
        )],
    }
}

#[test]
fn parting_split_partitions_strictly_and_blocks_do_not_overlap() {
    let part = block(40.0, 30.0, 20.0);
    let split = PartingSplit::split(&part, V3::Z, Some(0.0)).unwrap();
    let low = V3::new(20.0, 0.0, -5.0);
    let high = V3::new(20.0, 0.0, 5.0);
    assert_eq!(split.classify(low), Some(MoldHalf::Core));
    assert_eq!(split.classify(high), Some(MoldHalf::Cavity));
    assert_eq!(split.classify(V3::new(20.0, 0.0, 0.0)), None);
    assert!(split.core.body.contains(low));
    assert!(!split.cavity.body.contains(low));
    assert!(split.cavity.body.contains(high));
    assert!(!split.core.body.contains(high));
    assert_eq!(overlap(&split.core.body, &split.cavity.body, 0.05), None);
    let (core_mold, cavity_mold) = split.mold_blocks(10.0).unwrap();
    assert_eq!(overlap(&core_mold, &cavity_mold, 0.05), None);
    assert!(!core_mold.contains(low));
    assert!(core_mold.contains(V3::new(20.0, 0.0, -15.0)));
    assert!(!cavity_mold.contains(high));
    assert!(cavity_mold.contains(V3::new(20.0, 0.0, 15.0)));
    assert!(split.verify_draft_clearance(5).passed);
}

#[test]
fn parting_split_rejects_outside_plane() {
    let part = block(40.0, 30.0, 20.0);
    assert_eq!(
        PartingSplit::split(&part, V3::Z, Some(25.0)),
        Err(SplitError::PlaneOutsideBounds)
    );
}

#[test]
fn mold_blocks_preserve_existing_core_suffix_in_body_path() {
    let mut part = block(40.0, 30.0, 20.0);
    part.path = "bracket.core".to_owned();
    let split = PartingSplit::split(&part, V3::Z, Some(0.0)).unwrap();
    let (core_mold, cavity_mold) = split.mold_blocks(10.0).unwrap();
    assert_eq!(core_mold.path, "bracket.core.core_mold");
    assert_eq!(cavity_mold.path, "bracket.core.cavity_mold");
}
