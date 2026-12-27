use super::Space;
use crate::flat::{Box2, P2};
use crate::paper::{Anchor, Item, Lead, Sign, Tag};
use crate::signs::draw::{line, words};

fn lead(points: Vec<P2>) -> Lead {
    Lead {
        points,
        dot: false,
        arrow: 0.0,
    }
}

fn framed(at: P2) -> Item {
    Item::Sign(Box::new(Sign {
        name: "DATUM",
        at,
        parts: vec![
            line((0.0, 0.0), (20.0, 0.0)),
            line((20.0, 0.0), (20.0, 7.0)),
            line((20.0, 7.0), (0.0, 7.0)),
            line((0.0, 7.0), (0.0, 0.0)),
        ],
        tags: vec![Tag {
            name: "LETTER",
            words: words(P2::new(2.0, 2.0), "A", Anchor::Left),
        }],
        turn: 0.0,
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    }))
}

#[test]
fn a_leader_through_a_frame_costs_more_than_a_long_way_round() {
    let space = Space::new(&[framed(P2::new(0.0, 0.0))]);
    let through = [P2::new(14.0, -10.0), P2::new(14.0, 20.0)];
    let round = [
        P2::new(14.0, -10.0),
        P2::new(40.0, -10.0),
        P2::new(40.0, 20.0),
    ];
    let cost = |points: &[P2]| space.crossed(points, 1.0).unwrap();
    assert!(cost(&through) > cost(&round) + 100.0);
}

#[test]
fn a_leader_that_crosses_a_leader_costs_and_a_frame_keeps_off_it() {
    let space = Space::new(&[Item::Lead(lead(vec![
        P2::new(0.0, 0.0),
        P2::new(30.0, 0.0),
    ]))]);
    let across = [P2::new(15.0, -10.0), P2::new(15.0, 10.0)];
    assert!(space.crossed(&across, 1.0).unwrap() >= 40.0);
    let area = |y: f64| Box2 {
        low: P2::new(5.0, y),
        high: P2::new(25.0, y + 7.0),
    };
    assert!(space.room(area(-3.0), 1.0).unwrap() > 100.0 + space.room(area(5.0), 1.0).unwrap());
}
