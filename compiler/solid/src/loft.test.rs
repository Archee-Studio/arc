use super::{LoftSection, LoftSpec, ShellSpec, offset_outline_inward, shell_outline_body};
use crate::outline::Outline;
use crate::vector::{Pose, V3};

#[test]
fn offset_outline_inward_shrinks_rectangle_by_exact_wall() {
    let outer = Outline::polygon(&[(-20.0, -10.0), (20.0, -10.0), (20.0, 10.0), (-20.0, 10.0)]);
    let inner = offset_outline_inward(&outer, 2.5).unwrap();
    let (low, high) = inner.bounds();
    assert!((low.0 + 17.5).abs() < 1e-9);
    assert!((high.0 - 17.5).abs() < 1e-9);
    assert!((low.1 + 7.5).abs() < 1e-9);
    assert!((high.1 - 7.5).abs() < 1e-9);
}

#[test]
fn shell_outline_body_keeps_wall_and_opens_requested_face() {
    let outer = Outline::polygon(&[(-15.0, -15.0), (15.0, -15.0), (15.0, 15.0), (-15.0, 15.0)]);
    let body = shell_outline_body(
        &outer,
        30.0,
        &ShellSpec {
            thickness: 2.0,
            open_faces: vec!["end".to_owned()],
        },
        "box",
    )
    .unwrap();
    assert!(body.contains(V3::new(1.0, 0.0, 0.0)));
    assert!(!body.contains(V3::new(15.0, 0.0, 0.0)));
    assert!(!body.contains(V3::new(29.0, 0.0, 0.0)));
    assert!(body.contains(V3::new(15.0, 14.0, 0.0)));
}

#[test]
fn multi_section_loft_produces_aligned_rings() {
    let spec = LoftSpec {
        sections: vec![
            LoftSection {
                pose: Pose::shift(V3::new(0.0, 0.0, 0.0)),
                profile: Outline::circle(0.0, 0.0, 15.0),
            },
            LoftSection {
                pose: Pose::shift(V3::new(0.0, 0.0, 25.0)),
                profile: Outline::polygon(&[
                    (-12.0, -10.0),
                    (12.0, -10.0),
                    (12.0, 10.0),
                    (-12.0, 10.0),
                ]),
            },
            LoftSection {
                pose: Pose::shift(V3::new(0.0, 0.0, 50.0)),
                profile: Outline::circle(0.0, 0.0, 8.0),
            },
        ],
        closed: false,
        smooth: true,
        samples_per_seg: 4,
        ring_points: 24,
    };
    let rings = spec.rings_3d(0.2).unwrap();
    assert_eq!(rings.len(), 9);
    assert!(rings.iter().all(|r| r.len() == 24));
}

#[test]
fn loft_validate_rejects_nonfinite_pose_basis() {
    let pose = Pose {
        x: V3::new(f64::NAN, 0.0, 0.0),
        ..Pose::default()
    };
    let spec = LoftSpec {
        sections: vec![
            LoftSection {
                pose,
                profile: Outline::circle(0.0, 0.0, 10.0),
            },
            LoftSection {
                pose: Pose::shift(V3::Z * 10.0),
                profile: Outline::circle(0.0, 0.0, 10.0),
            },
        ],
        closed: false,
        smooth: false,
        samples_per_seg: 1,
        ring_points: 12,
    };
    assert_eq!(spec.validate(), Err(super::LoftError::NonFinite));
}
