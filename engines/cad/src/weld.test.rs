use super::*;
use crate::flat::Ink;

fn stroke(path: Path2) -> Stroke {
    Stroke {
        ink: Ink::Outline,
        path,
    }
}

#[test]
fn near_ends_meet_exactly() {
    let mut strokes = vec![
        stroke(Path2::Line(P2::new(0.0, 0.0), P2::new(9.998, 0.0))),
        stroke(Path2::Line(P2::new(10.0, 0.002), P2::new(10.0, 8.0))),
        stroke(Path2::Arc {
            center: P2::new(10.0, 10.0),
            radius: 2.0,
            from: -PI / 2.0 + 0.001,
            sweep: 1.0,
        }),
    ];
    weld(&mut strokes);
    let at = |index: usize, t: f64| strokes.get(index).map(|s| s.path.at(t));
    assert_eq!(at(0, 1.0), Some(P2::new(10.0, 0.0)));
    assert_eq!(at(1, 0.0), Some(P2::new(10.0, 0.0)));
    let gap = at(1, 1.0).zip(at(2, 0.0)).map(|(a, b)| a.to(b));
    assert!(gap.is_some_and(|gap| gap < 1e-12), "{gap:?}");
}
