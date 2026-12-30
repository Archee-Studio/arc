use crate::ink::flat::P2;
use crate::ink::paper::{ARROW, Anchor, Item, Lead, wide};
use crate::layout::marks::Frame;
use crate::project::hatch::clear::Label;
use crate::project::view::level::pool::Span;
use crate::project::view::level::{DESCENT, GAP, TEXT, words};
use crate::project::view::lines::Center;

const SAYS: [&str; 2] = ["Max", "Min"];
const RISE: [f64; 2] = [10.0, 4.5];
const RUN: [f64; 2] = [5.0, 8.0];
const APART: f64 = 4.0;
const EDGE: f64 = 3.0;
const LEAST: f64 = 30.0;
const GRID: [f64; 7] = [0.0, 1.0 / 6.0, 2.0 / 6.0, 0.5, 4.0 / 6.0, 5.0 / 6.0, 1.0];

fn long() -> f64 {
    SAYS.iter().map(|text| wide(text, TEXT)).fold(0.0, f64::max)
}

pub(super) fn found(
    (from, to): Span,
    (high, low): (f64, f64),
    scale: f64,
    dry: &dyn Fn(P2) -> bool,
) -> Option<[(P2, P2); 2]> {
    let [run, drop] = RUN.map(|own| own / scale);
    let [rise, step] = RISE.map(|own| own / scale);
    let (word, edge) = (long() / scale, EDGE / scale);
    let second = run + word + APART / scale;
    let whole = second + word;
    let tall = rise + (TEXT + 2.0) / scale;
    if to - from < LEAST / scale {
        return None;
    }
    let open = |left: f64| {
        GRID.iter().all(|x| {
            let spot = |y: &f64| P2::new(whole.mul_add(*x, left), tall.mul_add(*y, high + edge / 10.0));
            GRID.iter().all(|y| dry(spot(y)))
        })
    };
    let spare = to - from - whole - 2.0 * edge;
    let place = |part: f64| spare.mul_add(part, from + edge);
    let left = [0.5, 0.35, 0.65, 0.2, 0.8, 0.05, 0.95].into_iter().map(place);
    let left = left.into_iter().find(|left| spare >= 0.0 && open(*left))?;
    let knee = |x: f64, up: f64| P2::new(left + x, high + up);
    Some([
        (P2::new(left, high), knee(run, rise)),
        (P2::new(left + second - drop, low), knee(second, step)),
    ])
}

pub(super) fn label(centers: &[Center], frame: &Frame) -> Option<Label> {
    let shelves = centers.iter().filter_map(|center| match center {
        Center::Level { shelf, .. } => *shelf,
        _ => None,
    });
    let mut items = Vec::new();
    for ((tip, knee), text) in shelves.zip(SAYS) {
        let path = frame.path(&crate::ink::flat::Path2::Line(tip, knee));
        let (tip, knee) = (path.at(0.0), path.at(1.0));
        items.push(Item::Lead(Lead {
            points: vec![tip, knee, knee.shift(wide(text, TEXT), 0.0)],
            dot: false,
            arrow: ARROW,
        }));
        items.push(words(knee.shift(0.0, GAP + DESCENT), text, Anchor::Left));
    }
    (!items.is_empty()).then(|| Label::new(vec![(0.0, items)]))
}

#[cfg(test)]
mod tests {
    use super::found;

    #[test]
    fn the_words_stand_in_a_dry_window() {
        let shelves = found((0.0, 50.0), (10.0, 2.0), 1.0, &|p| p.y > 10.0);
        assert!(shelves.is_some_and(|own| own.iter().all(|(tip, knee)| tip.y < knee.y)));
    }

    #[test]
    fn a_rod_in_the_window_keeps_them_beside_it() {
        assert!(found((0.0, 50.0), (10.0, 2.0), 1.0, &|p| (p.x - 25.0).abs() > 6.0).is_none());
        assert!(found((0.0, 20.0), (10.0, 2.0), 1.0, &|_| true).is_none());
    }
}
