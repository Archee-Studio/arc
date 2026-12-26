use super::title_room;
use crate::flat::P2;
use crate::norm::{GLYPH_ASC, GLYPH_DESC};
use crate::paper::{Anchor, Item, Words};
use crate::sheet::table::{Cell, Table};

fn all_words(items: &[Item]) -> Vec<Words> {
    items
        .iter()
        .flat_map(|item| match item {
            Item::Sign(sign) => sign.placed(),
            other => vec![other.clone()],
        })
        .filter_map(|item| match item {
            Item::Words(words) => Some(words),
            _ => None,
        })
        .collect()
}

#[test]
fn table_title_clears_top_border_and_table_frame() {
    for (text, label) in [(3.5, "Technical data"), (2.0, "ISO 2768-m")] {
        let table = Table {
            title: Some(label.to_owned()),
            rows: vec![vec![Cell::plain("Shaft", Anchor::Middle)]],
            widths: vec![Some(50.0)],
            row: Some(8.0),
            text: Some(text),
        };
        let laid = table.lay();
        let (_, total_h) = laid.size();
        let top = 100.0;
        let low = P2::new(20.0, top - total_h);
        let table_top = low.y + 8.0;
        let mut items = Vec::new();
        laid.draw(low, &mut items);
        let found = all_words(&items);
        let title = found
            .iter()
            .find(|w| w.text == label)
            .unwrap_or_else(|| panic!("missing {label}"));
        let top_gap = top - GLYPH_ASC.mul_add(title.height, title.at.y);
        let bot_gap = GLYPH_DESC.mul_add(-title.height, title.at.y) - table_top;
        assert!(
            top_gap >= 1.5,
            "{label}@{text}: top_gap={top_gap:.3} < 1.5, title_room={:?}",
            title_room(text)
        );
        assert!(
            bot_gap >= 1.5,
            "{label}@{text}: bot_gap={bot_gap:.3} < 1.5, title_room={:?}",
            title_room(text)
        );
    }
}

#[test]
fn bottom_border_cell_clears_outer_frame_by_glyph_descent() {
    let org = "Trường ĐH Bách khoa TP.HCM - Khoa Cơ khí - BM Thiết kế máy";
    let mut cell = Cell::plain(org, Anchor::Middle);
    cell.height = Some(3.5);
    cell.down = 3;
    cell.wrap = true;
    let table = Table {
        title: None,
        rows: vec![vec![cell], vec![], vec![]],
        widths: vec![Some(43.0)],
        row: Some(5.5),
        text: Some(2.5),
    };
    let laid = table.lay();
    let (_, total_h) = laid.size();
    for as_block in [false, true] {
        let mut items = Vec::new();
        if as_block {
            laid.block(P2::new(0.0, 0.0), &mut items);
        } else {
            laid.draw(P2::new(0.0, 0.0), &mut items);
        }
        let found = all_words(&items);
        assert!(!found.is_empty());
        for w in &found {
            let bottom = GLYPH_DESC.mul_add(-w.height, w.at.y);
            assert!(
                bottom >= 1.5,
                "block={as_block}: {:?} bottom={bottom:.3} < 1.5",
                w.text
            );
            assert!(
                w.at.y + w.height <= total_h - 0.5 + 1e-9,
                "block={as_block}: {:?} top={} > {}",
                w.text,
                w.at.y + w.height,
                total_h - 0.5
            );
        }
    }
}

#[test]
fn adjacent_bottom_table_rows_do_not_overlap_glyph_boxes() {
    let table = Table {
        title: Some("SPEC".to_owned()),
        rows: vec![
            vec![
                Cell::plain("n", Anchor::Middle),
                Cell::plain("1460", Anchor::Middle),
            ],
            vec![
                Cell::plain("T", Anchor::Middle),
                Cell::plain("34,02", Anchor::Middle),
            ],
        ],
        widths: vec![Some(30.0), Some(30.0)],
        row: None,
        text: Some(3.5),
    };
    let laid = table.lay();
    let mut items = Vec::new();
    laid.draw(P2::new(0.0, 0.0), &mut items);
    let found = all_words(&items);
    let top = found.iter().find(|w| w.text == "1460").unwrap();
    let bot = found.iter().find(|w| w.text == "34,02").unwrap();
    let top_low = GLYPH_DESC.mul_add(-top.height, top.at.y);
    let bot_high = GLYPH_ASC.mul_add(bot.height, bot.at.y);
    assert!(
        bot_high <= top_low,
        "bottom row glyph top {bot_high:.3} overlaps upper row glyph bottom {top_low:.3}"
    );
}

#[test]
fn wrapped_diacritic_cell_clears_row_borders_and_lines() {
    let mut cell = Cell::plain("Ổ lăn đỡ chặn trục I phải", Anchor::Left);
    cell.lines.push("(16, 46207/46307)".to_owned());
    let table = Table {
        title: None,
        rows: vec![
            vec![Cell::plain("1", Anchor::Middle), cell],
            vec![
                Cell::plain("2", Anchor::Middle),
                Cell::plain("Trục I", Anchor::Left),
            ],
        ],
        widths: vec![Some(10.0), Some(60.0)],
        row: Some(7.0),
        text: Some(2.5),
    };
    let mut laid = table.lay();
    laid.rows = vec![7.0, 7.0];
    let mut items = Vec::new();
    laid.draw(P2::new(0.0, 0.0), &mut items);
    let found = all_words(&items);
    let top = found
        .iter()
        .find(|w| w.text == "Ổ lăn đỡ chặn trục I phải")
        .unwrap();
    let bot = found
        .iter()
        .find(|w| w.text == "(16, 46207/46307)")
        .unwrap();
    let (low_y, high_y) = (7.0, 14.0);
    let top_bound = GLYPH_ASC.mul_add(top.height, top.at.y);
    let bot_bound = GLYPH_DESC.mul_add(-bot.height, bot.at.y);
    let top_desc = GLYPH_DESC.mul_add(-top.height, top.at.y);
    let bot_asc = GLYPH_ASC.mul_add(bot.height, bot.at.y);
    assert!(top_bound <= high_y - 0.4, "top_bound={top_bound:.3}");
    assert!(bot_bound >= low_y + 0.4, "bot_bound={bot_bound:.3}");
    assert!(
        bot_asc <= top_desc,
        "lines overlap: bot_asc={bot_asc:.3} > top_desc={top_desc:.3}"
    );
}

#[test]
fn explicit_narrow_column_grows_row_for_actual_text_height_wrapping() {
    let mut tall = Cell::plain("Long engineering specification text here", Anchor::Left);
    tall.height = Some(3.5);
    tall.wrap = true;
    let table = Table {
        title: None,
        rows: vec![vec![tall]],
        widths: vec![Some(35.0)],
        row: Some(6.0),
        text: Some(3.5),
    };
    let laid = table.lay();
    let row_h = laid.rows[0];
    assert!(
        row_h > 10.0,
        "expected wrapped 3.5mm cell to expand beyond 10mm, got {row_h}"
    );
    let mut items = Vec::new();
    laid.draw(P2::new(0.0, 0.0), &mut items);
    for w in all_words(&items) {
        let top = GLYPH_ASC.mul_add(w.height, w.at.y);
        let bot = GLYPH_DESC.mul_add(-w.height, w.at.y);
        assert!(top <= row_h, "glyph top {top:.3} overflowed row {row_h:.3}");
        assert!(bot >= 0.0, "glyph bottom {bot:.3} overflowed below 0");
    }
}
