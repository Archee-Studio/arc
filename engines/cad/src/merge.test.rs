use super::merge;
use crate::flat::{Ink, P2, Path2, Stroke};

#[test]
fn degenerate_line_never_swallows_real_lines() {
    let line = |a: P2, b: P2| Stroke {
        ink: Ink::Outline,
        path: Path2::Line(a, b),
    };
    let strokes = vec![
        line(P2::new(5.0, 5.0), P2::new(5.0, 5.0)),
        line(P2::new(5.0, 5.0), P2::new(5.0005, 5.0)),
        line(P2::new(0.0, 0.0), P2::new(100.0, 0.0)),
        line(P2::new(0.0, 40.0), P2::new(0.0, 120.0)),
        line(P2::new(20.0, 10.0), P2::new(80.0, 70.0)),
    ];
    let out = merge(&strokes);
    assert_eq!(out.len(), 3, "{out:?}");
}
