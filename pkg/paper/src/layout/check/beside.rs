use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

use crate::ink::flat::{Ink, P2, Path2, near};
use crate::ink::paper::Sheet;
use crate::layout::check::Told;
use crate::layout::check::stroke::{Found, Soup, points};

const CLOSE: f64 = 0.7;
const APART: f64 = 0.03;
const LONG: f64 = 3.0;
const TURN: f64 = 0.07;
const STEP: f64 = 0.5;
const AXIS: f64 = 0.3;
const ON: f64 = 0.02;
const SEEN: f64 = 0.2;
const EVEN: f64 = 0.15;

fn unit(a: P2, b: P2) -> P2 {
    a.way(b)
}

fn parallel(a: P2, b: P2, c: P2, d: P2) -> bool {
    let (u, v) = (unit(a, b), unit(c, d));
    u.x.mul_add(v.y, -(u.y * v.x)).abs() < TURN
}

fn center(path: &Path2) -> Option<(P2, Option<P2>)> {
    match path {
        Path2::Arc { center, .. } => Some((*center, None)),
        Path2::Ellipse { center, major, .. } => Some((*center, Some(*major))),
        _ => None,
    }
}

fn round(soup: &Soup, first: usize, second: usize) -> bool {
    let (Some(a), Some(b)) = (soup.pens.get(first), soup.pens.get(second)) else {
        return false;
    };
    let (Some((c, m)), Some((d, n))) = (center(&a.path), center(&b.path)) else {
        return false;
    };
    let same = match (m, n) {
        (Some(m), Some(n)) => parallel(P2::new(0.0, 0.0), m, P2::new(0.0, 0.0), n),
        (None, None) => true,
        _ => false,
    };
    same && c.to(d) < AXIS
}

fn full(path: &Path2) -> bool {
    matches!(path, Path2::Arc { sweep, .. } if sweep.abs() > TAU - TURN)
}

struct Run {
    long: f64,
    at: P2,
    low: f64,
    high: f64,
}

fn whose(sheet: &Sheet, soup: &Soup, id: usize, at: P2) -> BTreeSet<String> {
    let own = soup.segs.iter().filter(|seg| seg.id == id);
    let foot = own
        .map(|seg| {
            let t = (at.dot(unit(seg.a, seg.b)) - seg.a.dot(unit(seg.a, seg.b))) / seg.a.to(seg.b).max(1e-9);
            seg.a.mix(seg.b, t.clamp(0.0, 1.0))
        })
        .min_by(|a, b| a.to(at).total_cmp(&b.to(at)));
    let on = |path: &Path2| {
        let points = points(path);
        foot.is_some_and(|p| points.windows(2).any(|pair| matches!(pair, [a, b] if near(*a, *b, p) < ON)))
    };
    let parts = sheet.parts.iter().filter(|part| part.paths.iter().any(on));
    parts.map(|part| part.part.clone()).collect()
}

fn doubled(sheet: &Sheet, soup: &Soup, (first, second): (usize, usize), run: &Run) -> bool {
    let even = run.low > SEEN && run.high - run.low < EVEN;
    let rings = [first, second].iter().all(|id| soup.pens.get(*id).is_some_and(|pen| full(&pen.path)));
    (even || rings) && run.long > LONG && !round(soup, first, second) && {
        let (one, two) = (whose(sheet, soup, first, run.at), whose(sheet, soup, second, run.at));
        !one.is_disjoint(&two) || one.is_empty() && two.is_empty()
    }
}

