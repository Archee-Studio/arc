use super::blend_with;
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::sheet::open::{Made, Piece};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ]
}

#[test]
fn override_split_drops_short_thin_slant_stub_and_keeps_main_line() {
    let camera = Camera::named("front").unwrap();
    let outer_ring = rect(-100.0, -20.0, 100.0, 120.0);
    let outer_box = Box2::around(outer_ring.iter().copied());
    let outer = Piece::with_corners(
        None,
        outer_ring.clone(),
        outer_ring,
        outer_box,
        camera,
        Vec::new(),
        "body".to_owned(),
    );
    let slit_ring = rect(-80.0, 4.2, 80.0, 29.7);
    let slit_box = Box2::around(slit_ring.iter().copied());
    let mut slit = Piece::with_corners(
        None,
        slit_ring.clone(),
        slit_ring,
        slit_box,
        camera,
        Vec::new(),
        "body".to_owned(),
    );
    slit.set_sliced(vec![true]);

    let slant = Path2::Line(P2::new(0.0, 0.0), P2::new(-19.72, 98.60));
    let blended = blend_with(&[outer, slit], &|idx, _| {
        if idx == 0 {
            Made {
                strokes: vec![Stroke {
                    ink: Ink::Thin,
                    path: slant.clone(),
                }],
                ..Made::default()
            }
        } else {
            Made::default()
        }
    });
    assert_eq!(blended.strokes.len(), 1);
    let kept = &blended.strokes[0].path;
    let len = kept.at(0.0).to(kept.at(1.0));
    assert!(
        len > 65.0,
        "expected main slant segment to survive, got {len}"
    );
}
