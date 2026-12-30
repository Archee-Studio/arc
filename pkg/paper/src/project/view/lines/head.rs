use crate::ink::flat::{P2, Path2, Stroke};
use crate::project::view::lines::NEAR;

pub(super) fn rests(ends: (P2, P2), r: f64, strokes: &[Stroke]) -> bool {
    let (a, b) = ends;
    let way = a.way(b);
    let side = way.left();
    let off = |p: P2, to: P2| P2::new(p.x - to.x, p.y - to.y);
    [a, b].into_iter().any(|end| {
        strokes.iter().any(|stroke| {
            let Path2::Line(p, q) = stroke.path else {
                return false;
            };
            let (u, v) = (off(p, end).dot(way), off(q, end).dot(way));
            let (s, t) = (off(p, end).dot(side), off(q, end).dot(side));
            u.abs() < NEAR && v.abs() < NEAR && s.min(t) < -r * 0.9 && s.max(t) > r * 0.9
        })
    })
}
