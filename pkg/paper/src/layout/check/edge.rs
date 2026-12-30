use crate::ink::flat::{Ink, P2, near, sampled};
use crate::ink::paper::{Item, Sheet};
use crate::layout::check::Told;
use crate::layout::check::clash::Page;
use crate::layout::check::stroke::{Found, Soup};

const REACH: f64 = 0.5;
const STEP: f64 = 0.4;
const LEAST: f64 = 1.0;
const TEXT: f64 = 1.0;

fn bordered(soup: &Soup, at: P2) -> bool {
    let mut hit = false;
    soup.around(at, REACH, |seg| {
        hit |= soup
            .pens
            .get(seg.id)
            .is_some_and(|pen| matches!(pen.ink, Ink::Outline | Ink::Thin) && !pen.solid)
            && near(seg.a, seg.b, at) <= REACH;
    });
    hit
}

fn bare(soup: &Soup, page: &Page, ring: &[P2]) -> Vec<P2> {
    let mut runs = Vec::new();
    let mut length = 0.0;
    let mut start: Option<P2> = None;
    let mut close = |length: &mut f64, start: &mut Option<P2>| {
        if let Some(at) = start.take()
            && *length > LEAST
        {
            runs.push(at);
        }
        *length = 0.0;
    };
    let mut ring = ring.to_vec();
    ring.extend(ring.first().copied());
    for pair in ring.windows(2) {
        let [a, b] = *pair else { continue };
        let steps = crate::layout::check::stroke::steps((a.to(b) / STEP).ceil().max(1.0));
        for step in 0..steps {
            let at = a.mix(b, (f64::from(step) + 0.5) / f64::from(steps));
            if bordered(soup, at) || page.plates.iter().any(|plate| plate.holds(at, TEXT)) {
                close(&mut length, &mut start);
            } else {
                start.get_or_insert(at);
                length += a.to(b) / f64::from(steps);
            }
        }
    }
    close(&mut length, &mut start);
    runs
}

pub(crate) fn edges(sheet: &Sheet, soup: &Soup, out: &mut Vec<Told>) {
    let page = Page::of(&sheet.items);
    let mut found = Found::default();
    for item in &sheet.items {
        let Item::Hatch(hatch) = item else { continue };
        for ring in &hatch.loops {
            for at in bare(soup, &page, &sampled(ring, 24)) {
                found.add(sheet, at);
            }
        }
    }
    found.tell(
        out,
        "a hatched face has no outline or break line along its border",
        "stretches of a hatched border have no outline or break line",
        "draw the outline of the cut face or its break line",
    );
}

#[cfg(test)]
mod tests {
    use super::edges;
    use crate::ink::flat::{Ink, P2, Path2, Stroke};
    use crate::ink::paper::{Hatch, Item, Sheet};
    use crate::layout::check::stroke::Soup;

    type Side = ((f64, f64), (f64, f64));

    fn told(sides: &[Side]) -> usize {
        let ring = vec![
            (P2::new(0.0, 0.0), 0.0),
            (P2::new(40.0, 0.0), 0.0),
            (P2::new(40.0, 30.0), 0.0),
            (P2::new(0.0, 30.0), 0.0),
        ];
        let mut sheet = Sheet::blank(1.0);
        sheet.items.push(Item::Hatch(Hatch {
            loops: vec![ring],
            turn: 0.785,
            gap: 3.0,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        }));
        for (a, b) in sides {
            sheet.items.push(Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
            }));
        }
        let mut out = Vec::new();
        edges(&sheet, &Soup::of(&sheet), &mut out);
        out.len()
    }

    const SIDES: [Side; 4] = [
        ((0.0, 0.0), (40.0, 0.0)),
        ((40.0, 0.0), (40.0, 30.0)),
        ((40.0, 30.0), (0.0, 30.0)),
        ((0.0, 30.0), (0.0, 0.0)),
    ];

    #[test]
    fn a_hatched_face_with_an_outline_all_round_is_no_fault() {
        assert_eq!(told(&SIDES), 0);
    }

    #[test]
    fn a_hatched_face_with_a_side_missing_is_a_fault() {
        assert_eq!(told(&SIDES[..3]), 1);
    }
}
