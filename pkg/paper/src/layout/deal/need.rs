use arc_kernel::solid::{Box3, V3};

use crate::layout::deal::span::same_axial_span;
use crate::layout::marks::Size;

const LEVEL: f64 = 1e-3;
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

pub(crate) fn needed(sizes: Vec<Size>, tails: &[Ends], reach: &Box3) -> Vec<Size> {
    let pitch = |size: &Size| match size {
        Size::Span {
            a,
            b,
            cut: false,
            base,
            ..
        } => (base.centres == (true, true) && floor((*a, *b), reach)).then_some((*a, *b)),
        _ => None,
    };
    let pitches: Vec<Ends> = sizes.iter().filter_map(pitch).collect();
    let base = |size: &Size| match size {
        Size::Span {
            a,
            b,
            value,
            cut: false,
            base,
            ..
        } => (base.centres == (false, false) && floor((*a, *b), reach)).then_some(*value),
        _ => None,
    };
    let bases = sizes.iter().filter_map(base);
    let long = bases.clone().fold(0.0, f64::max);
    let two = bases.clone().any(|value| value < long - LEVEL);
    let kept = |size: &Size| {
        let Size::Span {
            a, b, cut, base, ..
        } = size
        else {
            return true;
        };
        let own = (*a, *b);
        if tails.iter().any(|tail| same_axial_span(*tail, own)) {
            return true;
        }
        match (floor(own, reach), base.centres) {
            _ if *cut => false,
            (true, (true, true)) => !pitches.iter().any(|other| inside(own, *other)),
            (true, (false, false)) => !two || (*b - *a).size() < long - LEVEL,
            (true, _) | (false, (false, false)) => false,
            (false, _) => true,
        }
    };
    sizes.into_iter().filter(kept).collect()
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

    #[test]
    fn an_assembly_keeps_only_the_sizes_that_place_it() {
        let reach = Box3 {
            low: V3::new(0.0, 0.0, 0.0),
            high: V3::new(790.0, 474.0, 533.0),
        };
        let floor = |a: f64, b: f64, centres| {
            span(V3::new(a, 36.0, 0.0), V3::new(b, 36.0, 0.0), centres, false)
        };
        let at = |a: V3, b: V3, centres| span(a, b, centres, false);
        let tail = (V3::new(200.0, 400.0, 255.0), V3::new(200.0, 455.0, 255.0));
        let given = vec![
            floor(45.0, 92.5, (false, true)),
            floor(92.5, 395.0, (true, true)),
            floor(395.0, 697.5, (true, true)),
            floor(92.5, 697.5, (true, true)),
            floor(45.0, 745.0, (false, false)),
            at(
                V3::new(45.0, 0.0, 0.0),
                V3::new(45.0, 474.0, 0.0),
                (false, false),
            ),
            at(
                V3::new(200.0, 90.0, 255.0),
                V3::new(450.0, 90.0, 255.0),
                (true, true),
            ),
            at(
                V3::new(200.0, 90.0, 0.0),
                V3::new(200.0, 90.0, 255.0),
                (false, true),
            ),
            at(
                V3::new(300.0, 90.0, 503.0),
                V3::new(300.0, 90.0, 533.0),
                (false, false),
            ),
            at(tail.0, tail.1, (false, false)),
            span(
                V3::new(300.0, 90.0, 495.0),
                V3::new(450.0, 90.0, 495.0),
                (false, false),
                true,
            ),
        ];
        let kept: Vec<f64> = needed(given, &[tail], &reach)
            .iter()
            .filter_map(|size| match size {
                Size::Span { value, .. } => Some(*value),
                _ => None,
            })
            .collect();
        assert_eq!(kept, [605.0, 474.0, 250.0, 255.0, 55.0]);
    }
}
