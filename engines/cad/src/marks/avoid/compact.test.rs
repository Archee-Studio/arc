use std::f64::consts::FRAC_PI_2;

use super::compact;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Item, Words};

fn h_dim(x0: f64, x1: f64, y_anchor: f64, y_line: f64, label: &str) -> Item {
    Item::Dim(Dim {
        a: P2::new(x0, y_anchor),
        b: P2::new(x1, y_anchor),
        line: P2::new(x0, y_line),
        turn: 0.0,
        label: label.to_owned(),
        value: (x1 - x0).abs(),
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    })
}

fn dim_y(item: &Item) -> f64 {
    let Item::Dim(dim) = item else {
        panic!("expected dim");
    };
    dim.line.y
}

fn dim_x(item: &Item) -> f64 {
    let Item::Dim(dim) = item else {
        panic!("expected dim");
    };
    dim.line.x
}

#[test]
fn sparse_twenty_mm_gap_compacts_to_row_pitch() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 100.0),
    };
    let mut items = vec![
        h_dim(20.0, 80.0, 100.0, 110.0, "60"),
        h_dim(20.0, 140.0, 100.0, 130.0, "120"),
    ];
    compact(&mut items, &[], (area, 10.0));
    let gap = dim_y(&items[1]) - dim_y(&items[0]);
    assert!(
        (7.0..=12.0).contains(&gap),
        "expected compacted gap in 7..=12 mm, got {gap}"
    );
    assert!((gap - 10.0).abs() < 1e-6, "expected 10.0 mm gap, got {gap}");
}

#[test]
fn three_sparse_rows_cascade_inward_on_vertical_stack() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 120.0),
    };
    let v_dim = |y0: f64, y1: f64, x_line: f64, label: &str| {
        Item::Dim(Dim {
            a: P2::new(0.0, y0),
            b: P2::new(0.0, y1),
            line: P2::new(x_line, y0),
            turn: FRAC_PI_2,
            label: label.to_owned(),
            value: (y1 - y0).abs(),
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        })
    };
    let mut items = vec![
        v_dim(10.0, 50.0, -10.0, "40"),
        v_dim(10.0, 80.0, -30.0, "70"),
        v_dim(10.0, 110.0, -50.0, "100"),
    ];
    compact(&mut items, &[], (area, 10.0));
    assert!((dim_x(&items[0]) - -10.0).abs() < 1e-6);
    assert!((dim_x(&items[1]) - -20.0).abs() < 1e-6);
    assert!((dim_x(&items[2]) - -30.0).abs() < 1e-6);
}

#[test]
fn obstacle_between_rows_blocks_compaction() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 100.0),
    };
    let mut items = vec![
        h_dim(20.0, 80.0, 100.0, 110.0, "60"),
        h_dim(20.0, 140.0, 100.0, 130.0, "120"),
    ];
    let blocker_text = Item::Words(Words {
        at: P2::new(80.0, 120.0),
        text: "A".to_owned(),
        height: 5.0,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    });
    compact(&mut items, &[blocker_text], (area, 10.0));
    assert!(
        (dim_y(&items[1]) - 130.0).abs() < 1e-6,
        "compaction moved row through text obstacle: {}",
        dim_y(&items[1])
    );

    let blocker_line = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(70.0, 121.5), P2::new(90.0, 121.5)),
    });
    compact(&mut items, &[blocker_line], (area, 10.0));
    assert!(
        (dim_y(&items[1]) - 130.0).abs() < 1e-6,
        "compaction moved row through outline obstacle: {}",
        dim_y(&items[1])
    );
}
