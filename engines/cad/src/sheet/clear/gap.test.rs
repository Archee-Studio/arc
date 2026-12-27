use std::f64::consts::FRAC_PI_4;

use super::Knockout;
use crate::flat::{Box2, P2};
use crate::paper::{Dim, Hatch, Item};
use crate::sheet::plan::space_rows;

fn middle(points: impl Iterator<Item = P2>) -> Option<P2> {
    Box2::around(points).map(|area| area.low.mix(area.high, 0.5))
}

#[test]
fn a_gap_in_the_hatch_always_holds_its_text() {
    let area = Box2 {
        low: P2::new(-20.0, -80.0),
        high: P2::new(120.0, 80.0),
    };
    let ring = [
        area.low,
        P2::new(area.high.x, area.low.y),
        area.high,
        P2::new(area.low.x, area.high.y),
    ];
    let dim = |value: f64| {
        Item::Dim(Dim {
            a: P2::new(0.0, 0.0),
            b: P2::new(100.0, 0.0),
            line: P2::new(0.0, 0.0),
            turn: 0.0,
            label: format!("\u{2300}{value}"),
            value,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        })
    };
    let mut items = vec![
        Item::Hatch(Hatch {
            loops: vec![ring.iter().map(|p| (*p, 0.0)).collect()],
            turn: FRAC_PI_4,
            gap: 2.5,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        }),
        dim(100.0),
        dim(30.0),
        dim(50.0),
    ];
    space_rows(&mut items, 3.5, area);
    let texts: Vec<P2> = Knockout::from_items(&items)
        .holes
        .iter()
        .filter_map(|quad| middle(quad.iter().copied()))
        .collect();
    let gaps: Vec<P2> = items
        .iter()
        .filter_map(|item| match item {
            Item::Hatch(hatch) => hatch.loops.get(1..),
            _ => None,
        })
        .flatten()
        .filter_map(|ring| middle(ring.iter().map(|(p, _)| *p)))
        .collect();
    assert_eq!((texts.len(), gaps.len()), (3, 3));
    for gap in &gaps {
        assert!(texts.iter().any(|text| text.to(*gap) < 1e-6), "{gap:?}");
    }
}
