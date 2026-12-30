use std::collections::BTreeMap;

use crate::ink::flat::{Ink, P2, Path2, near};
use crate::ink::paper::Sheet;
use crate::layout::check::Told;
use crate::layout::check::stroke::{Found, Soup};

const CLOSE: f64 = 0.7;
const APART: f64 = 0.03;
const LONG: f64 = 3.0;
const TURN: f64 = 0.07;
const STEP: f64 = 0.5;
const AXIS: f64 = 0.3;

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

pub(crate) fn beside(sheet: &Sheet, soup: &Soup, out: &mut Vec<Told>) {
    let mut runs: BTreeMap<(usize, usize), (f64, P2)> = BTreeMap::new();
    for seg in &soup.segs {
        let Some(pen) = soup.pens.get(seg.id) else {
            continue;
        };
        if pen.ink != Ink::Outline || pen.solid {
            continue;
        }
        let long = seg.a.to(seg.b);
        let steps = (long / STEP).ceil().max(1.0) as u32;
        let each = long / f64::from(steps);
        for step in 0..steps {
            let at = seg.a.mix(seg.b, (f64::from(step) + 0.5) / f64::from(steps));
            let mut hit: Vec<usize> = Vec::new();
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
                    && !hit.contains(&other.id)
                {
                    hit.push(other.id);
                }
            });
            for id in hit {
                let slot = runs.entry((seg.id, id)).or_insert((0.0, at));
                slot.0 += each;
            }
        }
    }
    let mut found = Found::default();
    for ((first, second), (length, at)) in runs {
        if length > LONG && !round(soup, first, second) {
            found.add(sheet, at);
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
            out[0]
                .say()
                .is_some_and(|say| say.contains("in view front"))
        );
    }
}
