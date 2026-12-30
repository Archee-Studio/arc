use arc_kernel::solid::{Box3, V3};

use crate::layout::deal::span::same_axial_span;
use crate::layout::marks::Size;

const LEVEL: f64 = 1e-3;
const CHOSEN: f64 = 0.02;
const MOST: f64 = 0.9;
const SHORT: f64 = 0.2;
const WAYS: [V3; 3] = [V3::X, V3::Y, V3::Z];

type Ends = (V3, V3);

fn floor((a, b): Ends, reach: &Box3) -> bool {
    let way = (b - a).unit();
    WAYS.into_iter().any(|face| {
        let low = reach.low.dot(face);
        way.dot(face).abs() < LEVEL
            && (a.dot(face) - low).abs() < LEVEL
            && (b.dot(face) - low).abs() < LEVEL
    })
}

pub(crate) fn grounded(a: V3, b: V3, reach: &Box3) -> bool {
    floor((a, b), reach)
}

fn inside((a, b): Ends, (c, d): Ends) -> bool {
    let way = (d - c).unit();
    let long = (d - c).size();
    (b - a).cross(way).size() < LEVEL
        && (b - a).size() < long - LEVEL
        && [a, b].iter().all(|p| {
            let at = (*p - c).dot(way);
            at > -LEVEL && at < long + LEVEL
        })
}

fn whole(value: f64) -> bool {
    (value - value.round()).abs() < CHOSEN
}

fn plain(size: &Size) -> Option<(Ends, f64, (bool, bool))> {
    match size {
        Size::Span {
            a,
            b,
            value,
            cut: false,
            base,
            ..
        } if !base.stated => Some(((*a, *b), *value, base.centres)),
        _ => None,
    }
}

fn outer(size: &Size, way: V3) -> Option<(Ends, f64)> {
    let ((a, b), value, centres) = plain(size)?;
    let along = (b - a).cross(way).size() < LEVEL;
    (along && centres == (false, false)).then_some(((a, b), value))
}

fn housing(found: &[Size], (long, reach): (f64, &Box3), way: V3) -> Option<Vec<usize>> {
    let each = || {
        let spans = found.iter().enumerate();
        let spans = spans.filter_map(|(index, size)| Some((index, outer(size, way)?)));
        spans.filter(|(_, (ends, _))| !floor(*ends, reach))
    };
    let ends = |(a, b): Ends| (a.dot(way).min(b.dot(way)), a.dot(way).max(b.dot(way)));
    for (one, (low, first)) in each() {
        for (two, (high, second)) in each() {
            let meet = (ends(low).1 - ends(high).0).abs() < LEVEL;
            let full = (first + second - long).abs() < CHOSEN;
            if meet && full && whole(first) && whole(second) {
                return Some(vec![one, two]);
            }
        }
    }
    if whole(long) {
        return None;
    }
    let near = |value: f64| whole(value) && value < long && value > MOST * long;
    let one = each().filter(|(_, (_, value))| near(*value));
    let one = one.max_by(|a, b| a.1.1.total_cmp(&b.1.1))?;
    Some(vec![one.0])
}

fn feet(found: &[Size], reach: &Box3) -> Vec<bool> {
    let mut kept = vec![true; found.len()];
    let on: Vec<(usize, Ends, f64, (bool, bool))> = found
        .iter()
        .enumerate()
        .filter_map(|(index, size)| {
            let (own, value, centres) = plain(size)?;
            floor(own, reach).then_some((index, own, value, centres))
        })
        .collect();
    let mut drop = |index: usize| {
        if let Some(slot) = kept.get_mut(index) {
            *slot = false;
        }
    };
    let long = on.iter().filter(|own| own.3 == (true, true));
    let long = long.max_by(|a, b| a.2.total_cmp(&b.2));
    let long = long.map(|(_, (a, b), ..)| (*b - *a).unit());
    for way in WAYS {
        let row = || {
            let own = on.iter();
            own.filter(move |(_, (a, b), ..)| (*b - *a).cross(way).size() < LEVEL)
        };
        let pitches = || row().filter(|own| own.3 == (true, true));
        let total = pitches().max_by(|a, b| a.2.total_cmp(&b.2));
        let Some(total) = total else {
            row()
                .filter(|own| !whole(own.2))
                .for_each(|own| drop(own.0));
            continue;
        };
        let steps = || pitches().filter(|own| inside(own.1, total.1));
        let split = steps().count() > 1 && steps().all(|own| whole(own.2));
        if split {
            drop(total.0);
        } else {
            steps().for_each(|own| drop(own.0));
        }
        if !split && !whole(total.2) {
            drop(total.0);
        }
        let ends = || row().filter(|own| own.3.0 != own.3.1);
        let main = long.is_some_and(|long| long.cross(way).size() < LEVEL);
        let near = |own: &(usize, Ends, f64, (bool, bool))| whole(own.2) && own.2 < SHORT * total.2;
        let shown = main && ends().count() > 0 && ends().all(near);
        let bases = || row().filter(|own| own.3 == (false, false));
        if shown && split {
            ends().skip(1).for_each(|own| drop(own.0));
        }
        if !shown {
            ends().for_each(|own| drop(own.0));
        }
        let closed = main && !split;
        let odd = bases().filter(|own| closed || !whole(own.2));
        odd.for_each(|own| drop(own.0));
    }
    kept
}

