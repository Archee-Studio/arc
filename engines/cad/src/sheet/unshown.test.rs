use arc_design::{Library, design};
use arc_solid::V3;

use super::blind;
use crate::camera::Camera;
use crate::sheet::View;
use crate::sheet::block::list;
use crate::sight::Plane;

fn empty_view(name: &str, camera: &str, planes: Vec<(Plane, Option<arc_solid::Box3>)>) -> View {
    View {
        name: name.to_owned(),
        camera: Camera::named(camera).unwrap(),
        strokes: Vec::new(),
        shades: Vec::new(),
        cut: Vec::new(),
        centers: Vec::new(),
        sizes: Vec::new(),
        title: None,
        cell: (0, 0),
        planes,
        at: None,
        scale: None,
        fold: None,
        tips: Vec::new(),
        traces: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        owners: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    }
}

#[test]
fn blind_falls_back_when_tips_len_mismatches_or_all_sections_clear_part() {
    let src = r#"
arc 0.1.0

part inner {
  shape = block { length = 20 mm, width = 20 mm, height = 20 mm }
}

part asm {
  hidden = inner {}
}
"#;
    let library = Library::load("test", &|_| Some(src.to_owned())).unwrap();
    let (made, mut bodies) = design(&library, None).unwrap();
    bodies[0].leaves[0].pose = arc_solid::Pose::shift(V3::new(0.0, 100.0, 100.0));
    bodies[0].leaves[0].bounds = bodies[0].leaves[0]
        .shape
        .bounds()
        .moved(&bodies[0].leaves[0].pose);
    let (_, tags, _) = list(&made.root, &bodies);
    assert_eq!(tags.len(), 1);
    let tag = &tags[0];

    let mut short_views = vec![empty_view("front", "front", Vec::new())];
    blind(std::slice::from_ref(tag), &mut short_views, &bodies);
    assert_eq!(short_views[0].tips.len(), bodies.len());
    assert!(tag.area(&short_views[0].tips) > 0.0);

    let clear_front = Plane {
        at: V3::new(0.0, 0.0, 0.0),
        toward: Camera::named("front").unwrap().toward,
    };
    let clear_top = Plane {
        at: V3::new(0.0, 0.0, 0.0),
        toward: Camera::named("top").unwrap().toward,
    };
    let mut cleared = vec![
        empty_view("section_front", "front", vec![(clear_front, None)]),
        empty_view("section_top", "top", vec![(clear_top, None)]),
    ];
    blind(std::slice::from_ref(tag), &mut cleared, &bodies);
    assert!(
        cleared.iter().any(|v| tag.area(&v.tips) > 0.0),
        "fallback must still attach a faint tip when every section clears the body"
    );
}
