use std::sync::Arc;

use crate::ink::flat::{Ink, P2, Path2, Stroke, near};
use crate::project::view::detail::clipped;

const SAME: f64 = 0.05;
const THICK: f64 = 0.7;
const SOFT: f64 = 1.0;
const STEP: f64 = 0.25;
const TURN: f64 = 0.3;
const LEAST: f64 = 3.0;
const ENDS: f64 = 0.1;
const PAST: f64 = 0.1;

type Owner = Option<Arc<str>>;

pub(crate) struct Face {
    pub(crate) owner: Arc<str>,
    pub(crate) rings: Vec<Vec<P2>>,
}

impl Face {
    fn gap(&self, p: P2) -> (f64, P2) {
        let mut best = (f64::MAX, P2::default());
        for ring in &self.rings {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let way = a.way(*b);
                let foot = p.dot(way) - a.dot(way);
                let gap = near(*a, *b, p);
                if gap < best.0 && (-PAST..a.to(*b) + PAST).contains(&foot) {
                    best = (gap, way);
                }
            }
        }
        best
    }
}

fn reach(stroke: &Stroke) -> Option<f64> {
    match (stroke.ink, &stroke.path) {
        (Ink::Outline, _) => Some(THICK),
        (Ink::Thin, Path2::Ellipse { .. } | Path2::Poly(_)) => Some(SOFT),
        _ => None,
    }
}

fn left(stroke: &Stroke, face: &Face) -> Option<Vec<Path2>> {
    let reach = reach(stroke)?;
    let long = stroke.path.length();
    let steps = (long / STEP).ceil().clamp(4.0, 4000.0);
    let count = (0_u32..).take_while(|step| f64::from(*step) <= steps);
    let seen: Vec<(f64, bool)> = count
        .map(|step| {
            let t = f64::from(step) / steps;
            let (gap, way) = face.gap(stroke.path.at(t));
            let own = stroke.path.at((t - 0.01).max(0.0)).way(stroke.path.at((t + 0.01).min(1.0)));
            (gap, own.dot(way.left()).abs() < TURN)
        })
        .collect();
    let hit = |own: &(f64, bool)| (SAME..reach).contains(&own.0);
    let (near, level) = (
        seen.iter().filter(|own| hit(own)).count(),
        seen.iter().filter(|own| hit(own) && own.1).count(),
    );
    let whole = near == seen.len();
    let run = f64::from(u32::try_from(near).unwrap_or(0)) * long / (steps + 1.0);
    if near == 0 || 10 * level < 9 * near || (run < LEAST && !whole) {
        return None;
    }
    let calm = seen.windows(2).all(|pair| match pair {
        [a, b] if hit(a) != hit(b) => {
            let inner = if hit(a) { a } else { b };
            inner.0 < reach - ENDS && inner.0 > SAME + ENDS
        }
        _ => true,
    });
    calm.then(|| clipped(&stroke.path, &|p| !(SAME..reach).contains(&face.gap(p).0)))
}

pub(crate) fn behind(strokes: Vec<Stroke>, owners: &[Owner], faces: &[Face]) -> (Vec<Stroke>, Vec<Owner>) {
    let mut out = Vec::with_capacity(strokes.len());
    let mut whose = Vec::with_capacity(strokes.len());
    for (index, stroke) in strokes.into_iter().enumerate() {
        let owner = owners.get(index).cloned().flatten();
        let own = faces.iter().filter(|face| owner.as_ref() == Some(&face.owner));
        let ink = stroke.ink;
        let kept = own.filter_map(|face| left(&stroke, face)).next();
        for path in kept.unwrap_or_else(|| vec![stroke.path]) {
            out.push(Stroke { ink, path });
            whose.push(owner.clone());
        }
    }
    (out, whose)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(ends: [(f64, f64); 2]) -> f64 {
        let at = |(x, y): (f64, f64)| P2::new(x, y);
        let ring = [(0.0, 0.0), (40.0, 0.0), (40.0, 10.0), (0.0, 10.0)].map(at);
        let face = Face { owner: Arc::from("box"), rings: vec![ring.to_vec()] };
        let stroke = Stroke { ink: Ink::Outline, path: Path2::Line(at(ends[0]), at(ends[1])) };
        let (out, _) = behind(vec![stroke], &[Some(Arc::from("box"))], &[face]);
        out.iter().map(|stroke| stroke.path.length()).sum()
    }

    #[test]
    fn an_edge_just_behind_the_cut_of_its_own_part_is_left_out() {
        assert!(kept([(0.0, -0.4), (40.0, -0.4)]) < 0.1);
        let past = kept([(0.0, -0.4), (90.0, -0.4)]);
        assert!((49.0..50.1).contains(&past), "{past}");
    }

    #[test]
    fn an_edge_that_leaves_the_cut_slowly_stays_whole() {
        let long = P2::new(0.0, -0.1).to(P2::new(40.0, -2.0));
        assert!((kept([(0.0, -0.1), (40.0, -2.0)]) - long).abs() < 1e-6);
    }
}