pub(crate) fn needed(
    found: Vec<Size>,
    known: &mut Vec<Size>,
    tails: &[Ends],
    (reach, lying): (&Box3, bool),
) -> Vec<Size> {
    let mut kept = feet(&found, reach);
    for (slot, size) in kept.iter_mut().zip(&found) {
        let Size::Span {
            a,
            b,
            value,
            cut,
            base,
            ..
        } = size
        else {
            continue;
        };
        let own = (*a, *b);
        if tails.iter().any(|tail| same_axial_span(*tail, own)) {
            *slot = whole(*value);
        } else if !floor(own, reach) || *cut {
            let axes = base.centres == (true, true);
            let height = base.centres == (false, true) && whole(*value);
            *slot = !cut && (axes || height);
        }
    }
    for way in WAYS {
        let long = reach.size().dot(way);
        let all =
            |size: &Size| outer(size, way).is_some_and(|(_, value)| (value - long).abs() < LEVEL);
        if !known.iter().any(all) {
            continue;
        }
        if let Some(better) = housing(&found, (long, reach), way) {
            known.retain(|size| !all(size));
            for index in better {
                if let Some(slot) = kept.get_mut(index) {
                    *slot = true;
                }
            }
        } else if lying && way == V3::X {
            for size in known.iter_mut().filter(|size| all(size)) {
                if let Size::Span { base, .. } = size {
                    base.lying = true;
                }
            }
        }
    }
    let pairs = found.into_iter().zip(kept);
    pairs
        .filter_map(|(size, keep)| keep.then_some(size))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::marks::Base;

    fn span(a: V3, b: V3, centres: (bool, bool), cut: bool) -> Size {
        let value = (b - a).size();
        Size::Span {
            a,
            b,
            around: Box3 { low: a, high: b },
            label: format!("{value}"),
            value,
            cut,
            base: Base {
                centres,
                ..Base::default()
            },
        }
    }

    fn shown(given: Vec<Size>, known: &mut Vec<Size>, tail: Ends, reach: &Box3) -> Vec<f64> {
        let value = |size: &Size| match size {
            Size::Span { value, .. } => Some(*value),
            _ => None,
        };
        let kept = needed(given, known, &[tail], (reach, false));
        known.iter().chain(&kept).filter_map(value).collect()
    }

    fn row(marks: &[f64]) -> Vec<Size> {
        let at = |x: f64| V3::new(x, 36.0, 0.0);
        let last = marks.len() - 1;
        let mut out = Vec::new();
        for (index, pair) in marks.windows(2).enumerate() {
            if let [a, b] = *pair {
                let centres = (index > 0, index + 1 < last);
                out.push(span(at(a), at(b), centres, false));
            }
        }
        if let [first, second, .., third, fourth] = *marks {
            out.push(span(at(first), at(fourth), (false, false), false));
            if marks.len() > 4 {
                out.push(span(at(second), at(third), (true, true), false));
            }
        }
        out
    }

    #[test]
    fn an_assembly_keeps_only_chosen_sizes_that_place_it() {
        let reach = Box3 {
            low: V3::new(0.0, 0.0, 0.0),
            high: V3::new(790.0, 474.0, 533.0),
        };
        let tail = (V3::new(200.0, 400.0, 255.0), V3::new(200.0, 455.0, 255.0));
        let height = |z: f64, centres| {
            let (a, b) = (V3::new(200.0, 90.0, 0.0), V3::new(200.0, 90.0, z));
            span(a, b, centres, false)
        };
        let mut given = row(&[45.0, 92.5, 395.0, 697.5, 745.0]);
        given.push(height(255.0, (false, true)));
        given.push(height(158.57, (false, true)));
        given.push(span(tail.0, tail.1, (false, false), false));
        let kept = shown(given, &mut Vec::new(), tail, &reach);
        assert_eq!(kept, [605.0, 255.0, 55.0]);
        let two = shown(
            row(&[0.0, 30.0, 492.0, 522.0]),
            &mut Vec::new(),
            tail,
            &reach,
        );
        assert_eq!(two, [30.0, 462.0, 30.0]);
        let three = row(&[0.0, 72.0, 372.0, 672.0, 744.0]);
        let three = shown(three, &mut Vec::new(), tail, &reach);
        assert_eq!(three, [72.0, 300.0, 300.0, 744.0]);
    }

    #[test]
    fn a_housing_stands_in_for_an_odd_whole_size() {
        let reach = Box3 {
            low: V3::new(0.0, 0.0, 0.0),
            high: V3::new(1003.4, 549.0, 726.0),
        };
        let tail = (V3::default(), V3::default());
        let z = |a: f64, b: f64| {
            let (a, b) = (V3::new(40.0, 9.0, a), V3::new(40.0, 9.0, b));
            span(a, b, (false, false), false)
        };
        let x = |b: f64| {
            let (a, b) = (V3::new(0.0, 9.0, 300.0), V3::new(b, 9.0, 300.0));
            span(a, b, (false, false), false)
        };
        let mut known = vec![x(1003.4), z(0.0, 726.0)];
        let given = vec![x(938.0), z(0.0, 670.0), z(670.0, 726.0)];
        assert_eq!(shown(given, &mut known, tail, &reach), [938.0, 670.0, 56.0]);
    }
}
