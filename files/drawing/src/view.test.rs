use arc_cad::{Ink, P2, Path2, Stroke};

use super::views;
use crate::ink::Drawing;

fn plate(low: P2, high: P2) -> Vec<Stroke> {
    let corners = [
        low,
        P2::new(high.x, low.y),
        high,
        P2::new(low.x, high.y),
        low,
    ];
    let lines = corners.windows(2).map(|pair| Stroke {
        ink: Ink::Outline,
        path: Path2::Line(pair[0], pair[1]),
    });
    lines.collect()
}

fn count(gap: f64, high: f64) -> usize {
    let foot = plate(P2::new(0.0, 0.0), P2::new(172.0, 21.0));
    let body = plate(P2::new(10.0, 21.0 + gap), P2::new(160.0, 21.0 + gap + high));
    let drawing = Drawing {
        strokes: foot.into_iter().chain(body).collect(),
        ..Drawing::default()
    };
    views(&drawing).len()
}

#[test]
fn a_hair_between_two_pieces_of_one_part_does_not_make_two_views() {
    assert_eq!(count(0.31, 150.0), 1);
    assert_eq!(count(3.0, 150.0), 2);
    assert_eq!(count(0.31, 5.0), 1);
    assert_eq!(count(0.8, 150.0), 2);
}
