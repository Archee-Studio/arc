use super::super::PART;
use super::slide_numbers;
use crate::clash::clashes;
use crate::flat::{Ink, P2};
use crate::paper::{Anchor, Dim, Item, Lead, Sheet, Sign, Tag, Words};

fn number(text: &str, at: P2) -> Item {
    Item::Sign(Box::new(Sign {
        name: PART,
        at,
        turn: 0.0,
        parts: Vec::new(),
        tags: vec![Tag {
            name: "NUMBER",
            words: Words {
                at: P2::new(0.0, 0.0),
                text: text.to_owned(),
                height: 7.0,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Dim,
            },
        }],
        leads: vec![Lead {
            points: vec![P2::new(at.x + 20.0, at.y + 60.0), P2::new(at.x + 6.0, at.y)],
            dot: true,
            arrow: 3.5,
        }],
        code: None,
        grid: None,
        layer: None,
    }))
}

fn sheet(number_at: f64) -> Sheet {
    let mut sheet = Sheet::blank(1.0);
    sheet.items = vec![
        Item::Dim(Dim {
            a: P2::new(100.0, 100.0),
            b: P2::new(200.0, 100.0),
            line: P2::new(100.0, 60.0),
            turn: 0.0,
            label: "100".to_owned(),
            value: 100.0,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        }),
        number("48", P2::new(number_at, 75.0)),
    ];
    sheet
}

#[test]
fn a_number_a_size_line_runs_through_slides_clear_with_its_leader() {
    let mut sheet = sheet(100.0);
    assert_eq!(clashes(&sheet).len(), 1, "{:?}", clashes(&sheet));
    slide_numbers(&mut sheet);
    assert!(clashes(&sheet).is_empty(), "{:?}", clashes(&sheet));
    let Some(Item::Sign(sign)) = sheet.items.last() else {
        panic!("the number stays a sign");
    };
    let points = &sign.leads[0].points;
    assert!((points[0].x - 120.0).abs() < 1e-9 && (points[1].x - sign.at.x - 6.0).abs() < 1e-9);
}

#[test]
fn a_number_in_the_clear_stays_where_it_is() {
    let mut sheet = sheet(70.0);
    let before = sheet.items.clone();
    slide_numbers(&mut sheet);
    assert_eq!(sheet.items, before);
}
