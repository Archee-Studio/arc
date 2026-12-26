use super::Pack;
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::{Style, Written};
use crate::norm::Number;
use crate::sheet::View;
use crate::sheet::block::{Count, RingMemo};
use crate::sheet::ring::{Form, Stand};
use crate::sheet::side::Front;
use crate::standard::Margins;
use crate::tongue::Tongue;
use arc_design::{Library, design};

fn rect_view(name: &str, cell: (i32, i32), w: f64, h: f64) -> View {
    let corners = [
        P2::new(0.0, 0.0),
        P2::new(w, 0.0),
        P2::new(w, h),
        P2::new(0.0, h),
        P2::new(0.0, 0.0),
    ];
    let strokes = corners
        .windows(2)
        .map(|pair| Stroke {
            ink: Ink::Outline,
            path: Path2::Line(pair[0], pair[1]),
        })
        .collect();
    View {
        name: name.to_owned(),
        camera: Camera::named("front").unwrap(),
        strokes,
        shades: Vec::new(),
        cut: Vec::new(),
        centers: Vec::new(),
        sizes: Vec::new(),
        title: None,
        cell,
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
    }
}

#[test]
fn raw_fits_rejects_views_larger_than_paper() {
    let views = vec![
        rect_view("front", (0, 0), 900.0, 600.0),
        rect_view("left", (0, 1), 500.0, 600.0),
    ];
    let src = "arc 0.1.0\npart m { body = cylinder { d = 20 mm, length = 10 mm } }\n".to_owned();
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    let (built, _) = design(&library, None).unwrap();
    let root = &built.root;
    let front = Front {
        root,
        rows: Vec::new(),
        from: 1,
        many: true,
    };
    let count = Count {
        all: 0,
        from: 1,
        listed: false,
        last: Vec::new(),
    };
    let written = Written::new(root);
    let rings = RingMemo::default();
    let pack = Pack {
        views: &views,
        tags: &[],
        front: Some(&front),
        margins: Margins::read(root),
        written: &written,
        style: Style::read(root, &mut Vec::new()),
        turn: 0.0,
        rows: &[10.0],
        form: Form::new(Stand::Shelf, Number::USUAL),
        tongue: Tongue::read(root, &mut Vec::new()),
        count: &count,
        asm: false,
        rings: &rings,
        fills: None,
    };
    let a0 = ("A0", 1189.0, 841.0);
    assert!(!pack.raw_fits(a0, 1.0));
    assert!(pack.raw_fits(a0, 0.5));
}
