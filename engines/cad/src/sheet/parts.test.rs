use arc_design::{Library, design};

use super::super::block;
use super::super::side::Front;
use super::{WrapMode, bom_footprint, coded, split_columns};
use crate::figure::Figure;
use crate::tongue::Tongue;

fn front_warnings(src: &str) -> (usize, Vec<String>) {
    let owned = src.to_owned();
    let library = Library::load("test", &|_| Some(owned.clone())).unwrap();
    let (design, bodies) = design(&library, None).unwrap();
    let (rows, _, lost) = block::list(&design.root, &bodies);
    assert!(lost.is_empty(), "{lost:?}");
    let count = rows.len();
    let front = Front {
        root: &design.root,
        rows,
        from: 1,
        many: true,
    };
    let mut wrong = Vec::new();
    front.list(
        (120.0, 200.0),
        (Tongue::plain(), Figure::of(&design.root)),
        &mut wrong,
    );
    (count, wrong)
}

#[test]
fn the_code_leaves_the_name_and_nothing_else_does() {
    for (name, code, left) in [
        ("Pin M16 x 160", "M16x160", "Pin"),
        ("Drive IEC 132, feet", "IEC 132", "Drive, feet"),
        ("Pin 6310", "6310", "Pin"),
        ("Pin 63100", "6310", "Pin 63100"),
        ("M16", "M16", "M16"),
        ("Pin", "", "Pin"),
    ] {
        assert_eq!(coded(name, code), left);
    }
}

