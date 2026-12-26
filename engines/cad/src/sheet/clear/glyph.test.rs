use super::drawn_glyph_struck;
use crate::clash::Page;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{ARROW, Anchor, Dim, Item, Lead, Sign, Tag, Words};
use crate::sheet::clear::Desk;

fn balloon_sign(center: P2, label: &str) -> Item {
    Item::Sign(Box::new(Sign {
        name: "PART",
        at: center,
        turn: 0.0,
        parts: vec![Item::Stroke(Stroke {
            ink: Ink::Frame,
            path: Path2::Line(P2::new(-6.0, 0.0), P2::new(6.0, 0.0)),
        })],
        tags: vec![Tag {
            name: "ITEM",
            words: Words {
                at: P2::new(0.0, 1.5),
                text: label.to_owned(),
                height: 7.0,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Dim,
            },
        }],
        leads: vec![Lead {
            points: vec![P2::new(center.x, center.y - 20.0), center.shift(-6.0, 0.0)],
            dot: false,
            arrow: ARROW,
        }],
        code: None,
        grid: None,
        layer: None,
    }))
}

fn dim_300(line_y: f64) -> Dim {
    Dim {
        a: P2::new(10.0, 100.0),
        b: P2::new(160.0, 100.0),
        line: P2::new(85.0, line_y),
        turn: 0.0,
        label: "300".to_owned(),
        value: 300.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    }
}

#[test]
fn glyph_check_catches_balloon_24_overlapping_dim_300() {
    let sign = balloon_sign(P2::new(85.0, 110.0), "24");
    let dim = Item::Dim(dim_300(120.0));
    assert!(
        Page::of(std::slice::from_ref(&dim)).struck(&Page::of(std::slice::from_ref(&sign))) < 1e-3
    );
    assert!(
        drawn_glyph_struck(std::slice::from_ref(&dim), std::slice::from_ref(&sign)) >= 1.0,
        "expected glyph collision between dim 300 and balloon 24"
    );
}

#[test]
fn desk_clears_dim_300_away_from_top_rail_balloon_24() {
    let outline = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(0.0, 100.0), P2::new(200.0, 100.0)),
    });
    let dim = Item::Dim(dim_300(120.0));
    let desk = Desk {
        items: vec![outline, dim],
        labels: Vec::new(),
    };
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 100.0),
    };
    let near = |drawn: &[Item]| {
        let _ = drawn;
        vec![balloon_sign(P2::new(85.0, 110.0), "24")]
    };
    let out = |drawn: &[Item]| {
        let _ = drawn;
        vec![balloon_sign(P2::new(85.0, 150.0), "24")]
    };
    let settled = desk.either((area, 10.0), (&near, &out));
    let (signs, drawn): (Vec<Item>, Vec<Item>) = settled
        .into_iter()
        .partition(|item| matches!(item, Item::Sign(_)));
    assert_eq!(
        drawn_glyph_struck(&drawn, &signs),
        0.0,
        "settled sheet still has balloon/dim glyph overlap"
    );
}
