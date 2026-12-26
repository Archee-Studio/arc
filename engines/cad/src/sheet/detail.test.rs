use super::details;
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::Item;
use crate::sheet::View;
use crate::sheet::lines::{self, Center};
use arc_design::{Library, design};

#[test]
fn parent_callout_and_detail_boundary_emit_thin_ink() {
    let src = r#"arc 0.1.0
part shaft {
  neck = cylinder { d = 10 mm, length = 8 mm }
  cad = { details = [{ of = "neck", scale = 2 }] }
}
"#;
    let lib = Library::load("detail.arcl", &|_| Some(src.to_owned())).unwrap();
    let (made, _) = design(&lib, None).unwrap();
    let camera = Camera::named("front").unwrap();
    let mut views = vec![View {
        name: "front".to_owned(),
        camera,
        strokes: vec![Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-10.0, 0.0), P2::new(10.0, 0.0)),
        }],
        shades: Vec::new(),
        cut: Vec::new(),
        centers: Vec::new(),
        sizes: Vec::new(),
        title: None,
        cell: (0, 0),
        planes: Vec::new(),
        at: None,
        scale: None,
        fold: None,
        tips: Vec::new(),
        traces: Vec::new(),
        owners: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    }];
    let wrong = details(&made.root, &mut views, 1);
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(views.len(), 2);
    let ring = views[0]
        .centers
        .iter()
        .find(|c| matches!(c, Center::Ring { .. }))
        .expect("expected parent detail callout ring");
    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };
    let drawn = lines::draw(&mut std::iter::once(ring), &frame);
    let callout = drawn
        .iter()
        .find_map(|item| match item {
            Item::Stroke(s)
                if matches!(s.path, Path2::Arc { sweep, .. } if (sweep - std::f64::consts::TAU).abs() < 1e-6) =>
            {
                Some(s.ink)
            }
            _ => None,
        })
        .expect("expected parent callout circle stroke");
    assert_eq!(callout, Ink::Thin);
    let detail_boundary = views[1]
        .strokes
        .iter()
        .find_map(|s| match s.path {
            Path2::Arc { sweep, .. } if (sweep - std::f64::consts::TAU).abs() < 1e-6 => Some(s.ink),
            _ => None,
        })
        .expect("expected zoomed detail boundary circle");
    assert_eq!(detail_boundary, Ink::Thin);
    assert!(views[1].strokes.iter().any(|s| s.ink == Ink::Outline));
}
