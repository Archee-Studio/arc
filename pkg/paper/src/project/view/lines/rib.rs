use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::view::lines::NEAR;

const REACH_FROM: f64 = 0.6;
const REACH_TO: f64 = 1.6;
const SLIM: f64 = 0.7;
const SKEW: f64 = 1e-3;
const BALANCE: f64 = 0.1;
const LONG: f64 = 4.0;
const HIDDEN: f64 = 0.6;

struct Edge {
    side: f64,
    from: f64,
    to: f64,
}

fn edges(at: P2, way: P2, strokes: &[Stroke]) -> Vec<Edge> {
    let across = way.left();
    strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Outline)
        .filter_map(|stroke| {
            let Path2::Line(p, q) = stroke.path else {
                return None;
            };
            let off = |v: P2| P2::new(v.x - at.x, v.y - at.y);
            let (s, t) = (off(p).dot(across), off(q).dot(across));
            let (u, v) = (off(p).dot(way), off(q).dot(way));
            ((s - t).abs() < SKEW).then(|| Edge {
                side: f64::midpoint(s, t),
                from: u.min(v),
                to: u.max(v),
            })
        })
        .collect()
}

fn hidden(found: &[Edge], from: f64, to: f64) -> bool {
    let mut spans: Vec<(f64, f64)> = found
        .iter()
        .filter(|edge| edge.side.abs() < NEAR)
        .map(|edge| (edge.from.max(from), edge.to.min(to)))
        .filter(|(a, b)| b > a)
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut covered = 0.0;
    let mut end = from;
    for (a, b) in spans {
        covered += (b - a.max(end)).max(0.0);
        end = end.max(b);
    }
    covered > HIDDEN * (to - from)
}

pub(super) fn reach(at: P2, r: f64, strokes: &[Stroke]) -> [f64; 4] {
    [P2::new(1.0, 0.0), P2::new(0.0, 1.0), P2::new(-1.0, 0.0), P2::new(0.0, -1.0)].map(|way| {
        let found = edges(at, way, strokes);
        let mut best = r;
        for a in found.iter().filter(|e| e.side > NEAR && e.side < r * SLIM) {
            for b in found.iter().filter(|e| e.side < -NEAR) {
                let half = a.side;
                let start = a.from.max(b.from);
                let end = a.to.min(b.to);
                let rooted = start > r * REACH_FROM && start < r * REACH_TO;
                let level = (a.side + b.side).abs() < BALANCE * half;
                if rooted && level && end - start > LONG * half {
                    best = best.max(end);
                }
            }
        }
        if best > r && hidden(&found, r, best) {
            return r;
        }
        best
    })
}
