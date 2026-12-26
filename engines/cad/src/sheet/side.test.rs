use super::stack::Stack;
use super::{Beside, Span};
use crate::flat::{Box2, P2};
use crate::sheet::plan::{Cell, arrange_scored};
use crate::standard::Margins;

fn box2(x0: f64, y0: f64, x1: f64, y1: f64) -> Box2 {
    Box2 {
        low: P2::new(x0, y0),
        high: P2::new(x1, y1),
    }
}

#[test]
fn above_bom_balances_across_columns_and_clears_side_bottom_annotations() {
    let margins = Margins {
        left: 20.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    let mut stack = Stack::new(box2(20.0, 5.0, 1184.0, 836.0), Beside::AboveBom);
    stack.grow(Span::Inner, (185.0, 55.0), |_, _| {});
    stack.grow(Span::Bom, (185.0, 256.0), |_, _| {});
    stack.beside((185.0, 248.0), |_, _| {});
    stack.put(3, (24.0, 10.0), |_, _| {});
    stack.put(4, (57.0, 7.0), |_, _| {});
    stack.put(4, (140.0, 98.0), |_, _| {});
    stack.put(4, (178.0, 50.0), |_, _| {});

    let above_blocks: Vec<Box2> = stack
        .blocks
        .iter()
        .filter(|b| b.span == Span::Inner && b.area.high.y > 340.0)
        .map(|b| b.area)
        .collect();
    assert_eq!(above_blocks.len(), 2);
    let max_top = above_blocks
        .iter()
        .map(|a| a.high.y)
        .fold(f64::MIN, f64::max);
    assert!(
        max_top <= 400.0,
        "expected balanced AboveBom top <= 400.0, got {max_top}; blocks={:?}",
        stack
            .blocks
            .iter()
            .map(|b| (
                b.span,
                b.area.low.x,
                b.area.low.y,
                b.area.high.x,
                b.area.high.y
            ))
            .collect::<Vec<_>>()
    );
    let first = above_blocks[0];
    let second = above_blocks[1];
    assert!(
        first.high.x + 3.0 <= second.low.x || second.high.x + 3.0 <= first.low.x,
        "AboveBom blocks should sit in separate columns: {first:?} vs {second:?}"
    );

    let cells = [
        Cell {
            at: (0, 0),
            fold: None,
            area: box2(0.0, 393.0, 760.0, 825.0),
            items: Vec::new(),
            shades: Vec::new(),
            parts: Vec::new(),
            axes: Vec::new(),
            faces: Vec::new(),
        },
        Cell {
            at: (0, 1),
            fold: None,
            area: box2(0.0, 407.0, 350.0, 825.0),
            items: Vec::new(),
            shades: Vec::new(),
            parts: Vec::new(),
            axes: Vec::new(),
            faces: Vec::new(),
        },
        Cell {
            at: (1, 0),
            fold: None,
            area: box2(0.0, 5.0, 760.0, 375.0),
            items: Vec::new(),
            shades: Vec::new(),
            parts: Vec::new(),
            axes: Vec::new(),
            faces: Vec::new(),
        },
    ];
    let (_, fits, loss) = arrange_scored(
        &cells,
        (0.5, 14.0),
        Some((("A0", 1189.0, 841.0), stack.blocks)),
        margins,
    );
    assert!(fits, "expected clean fit with loss={loss}");
    assert!(loss <= 1e-6);
    assert!(
        407.0 - max_top >= 4.0,
        "expected >= 4 mm clearance above AboveBom blocks, got {}",
        407.0 - max_top
    );
}
