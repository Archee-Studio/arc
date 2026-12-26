use super::super::{Beside, Span};
use super::{BOM_BOTTOM_PAD, BOM_COL_GAP, Stack};
use crate::flat::{Box2, P2};

fn box2(x0: f64, y0: f64, x1: f64, y1: f64) -> Box2 {
    Box2 {
        low: P2::new(x0, y0),
        high: P2::new(x1, y1),
    }
}

#[test]
fn beside_enforces_positive_gap_bottom_pad_and_inner_clamp() {
    let inner = box2(20.0, 5.0, 1184.0, 836.0);
    let mut stack = Stack::new(inner, Beside::AboveBom);
    stack.grow(Span::Inner, (185.0, 55.0), |_, _| {});
    stack.grow(Span::Bom, (185.0, 360.0), |_, _| {});
    let title_low_x = stack.title.unwrap().low.x;

    stack.beside((185.0, 360.0), |_, _| {});
    let col2 = stack.blocks.last().unwrap().area;
    assert!(
        title_low_x - col2.high.x >= BOM_COL_GAP - 1e-6,
        "continuation col kissed title: title_low_x={title_low_x}, col2={col2:?}"
    );
    assert!(
        col2.low.y >= inner.low.y + BOM_BOTTOM_PAD - 1e-6,
        "continuation col header clipped bottom: col2={col2:?}, inner={inner:?}"
    );
    assert!(col2.low.x >= inner.low.x - 1e-6 && col2.high.y <= inner.high.y + 1e-6);

    stack.beside((185.0, 900.0), |_, _| {});
    let tall = stack.blocks.last().unwrap().area;
    assert!(tall.low.y >= inner.low.y - 1e-6);
    assert!(tall.low.x >= inner.low.x - 1e-6);
}

#[test]
fn compact_power_table_anchors_beside_title_above_notes_on_single_col_bom() {
    let inner = box2(20.0, 5.0, 1184.0, 836.0);
    let mut stack = Stack::new(inner, Beside::AboveBom);
    stack.grow(Span::Inner, (185.0, 55.0), |_, _| {});
    stack.grow(Span::Bom, (140.0, 351.0), |_, _| {});
    stack.put(4, (140.0, 80.0), |_, _| {});
    stack.put(0, (154.0, 42.0), |_, _| {});

    let notes_area = stack.blocks[2].area;
    let table_area = stack.blocks[3].area;
    let title_low_x = stack.title.unwrap().low.x;
    assert!(
        table_area.high.y < inner.high.y - 150.0,
        "power table stranded top-right: {table_area:?}"
    );
    assert!(
        (title_low_x - table_area.high.x).abs() <= 25.0,
        "power table detached from title/notes cluster: {table_area:?} vs {title_low_x}"
    );
    assert!(
        table_area.low.y >= notes_area.high.y - 1e-6,
        "power table overlapped notes: {table_area:?} vs {notes_area:?}"
    );
}