pub(crate) fn beside(sheet: &Sheet, soup: &Soup, out: &mut Vec<Told>) {
    let mut runs: BTreeMap<(usize, usize), Run> = BTreeMap::new();
    for seg in &soup.segs {
        let Some(pen) = soup.pens.get(seg.id) else {
            continue;
        };
        if pen.ink != Ink::Outline || pen.solid {
            continue;
        }
        let long = seg.a.to(seg.b);
        let steps = crate::layout::check::stroke::steps((long / STEP).ceil().max(1.0));
        let each = long / f64::from(steps);
        for step in 0..steps {
            let at = seg.a.mix(seg.b, (f64::from(step) + 0.5) / f64::from(steps));
            let mut hit: Vec<(usize, f64)> = Vec::new();
            soup.around(at, CLOSE, |other| {
                let gap = near(other.a, other.b, at);
                let Some(known) = soup.pens.get(other.id) else {
                    return;
                };
                if other.id > seg.id
                    && known.ink == Ink::Outline
                    && !known.solid
                    && (APART..CLOSE).contains(&gap)
                    && parallel(seg.a, seg.b, other.a, other.b)
                {
                    match hit.iter_mut().find(|(id, _)| *id == other.id) {
                        Some((_, known)) => *known = known.min(gap),
                        None => hit.push((other.id, gap)),
                    }
                }
            });
            for (id, gap) in hit {
                let slot = runs.entry((seg.id, id)).or_insert(Run { long: 0.0, at, low: gap, high: gap });
                slot.long += each;
                slot.low = slot.low.min(gap);
                slot.high = slot.high.max(gap);
            }
        }
    }
    let mut found = Found::default();
    for (pair, run) in runs {
        if doubled(sheet, soup, pair, &run) {
            found.add(sheet, run.at);
        }
    }
    found.tell(
        out,
        "two outline strokes run beside each other closer than 0.7 mm",
        "pairs of outline strokes run beside each other closer than 0.7 mm",
        "draw one stroke",
    );
}

#[cfg(test)]
mod tests {
    use super::beside;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Item, Sheet};
    use crate::layout::check::stroke::Soup;

    fn line(a: (f64, f64), b: (f64, f64)) -> Item {
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        })
    }

    fn told(items: Vec<Item>) -> usize {
        let mut sheet = Sheet::blank(1.0);
        sheet.items = items;
        let mut out = Vec::new();
        beside(&sheet, &Soup::of(&sheet), &mut out);
        out.len()
    }

    #[test]
    fn two_strokes_half_a_millimetre_apart_are_a_fault() {
        assert_eq!(
            told(vec![
                line((0.0, 0.0), (40.0, 0.0)),
                line((0.0, 0.5), (40.0, 0.5))
            ]),
            1
        );
    }

    #[test]
    fn two_strokes_two_millimetres_apart_are_no_fault() {
        assert_eq!(
            told(vec![
                line((0.0, 0.0), (40.0, 0.0)),
                line((0.0, 2.0), (40.0, 2.0))
            ]),
            0
        );
    }

    #[test]
    fn a_short_overlap_is_no_fault() {
        assert_eq!(
            told(vec![
                line((0.0, 0.0), (40.0, 0.0)),
                line((38.0, 0.5), (60.0, 0.5))
            ]),
            0
        );
    }

    fn ring(at: (f64, f64), radius: f64) -> Item {
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Arc {
                center: P2::new(at.0, at.1),
                radius,
                from: 0.0,
                sweep: std::f64::consts::TAU,
            },
        })
    }

    #[test]
    fn rings_about_one_axis_are_no_fault() {
        assert_eq!(
            told(vec![ring((50.0, 50.0), 10.0), ring((50.0, 50.0), 10.5)]),
            0
        );
    }

    #[test]
    fn rings_about_two_axes_close_together_are_a_fault() {
        assert_eq!(
            told(vec![ring((50.0, 50.0), 10.0), ring((50.4, 50.0), 10.0)]),
            1
        );
    }

    #[test]
    fn the_note_names_the_view() {
        let mut sheet = Sheet::blank(1.0);
        sheet.items = vec![line((0.0, 0.0), (40.0, 0.0)), line((0.0, 0.5), (40.0, 0.5))];
        sheet.views = vec![("front".to_owned(), [-5.0, -5.0, 50.0, 20.0])];
        let mut out = Vec::new();
        beside(&sheet, &Soup::of(&sheet), &mut out);
        assert!(
            out.first()
                .and_then(crate::layout::check::Told::say)
                .is_some_and(|say| say.contains("in view front"))
        );
    }
}
