use std::collections::BTreeSet;
use std::rc::Rc;

use arc_geom::Point;

use super::joined;
use crate::rolled::flat::{Flat, Shape};

fn line(name: &str, a: [f64; 2], b: [f64; 2]) -> Flat {
    Flat {
        top: 0,
        nested: false,
        handle: Rc::from(name),
        shape: Shape::Straight,
        points: vec![Point::new(a[0], a[1]), Point::new(b[0], b[1])],
    }
}

fn parts(all: &[Flat]) -> BTreeSet<BTreeSet<String>> {
    let sets = joined(all, &[]).into_iter();
    sets.map(|own| own.handles.iter().map(ToString::to_string).collect())
        .collect()
}

#[test]
fn any_order_of_lines_gives_the_same_parts_and_no_line_twice() {
    let mut all = vec![
        line("a1", [0.0, 0.0], [10.0, 0.0]),
        line("a2", [10.0, 0.0], [10.0, 5.0]),
        line("a3", [10.0, 5.0], [0.0, 5.0]),
        line("a4", [0.0, 5.0], [0.0, 0.0]),
        line("b1", [3.0, 5.0], [3.0, 9.0]),
        line("b2", [3.0, 9.0], [6.0, 9.0]),
        line("b3", [6.0, 9.0], [6.0, 5.0]),
        line("c1", [20.0, 0.0], [30.0, 0.0]),
    ];
    let wanted = parts(&all);
    assert_eq!(wanted.len(), 3);
    assert_eq!(wanted.iter().map(BTreeSet::len).sum::<usize>(), all.len());
    for turn in 1..all.len() {
        all.rotate_left(turn);
        assert_eq!(parts(&all), wanted);
        all.reverse();
        assert_eq!(parts(&all), wanted);
    }
}
