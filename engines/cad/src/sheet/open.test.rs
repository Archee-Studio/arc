use arc_solid::{Box3, V3};

use super::stepped;
use crate::camera::Camera;
use crate::flat::P2;

#[test]
fn stepped_section_planes_follow_camera_basis() {
    let reach = Box3 {
        low: V3::new(0.0, -40.0, -20.0),
        high: V3::new(120.0, 40.0, 60.0),
    };
    let points = [
        P2::new(0.0, 15.0),
        P2::new(50.0, 15.0),
        P2::new(50.0, -10.0),
        P2::new(120.0, -10.0),
    ];
    let angle = 30.0_f64.to_radians();
    let (c, s) = (angle.cos(), angle.sin());
    let rotated = Camera {
        right: V3::new(c, s, 0.0),
        up: V3::new(0.0, 0.0, 1.0),
        toward: V3::new(s, -c, 0.0),
    };
    for name in ["front", "top", "left"] {
        let camera = Camera::named(name).unwrap();
        let pieces = stepped(&points, &reach, &camera);
        assert_eq!(pieces.len(), 2, "{name}");
        for (piece, wanted_y) in pieces.iter().zip([15.0, -10.0]) {
            let plane = piece.plane.unwrap();
            assert!((plane.toward - camera.toward).size() < 1e-9, "{name}");
            assert!(
                (plane.toward.dot(plane.at) - (-wanted_y)).abs() < 1e-9,
                "{name}: got {}, want {}",
                plane.toward.dot(plane.at),
                -wanted_y
            );
        }
    }
    let pieces = stepped(&points, &reach, &rotated);
    assert_eq!(pieces.len(), 2);
    for (piece, wanted_y) in pieces.iter().zip([15.0, -10.0]) {
        let plane = piece.plane.unwrap();
        assert!((plane.toward.dot(plane.at) - (-wanted_y)).abs() < 1e-9);
    }
}

#[test]
fn section_path_error_example_parses_cleanly() {
    let load = |section_path: &str| {
        let src = format!(
            "arc 0.1.0\npart asm {{\n  cad = {{ section_path = {section_path} }}\n  body = cylinder {{ d = 40 mm, length = 80 mm }}\n}}\n"
        );
        let lib = arc_design::Library::load("test", &|_| Some(src.clone())).unwrap();
        arc_design::design(&lib, None).unwrap().0.root
    };
    let bad = load("[[0 mm, 0 mm], [440 mm, 0 mm], [440 mm, 250 mm]]");
    let err = super::route(&bad).unwrap_err();
    assert!(err.contains("odd"), "{err}");
    let example = err
        .split_once("section_path = ")
        .map(|(_, rest)| rest)
        .expect("error must include copy-pasteable section_path example");
    let fixed = load(example);
    let parsed = super::route(&fixed).unwrap().unwrap();
    assert_eq!(parsed.len(), 4);
}