#[test]
fn identical_parts_merged_into_one_row_produce_no_warning() {
    let src = r#"arc 0.1.0

part unit {
  name = "Spacer"
  body = cylinder { d = 20 mm, length = 10 mm }
}

part asm {
  a = unit {}
  b = unit {}
  c = unit {}
  d = unit {}
  join b on a.end
  join c on b.end
  join d on c.end
}
"#;
    let (rows, wrong) = front_warnings(src);
    assert_eq!(rows, 1);
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn distinct_rows_with_same_display_name_warn_once_per_name() {
    let src = r#"arc 0.1.0

part small {
  name = "Bánh răng"
  material = "40Cr"
  body = cylinder { d = 20 mm, length = 10 mm }
}

part large {
  name = "Bánh răng"
  material = "45"
  body = cylinder { d = 50 mm, length = 14 mm }
}

part spare {
  name = "Bánh răng"
  material = "40Cr"
  body = cylinder { d = 80 mm, length = 18 mm }
}

part asm {
  a = small {}
  b = large {}
  c = spare {}
  join b on a.end
  join c on b.end
}
"#;
    let (rows, wrong) = front_warnings(src);
    assert_eq!(rows, 3);
    assert_eq!(
        wrong,
        vec![
            "two distinct parts share the BOM name \"Bánh răng\" — give each distinct part a unique name"
        ]
    );
}

#[test]
fn distinct_rows_with_digits_in_shared_name_still_warn() {
    let src = r#"arc 0.1.0

part first {
  name = "Ring 1"
  body = cylinder { d = 20 mm, length = 8 mm }
}

part second {
  name = "Ring 1"
  body = cylinder { d = 32 mm, length = 8 mm }
}

part asm {
  a = first {}
  b = second {}
  join b on a.end
}
"#;
    let (rows, wrong) = front_warnings(src);
    assert_eq!(rows, 2);
    assert_eq!(
        wrong,
        vec![
            "two distinct parts share the BOM name \"Ring 1\" — give each distinct part a unique name"
        ]
    );
}

#[test]
fn distinct_codes_in_a_code_column_disambiguate_shared_names() {
    let src = r#"arc 0.1.0

part first {
  name = "Pin M16"
  code = "M16"
  body = cylinder { d = 16 mm, length = 40 mm }
}

part second {
  name = "Pin M20"
  code = "M20"
  body = cylinder { d = 20 mm, length = 40 mm }
}

part asm {
  cad = { parts = { columns = [{ head = "NO", show = "number", width = 12 mm }, { head = "NAME", show = "name", width = 40 mm }, { head = "CODE", show = "code", width = 20 mm }] } }
  a = first {}
  b = second {}
  join b on a.end
}
"#;
    let (rows, wrong) = front_warnings(src);
    assert_eq!(rows, 2);
    assert!(wrong.is_empty(), "{wrong:?}");
}

fn assembly_src(count: usize, extra_cad: &str) -> String {
    use std::fmt::Write;
    let mut src = String::from("arc 0.1.0\n\n");
    for i in 1..=count {
        let d = 16 + i;
        writeln!(
            src,
            "part p{i} {{\n  name = \"Part {i}\"\n  material = \"45\"\n  body = cylinder {{ d = {d} mm, length = 10 mm }}\n}}\n"
        )
        .unwrap();
    }
    writeln!(src, "part asm {{\n  cad = {{ {extra_cad} }}").unwrap();
    for i in 1..=count {
        writeln!(src, "  i{i} = p{i} {{}}").unwrap();
    }
    for i in 2..=count {
        writeln!(src, "  join i{i} on i{}.end", i - 1).unwrap();
    }
    src.push_str("}\n");
    src
}

#[test]
fn split_columns_balances_wrapped_boms_without_orphan_columns() {
    assert_eq!(split_columns(10, 32, 32), (10, 10));
    assert_eq!(split_columns(32, 32, 32), (32, 32));
    assert_eq!(split_columns(51, 32, 32), (26, 25));
    assert_eq!(split_columns(55, 32, 32), (28, 27));
    assert_eq!(split_columns(61, 32, 32), (31, 30));
    assert_eq!(split_columns(65, 32, 32), (22, 22));
    assert_eq!(split_columns(5, 3, 1), (3, 1));
}

#[test]
fn bom_footprint_tracks_single_and_multi_column_bounds() {
    let fifty_three = bom_footprint(
        53,
        6.5,
        140.0,
        (766.0, 821.0),
        (180.0, 55.0),
        WrapMode::Split,
    );
    assert_eq!(fifty_three.columns, 1);
    assert_eq!((fifty_three.near, fifty_three.far), (53, 53));
    assert!((fifty_three.width - 180.0).abs() < 1e-9);
    assert!((fifty_three.height - (55.0 + 54.0 * 6.5)).abs() < 1e-9);

    let tall = bom_footprint(
        70,
        8.0,
        185.0,
        (776.0, 831.0),
        (185.0, 55.0),
        WrapMode::Split,
    );
    assert_eq!(tall.columns, 2);
    assert!((tall.width - (185.0 + 185.0 + super::BOM_COL_GAP)).abs() < 1e-9);
    assert!(tall.height <= 831.0);

    let iso_wide_title = bom_footprint(
        80,
        6.5,
        140.0,
        (781.0, 821.0),
        (180.0, 40.0),
        WrapMode::Split,
    );
    assert_eq!(iso_wide_title.columns, 2);
    assert!((iso_wide_title.width - (180.0 + 140.0 + super::BOM_COL_GAP)).abs() < 1e-9);

    let forced_single = bom_footprint(
        61,
        8.0,
        185.0,
        (776.0, 831.0),
        (185.0, 55.0),
        WrapMode::Single,
    );
    assert_eq!(forced_single.columns, 1);
    assert!((forced_single.width - 185.0).abs() < 1e-9);
}

#[test]
fn ten_item_bom_stays_single_column() {
    let src = assembly_src(10, "");
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    let (design, bodies) = design(&library, None).unwrap();
    let (rows, _, lost) = block::list(&design.root, &bodies);
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(rows.len(), 10);
    let front = Front {
        root: &design.root,
        rows,
        from: 1,
        many: true,
    };
    let mut wrong = Vec::new();
    let cols = front.list(
        (797.0, 821.0),
        (Tongue::plain(), Figure::of(&design.root)),
        &mut wrong,
    );
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(cols.len(), 1);
}

#[test]
fn fifty_three_item_a0_bom_stays_single_column_without_overlap() {
    let src = assembly_src(
        53,
        r#"notes = ["Break sharp edges", "Paint grey"], tables = [{ title = "SPEC", place = "beside title", rows = [["Power", "5 kW"], ["Speed", "120 rpm"]] }]"#,
    );
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    let (design, bodies) = design(&library, None).unwrap();
    let (rows, _, lost) = block::list(&design.root, &bodies);
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(rows.len(), 53);
    let front = Front {
        root: &design.root,
        rows,
        from: 1,
        many: true,
    };
    let mut wrong = Vec::new();
    let cols = front.list(
        (766.0, 821.0),
        (Tongue::plain(), Figure::of(&design.root)),
        &mut wrong,
    );
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(cols.len(), 1);
    let mut block_wrong = Vec::new();
    let blocks = front.blocks(("A0", 1189.0, 841.0), 0.5, &mut block_wrong);
    assert!(block_wrong.is_empty(), "{block_wrong:?}");
    for (i, a) in blocks.iter().enumerate() {
        assert!(a.area.low.x >= 10.0 - 1e-6 && a.area.low.y >= 10.0 - 1e-6);
        assert!(a.area.high.x <= 1179.0 + 1e-6 && a.area.high.y <= 831.0 + 1e-6);
        for b in blocks.iter().skip(i + 1) {
            let dx = (a.area.high.x.min(b.area.high.x) - a.area.low.x.max(b.area.low.x)).max(0.0);
            let dy = (a.area.high.y.min(b.area.high.y) - a.area.low.y.max(b.area.low.y)).max(0.0);
            assert!(
                dx * dy <= 1e-6,
                "overlap between {:?} and {:?}",
                a.area,
                b.area
            );
        }
    }
}

#[test]
fn ninety_row_a0_bom_wraps_into_two_columns_clear_of_title_and_border() {
    use crate::sheet::plan::bom_area;
    use crate::sheet::side::Span;

    let src = assembly_src(
        90,
        r#"notes = ["Break sharp edges", "Paint grey"], tables = [{ title = "SPEC", place = "beside title", rows = [["Power", "5 kW"], ["Speed", "120 rpm"]] }]"#,
    );
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    let (design, bodies) = design(&library, None).unwrap();
    let (rows, _, lost) = block::list(&design.root, &bodies);
    assert!(lost.is_empty(), "{lost:?}");
    assert_eq!(rows.len(), 90);
    let front = Front {
        root: &design.root,
        rows,
        from: 1,
        many: true,
    };
    let mut wrong = Vec::new();
    let blocks = front.blocks(("A0", 1189.0, 841.0), 0.5, &mut wrong);
    assert!(wrong.is_empty(), "{wrong:?}");
    let bom_blocks: Vec<_> = blocks.iter().filter(|b| b.span == Span::Bom).collect();
    assert_eq!(bom_blocks.len(), 2);
    let reserved = bom_area(&blocks).unwrap();
    assert!(
        reserved.high.x - reserved.low.x >= 280.0 + super::BOM_COL_GAP - 1e-6,
        "expected 2-col BOM width with gap, got {reserved:?}"
    );
    for (i, a) in blocks.iter().enumerate() {
        assert!(a.area.low.x >= 10.0 - 1e-6 && a.area.low.y >= 10.0 - 1e-6);
        assert!(a.area.high.x <= 1179.0 + 1e-6 && a.area.high.y <= 831.0 + 1e-6);
        for b in blocks.iter().skip(i + 1) {
            let dx = (a.area.high.x.min(b.area.high.x) - a.area.low.x.max(b.area.low.x)).max(0.0);
            let dy = (a.area.high.y.min(b.area.high.y) - a.area.low.y.max(b.area.low.y)).max(0.0);
            assert!(
                dx * dy <= 1e-6,
                "overlap between {:?} and {:?}",
                a.area,
                b.area
            );
        }
    }
    let gap = bom_blocks[0].area.low.x - bom_blocks[1].area.high.x;
    assert!(gap >= super::BOM_COL_GAP - 1e-6, "gap={gap}");
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]
    #[test]
    fn bom_blocks_stay_inside_inner_and_clear_title_across_a3_to_a0(
        total in 1_usize..=80,
        sheet_idx in 0_usize..4,
    ) {
        let sheets = [
            ("A3", 420.0, 297.0),
            ("A2", 594.0, 420.0),
            ("A1", 841.0, 594.0),
            ("A0", 1189.0, 841.0),
        ];
        let (name, w, h) = sheets[sheet_idx];
        let title_w = 180.0;
        let title_h = 55.0;
        let inner = crate::flat::Box2 {
            low: crate::flat::P2::new(20.0, 5.0),
            high: crate::flat::P2::new(w - 5.0, h - 5.0),
        };
        let first = inner.high.y - inner.low.y - title_h;
        let full = inner.high.y - inner.low.y;
        let fp = bom_footprint(total, 6.5, 140.0, (first, full), (title_w, title_h), WrapMode::Split);
        let single_h = f64::from(u32::try_from(fp.near + 1).unwrap()) * 6.5;
        let extra = fp.columns.saturating_sub(1);
        proptest::prop_assert!(
            title_h + single_h <= full + 1e-6 || fp.near == 1,
            "{name} total={total}: first col {title_h}+{single_h} > {full}"
        );
        if extra > 0 {
            let mut right_edge = inner.high.x - title_w;
            for _ in 0..extra {
                let left_edge = (right_edge - super::BOM_COL_GAP - 140.0).max(inner.low.x);
                proptest::prop_assert!(left_edge >= inner.low.x - 1e-6);
                let col_h = f64::from(u32::try_from(fp.far + 1).unwrap()) * 6.5;
                proptest::prop_assert!(inner.low.y + super::BOM_BOTTOM_PAD + col_h <= inner.high.y + 1e-6 || fp.far == 1);
                right_edge = left_edge;
            }
        }
        proptest::prop_assert!(fp.columns >= 1);
    }
}

