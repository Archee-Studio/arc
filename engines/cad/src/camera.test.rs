use arc_solid::V3;

use super::{Camera, VIEWS};

fn assert_orthonormal_rhs(cam: Camera, label: &str) {
    assert!((cam.right.size() - 1.0).abs() < 1e-12, "{label}: |right|");
    assert!((cam.up.size() - 1.0).abs() < 1e-12, "{label}: |up|");
    assert!((cam.toward.size() - 1.0).abs() < 1e-12, "{label}: |toward|");
    assert!(cam.right.dot(cam.up).abs() < 1e-12, "{label}: right.up");
    assert!(
        cam.right.dot(cam.toward).abs() < 1e-12,
        "{label}: right.toward"
    );
    assert!(cam.up.dot(cam.toward).abs() < 1e-12, "{label}: up.toward");
    let cross = cam.right.cross(cam.up);
    assert!(
        (cross - cam.toward).size() < 1e-12,
        "{label}: right x up != toward"
    );
}

#[test]
fn all_named_views_are_orthonormal_right_handed() {
    for name in VIEWS {
        let cam = Camera::named(name).unwrap();
        assert_orthonormal_rhs(cam, name);
    }
    assert!(Camera::named("unknown").is_none());
}

#[test]
fn back_view_opposes_front_and_projects_right_handed() {
    let front = Camera::named("front").unwrap();
    let back = Camera::named("back").unwrap();
    assert!((back.toward + front.toward).size() < 1e-12);
    assert!((back.right + front.right).size() < 1e-12);
    assert!((back.up - front.up).size() < 1e-12);
    assert_orthonormal_rhs(back, "back");
}

#[test]
fn iso_quadrants_cover_four_upper_octants() {
    let cases = [
        ("iso_sw", V3::new(-1.0, -1.0, 1.0)),
        ("iso_se", V3::new(1.0, -1.0, 1.0)),
        ("iso_ne", V3::new(1.0, 1.0, 1.0)),
        ("iso_nw", V3::new(-1.0, 1.0, 1.0)),
    ];
    for (name, dir) in cases {
        let cam = Camera::named(name).unwrap();
        assert_orthonormal_rhs(cam, name);
        assert!((cam.toward - dir.unit()).size() < 1e-12, "{name}");
    }
    assert_eq!(Camera::named("iso"), Camera::named("iso_sw"));
}

#[test]
fn looking_from_handles_oblique_and_pole_directions() {
    let oblique = [
        (V3::new(2.0, -3.0, 1.5), V3::Z),
        (V3::new(-0.7, 1.2, -0.4), V3::new(0.1, 0.2, 1.0)),
        (V3::new(0.0, 0.0, 1.0), V3::Z),
        (V3::new(0.0, 0.0, -1.0), V3::Z),
        (V3::new(1e-8, 0.0, 1.0), V3::Z),
        (V3::new(0.0, -1e-8, -1.0), V3::Z),
        (V3::new(0.0, 0.0, 1.0), V3::X),
        (V3::new(3.0, 4.0, 0.0), V3::new(0.0, 0.0, 0.0)),
    ];
    for (i, (dir, up)) in oblique.into_iter().enumerate() {
        let cam = Camera::looking_from(dir, up).unwrap();
        assert_orthonormal_rhs(cam, &format!("case_{i}"));
        assert!((cam.toward - dir.unit()).size() < 1e-12);
    }
    assert!((Camera::looking_from(V3::Z, V3::Z).unwrap().up - V3::Y).size() < 1e-12);
    assert!((Camera::looking_from(-V3::Z, V3::Z).unwrap().up + V3::Y).size() < 1e-12);
    assert!((Camera::looking_from(V3::Z, V3::X).unwrap().up - V3::X).size() < 1e-12);
    assert!(Camera::looking_from(V3::new(0.0, 0.0, 0.0), V3::Z).is_none());
    assert!(Camera::looking_from(V3::new(f64::NAN, 1.0, 0.0), V3::Z).is_none());
    assert!(Camera::looking_from(V3::new(f64::INFINITY, 0.0, 0.0), V3::Z).is_none());
}
