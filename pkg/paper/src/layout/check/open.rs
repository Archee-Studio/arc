use std::collections::BTreeMap;

use crate::ink::flat::{Ink, P2, Path2};
use crate::ink::paper::Sheet;
use crate::layout::check::Told;
use crate::layout::check::clash::Page;
use crate::layout::check::stroke::{Soup, named, points};

const REACH: f64 = 0.8;
const LEAST: f64 = 0.5;
const SHOWN: usize = 3;

const HIDDEN: f64 = 1.5;

fn free(soup: &Soup, page: &Page, id: usize, at: P2) -> bool {
    if soup.touched(at, id, REACH) {
        return false;
    }
    let sized = page
        .rules
        .iter()
        .any(|rule| rule.ink == Ink::Dim && rule.gap(at) < HIDDEN);
    !sized && !page.plates.iter().any(|plate| plate.holds(at, HIDDEN))
}

fn side(a: P2, b: P2, p: P2) -> f64 {
    (b.x - a.x).mul_add(p.y - a.y, -((b.y - a.y) * (p.x - a.x)))
}

fn cuts(a: P2, b: P2, c: P2, d: P2) -> bool {
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

fn through(soup: &Soup, id: usize, path: &Path2) -> bool {
    let Path2::Line(a, b) = path else {
        return false;
    };
    let steps = (a.to(*b) / 2.0).ceil().max(1.0) as u32;
    let mut met = false;
    for step in 0..=steps {
        let at = a.mix(*b, f64::from(step) / f64::from(steps));
        soup.around(at, 2.0, |seg| {
            met |= seg.id != id
                && soup.joins(seg.id)
                && soup
                    .pens
                    .get(seg.id)
                    .is_some_and(|pen| pen.ink != Ink::Center)
                && cuts(*a, *b, seg.a, seg.b);
        });
    }
    met
}

pub(crate) fn open(sheet: &Sheet, soup: &Soup, out: &mut Vec<Told>) {
    let page = Page::of(&sheet.items);
    let mut found: BTreeMap<String, (usize, Vec<P2>)> = BTreeMap::new();
    for (id, pen) in soup.pens.iter().enumerate() {
        if pen.ink != Ink::Outline || pen.solid || pen.path.closed() {
            continue;
        }
        if matches!(pen.path, Path2::Arc { .. } | Path2::Ellipse { .. }) {
            continue;
        }
        if pen.path.length() < LEAST {
            continue;
        }
        if through(soup, id, &pen.path) {
            continue;
        }
        let pts = points(&pen.path);
        let (Some(first), Some(last)) = (pts.first(), pts.last()) else {
            continue;
        };
        for end in [*first, *last] {
            if free(soup, &page, id, end) {
                let name = named(sheet, end);
                let slot = found.entry(name).or_insert((0, Vec::new()));
                slot.0 += 1;
                if slot.1.len() < SHOWN {
                    slot.1.push(end);
                }
            }
        }
    }
    for (name, (count, at)) in found {
        let spots: Vec<String> = at
            .iter()
            .map(|p| format!("{:.0}, {:.0}", p.x, p.y))
            .collect();
        let what = if count == 1 {
            "an outline stroke ends in the open".to_owned()
        } else {
            format!("{count} outline strokes end in the open")
        };
        out.push(Told::fault(
            &name,
            format!(
                "{name}: {what}, near {} mm on the sheet; close it on the outline it should meet or remove it",
                spots.join("; ")
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::open;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Item, Sheet};
    use crate::layout::check::stroke::Soup;

    fn line(a: (f64, f64), b: (f64, f64)) -> Item {
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        })
    }

    fn told(items: Vec<Item>) -> Vec<String> {
        let mut sheet = Sheet::blank(1.0);
        sheet.items = items;
        let mut out = Vec::new();
        open(&sheet, &Soup::of(&sheet), &mut out);
        out.iter()
            .filter_map(|t| t.say().map(str::to_owned))
            .collect()
    }

    fn square(gap: f64) -> Vec<Item> {
        vec![
            line((0.0, 0.0), (40.0, 0.0)),
            line((40.0, 0.0), (40.0, 30.0)),
            line((40.0, 30.0), (0.0, 30.0)),
            line((0.0, 30.0), (0.0, gap)),
        ]
    }

    #[test]
    fn a_closed_outline_is_no_fault() {
        assert!(told(square(0.0)).is_empty());
    }

    #[test]
    fn an_outline_that_stops_short_is_a_fault() {
        let said = told(square(4.0));
        assert_eq!(said.len(), 1);
        assert!(
            said.iter()
                .all(|say| say.contains("2 outline strokes end in the open"))
        );
    }

    #[test]
    fn a_stroke_that_ends_on_the_side_of_another_is_no_fault() {
        let mut items = square(0.0);
        items.push(line((20.0, 0.0), (20.0, 30.0)));
        assert!(told(items).is_empty());
    }
}