#[test]
fn explicit_continue_false_keeps_single_column() {
    let src = assembly_src(55, "parts = { continue = false }");
    let library = Library::load("test", &|_| Some(src.clone())).unwrap();
    let (design, bodies) = design(&library, None).unwrap();
    let (rows, _, lost) = block::list(&design.root, &bodies);
    assert!(lost.is_empty(), "{lost:?}");
    let front = Front {
        root: &design.root,
        rows,
        from: 1,
        many: true,
    };
    let mut wrong = Vec::new();
    let cols = front.list(
        (797.0, 821.0),
        (Tongue::plain(), Figure::of(&design.root)),
        &mut wrong,
    );
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(cols.len(), 1);
}

fn rendered_item_numbers(cols: &[crate::sheet::table::Laid]) -> Vec<usize> {
    let mut out = Vec::new();
    for col in cols {
        let mut items = Vec::new();
        col.draw(crate::flat::P2::default(), &mut items);
        for item in items {
            let crate::paper::Item::Sign(sign) = item else {
                continue;
            };
            let Some(grid) = sign.grid else {
                continue;
            };
            let header_row = grid.rows.len().saturating_sub(1);
            let mut col_nums: Vec<(usize, usize)> = grid
                .slots
                .into_iter()
                .filter(|slot| slot.column == 0 && slot.row < header_row)
                .filter_map(|slot| Some((slot.row, slot.text.trim().parse::<usize>().ok()?)))
                .collect();
            col_nums.sort_by_key(|a| std::cmp::Reverse(a.0));
            out.extend(col_nums.into_iter().map(|(_, n)| n));
        }
    }
    out
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(128))]
    #[test]
    fn bom_footprint_partitions_rows_without_gaps_or_overflow(
        total in 1_usize..=60,
        row in 4.0_f64..=12.0,
        col_width in 80.0_f64..=220.0,
        first in 40.0_f64..=400.0,
        full in 100.0_f64..=800.0,
        split in proptest::prelude::any::<bool>(),
    ) {
        let wrap = if split { WrapMode::Split } else { WrapMode::Single };
        let fp = bom_footprint(total, row, col_width, (first, full), (0.0, 0.0), wrap);
        proptest::prop_assert!(fp.near >= 1 && fp.near <= total);
        proptest::prop_assert!(fp.far >= 1);
        let rest = total - fp.near;
        let extra_cols = if rest == 0 { 0 } else { rest.div_ceil(fp.far) };
        proptest::prop_assert_eq!(fp.columns, 1 + extra_cols);
        let mut count = fp.near;
        let mut max_rows = fp.near;
        let mut rem = rest;
        while rem > 0 {
            let chunk = rem.min(fp.far);
            proptest::prop_assert!(chunk >= 1);
            count += chunk;
            max_rows = max_rows.max(chunk);
            rem -= chunk;
        }
        proptest::prop_assert_eq!(count, total);
        let tallest = (f64::from(u32::try_from(max_rows + 1).unwrap())) * row;
        proptest::prop_assert!(fp.height + 1e-6 >= tallest);
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(32))]
    #[test]
    fn bom_item_numbers_form_exact_bijection_with_balloons(
        total in 1_usize..=60,
        from in 1_usize..=20,
        split in proptest::prelude::any::<bool>(),
    ) {
        let extra = if split { "" } else { "parts = { continue = false }" };
        let src = assembly_src(total, extra);
        let library = Library::load("test", &|_| Some(src.clone())).unwrap();
        let (design, bodies) = design(&library, None).unwrap();
        let (rows, _, lost) = block::list(&design.root, &bodies);
        proptest::prop_assert!(lost.is_empty(), "{lost:?}");
        proptest::prop_assert_eq!(rows.len(), total);
        let expected: Vec<usize> = (from..from + total).collect();
        let front = Front {
            root: &design.root,
            rows,
            from,
            many: true,
        };
        let mut wrong = Vec::new();
        let cols = front.list(
            (180.0, 220.0),
            (Tongue::plain(), Figure::of(&design.root)),
            &mut wrong,
        );
        proptest::prop_assert!(wrong.is_empty(), "{wrong:?}");
        let mut got = rendered_item_numbers(&cols);
        got.sort_unstable();
        proptest::prop_assert_eq!(got, expected);
    }
}
