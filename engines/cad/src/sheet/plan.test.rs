use super::place::{apart, collide, spot, within};
use super::{Cell, arrange};
use crate::clash::Page;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::paper::{Dim, Hatch, Item, Words};
use crate::sheet::side::{Block, Span};
use crate::standard::Margins;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Box2 {
    Box2 {
        low: P2::new(x0, y0),
        high: P2::new(x1, y1),
    }
}

fn block(x0: f64, y0: f64, x1: f64, y1: f64) -> Block {
    Block {
        area: rect(x0, y0, x1, y1),
        items: Vec::new(),
        span: Span::Inner,
    }
}

#[test]
fn within_checks_all_four_edges() {
    let m = Margins::USUAL;
    let paper = (100.0, 80.0);
    assert!(within(rect(10.0, 10.0, 90.0, 70.0), paper, m));
    assert!(!within(rect(9.0, 10.0, 90.0, 70.0), paper, m));
    assert!(!within(rect(10.0, 9.0, 90.0, 70.0), paper, m));
    assert!(!within(rect(10.0, 10.0, 91.0, 70.0), paper, m));
    assert!(!within(rect(10.0, 10.0, 90.0, 71.0), paper, m));
}

#[test]
fn apart_allows_touching_and_rejects_overlap() {
    let touch = [block(10.0, 10.0, 50.0, 30.0), block(10.0, 30.0, 50.0, 50.0)];
    assert!(apart(&touch));
    let clash = [block(10.0, 10.0, 50.0, 35.0), block(30.0, 20.0, 70.0, 50.0)];
    assert!(!apart(&clash));
}

#[test]
fn spot_falls_back_to_least_overlapping_in_bounds() {
    let m = Margins::USUAL;
    let paper = (100.0, 80.0);
    let blocks = [block(10.0, 10.0, 70.0, 70.0)];
    let areas = [rect(0.0, 0.0, 50.0, 40.0)];
    let (by, fits, _) = spot(&areas, &blocks, paper, m);
    assert!(!fits);
    let at_edge = collide(&areas, &blocks, P2::new(m.left, m.bottom));
    let at_pick = collide(&areas, &blocks, by);
    assert!(at_pick < at_edge);
    let placed = rect(by.x, by.y, by.x + 50.0, by.y + 40.0);
    assert!(within(placed, paper, m));
}

#[test]
fn spot_avoids_title_block_horizontally_when_vertical_is_tight() {
    let m = Margins {
        left: 20.0,
        ..Margins::USUAL
    };
    let title = [block(225.0, 10.0, 410.0, 100.0)];
    let areas = [rect(0.0, 0.0, 160.0, 285.0)];
    let (by, fits, _) = spot(&areas, &title, (420.0, 297.0), m);
    assert!(!fits);
    assert!(
        collide(&areas, &title, by) < 1e-6,
        "expected zero title-block overlap on horizontal slack, got by={by:?}"
    );
}

#[test]
fn outer_block_sets_filing_margin_without_blocking_spot() {
    let cells = [Cell {
        at: (0, 0),
        fold: None,
        area: rect(0.0, 0.0, 40.0, 30.0),
        items: Vec::new(),
        shades: Vec::new(),
        parts: Vec::new(),
        axes: Vec::new(),
        faces: Vec::new(),
    }];
    let outer = Block {
        area: rect(20.0, 10.0, 190.0, 110.0),
        items: Vec::new(),
        span: Span::Outer,
    };
    let (sheet, fits) = arrange(
        &cells,
        (1.0, 10.0),
        Some((("A4", 200.0, 120.0), vec![outer])),
        Margins::USUAL,
    );
    assert!(fits);
    let min_x = sheet
        .frame
        .iter()
        .filter_map(|item| match item {
            crate::paper::Item::Stroke(stroke) => match stroke.path {
                crate::flat::Path2::Line(a, b) => Some(a.x.min(b.x)),
                _ => None,
            },
            _ => None,
        })
        .fold(f64::MAX, f64::min);
    assert!((min_x - 20.0).abs() < 1e-9);
}

#[test]
fn arrange_draws_frame_from_custom_margins() {
    let tcvn = Margins {
        left: 20.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    let cells = [Cell {
        at: (0, 0),
        fold: None,
        area: rect(0.0, 0.0, 40.0, 30.0),
        items: Vec::new(),
        shades: Vec::new(),
        parts: Vec::new(),
        axes: Vec::new(),
        faces: Vec::new(),
    }];
    let (sheet, fits) = arrange(
        &cells,
        (1.0, 10.0),
        Some((("A3", 420.0, 297.0), vec![])),
        tcvn,
    );
    assert!(fits);
    let pts: Vec<P2> = sheet
        .frame
        .iter()
        .filter_map(|item| match item {
            crate::paper::Item::Stroke(s) => match s.path {
                crate::flat::Path2::Line(a, _) => Some(a),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let low_x = pts.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    let high_x = pts.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    let low_y = pts.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    let high_y = pts.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!((low_x - 20.0).abs() < 1e-9);
    assert!((high_x - 415.0).abs() < 1e-9);
    assert!((low_y - 5.0).abs() < 1e-9);
    assert!((high_y - 292.0).abs() < 1e-9);
    assert!(within(rect(20.0, 5.0, 415.0, 292.0), (420.0, 297.0), tcvn));
    assert!(!within(rect(20.0, 4.0, 415.0, 292.0), (420.0, 297.0), tcvn));
}

#[test]
fn choices_tries_a0_before_2a0_escape_fallback() {
    let all = super::choices_for(None, None, crate::standard::UnitSystem::Metric);
    let last_a0 = all.iter().rposition(|((name, ..), _)| *name == "A0");
    let first_2a0 = all.iter().position(|((name, ..), _)| *name == "2A0");
    assert!(matches!((last_a0, first_2a0), (Some(a), Some(b)) if a < b));
    let escape: Vec<_> = all.iter().skip(first_2a0.unwrap_or(all.len())).collect();
    assert!(!escape.is_empty());
    assert!(
        escape
            .iter()
            .all(|((name, ..), s)| *name == "2A0" && *s <= 0.5)
    );
}

#[test]
fn spot_handles_infinite_bounds_without_looping() {
    let m = Margins::USUAL;
    let (_, fits, _) = spot(
        &[rect(0.0, 0.0, f64::INFINITY, 10.0)],
        &[],
        (100.0, 80.0),
        m,
    );
    assert!(!fits);
}

#[test]
fn span_includes_font_ascender_and_descender() {
    use crate::flat::Ink;
    use crate::norm::{GLYPH_ASC, GLYPH_DESC};
    use crate::paper::{Anchor, STACK};

    let h = 3.5;
    let plain = Words {
        at: P2::new(10.0, 20.0),
        text: "196".to_owned(),
        height: h,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    };
    let box_plain = super::span(&plain);
    assert!((box_plain.low.y - GLYPH_DESC.mul_add(-h, 20.0)).abs() < 1e-9);
    assert!((box_plain.high.y - GLYPH_ASC.mul_add(h, 20.0)).abs() < 1e-9);

    let stacked = Words {
        text: format!("40 {STACK}+0.1{STACK}-0.1{STACK}"),
        ..plain
    };
    let box_stacked = super::span(&stacked);
    assert!(box_stacked.low.y < 20.0);
    assert!(box_stacked.high.y > box_plain.high.y);
}

#[test]
fn spot_keeps_ten_mm_clearance_from_multi_column_bom() {
    let m = Margins {
        left: 20.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    let bom = [
        Block {
            area: rect(999.0, 60.0, 1184.0, 316.0),
            items: Vec::new(),
            span: Span::Bom,
        },
        Block {
            area: rect(814.0, 5.0, 999.0, 253.0),
            items: Vec::new(),
            span: Span::Bom,
        },
    ];
    let areas = [
        rect(0.0, 400.0, 600.0, 800.0),
        rect(620.0, 400.0, 940.0, 800.0),
        rect(0.0, 0.0, 780.0, 360.0),
    ];
    let (by, fits, loss) = spot(&areas, &bom, (1189.0, 841.0), m);
    assert!(fits, "expected clean placement, loss={loss}");
    assert!(loss <= 1e-6);
    let plan = rect(
        areas[2].low.x + by.x,
        areas[2].low.y + by.y,
        areas[2].high.x + by.x,
        areas[2].high.y + by.y,
    );
    let bom_left = bom[1].area.low.x;
    assert!(
        bom_left - plan.high.x >= 10.0 - 1e-6,
        "plan right {} too close to bom left {}",
        plan.high.x,
        bom_left
    );
}

#[test]
fn spot_fallback_prefers_clearing_bom_over_other_blocks() {
    let m = Margins {
        left: 20.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    let blocks = [
        Block {
            area: rect(814.0, 5.0, 1184.0, 280.0),
            items: Vec::new(),
            span: Span::Bom,
        },
        Block {
            area: rect(660.0, 5.0, 809.0, 150.0),
            items: Vec::new(),
            span: Span::Inner,
        },
    ];
    let areas = [rect(0.0, 0.0, 760.0, 840.0)];
    let (by, fits, _) = spot(&areas, &blocks, (1189.0, 841.0), m);
    assert!(!fits);
    let placed_right = areas[0].high.x + by.x;
    assert!(
        blocks[0].area.low.x - placed_right >= 10.0 - 1e-6,
        "fallback should keep >=10mm gap from BOM: placed_right={placed_right}, bom_left={}",
        blocks[0].area.low.x
    );
}

#[test]
fn choices_for_selects_ansi_series_for_inch_standards_and_iso_otherwise() {
    let inch = super::choices_for(None, None, crate::standard::UnitSystem::Imperial);
    assert!(inch.iter().any(|((name, ..), _)| *name == "ANSI A"));
    assert!(inch.iter().any(|((name, ..), _)| *name == "ANSI D"));
    assert!(inch.iter().all(|((name, ..), _)| name.starts_with("ANSI ")));
    assert!(
        inch.iter()
            .filter(|((name, ..), _)| matches!(*name, "ANSI D" | "ANSI E"))
            .all(|(_, s)| *s <= 0.5)
    );
    let metric = super::choices_for(None, None, crate::standard::UnitSystem::Metric);
    assert!(
        metric
            .iter()
            .all(|((name, ..), _)| !name.starts_with("ANSI "))
    );
    assert!(metric.iter().any(|((name, ..), _)| *name == "A3"));
}

#[test]
fn space_rows_keeps_a_least_gap_and_stacks_smaller_diameters_first() {
    let dim = |value: f64, y: f64| {
        Item::Dim(Dim {
            a: P2::new(0.0, 0.0),
            b: P2::new(100.0, 0.0),
            line: P2::new(0.0, y),
            turn: 0.0,
            label: format!("\u{2300}{value}"),
            value,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        })
    };
    let mut items = vec![dim(100.0, 0.0), dim(30.0, 0.0), dim(50.0, 0.0)];
    super::space_rows(&mut items, 3.5, rect(0.0, -200.0, 400.0, 200.0));
    let mut rows: Vec<(f64, f64)> = items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some((dim.line.y, dim.value)),
            _ => None,
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let order: Vec<f64> = rows.iter().map(|(_, value)| *value).collect();
    assert_eq!(order, [30.0, 50.0, 100.0]);
    for pair in rows.windows(2) {
        assert!(pair[1].0 - pair[0].0 >= 7.0, "{rows:?}");
    }
}

#[test]
fn space_rows_moves_a_size_text_off_an_outline() {
    let dim = Item::Dim(Dim {
        a: P2::new(0.0, 0.0),
        b: P2::new(200.0, 0.0),
        line: P2::new(0.0, 0.0),
        turn: 0.0,
        label: "20 JS9/h9".to_owned(),
        value: 20.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    });
    let outline = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(100.0, -8.0), P2::new(100.0, 8.0)),
    });
    let mut items = vec![dim, outline];
    super::space_rows(&mut items, 3.5, rect(0.0, -100.0, 400.0, 100.0));
    let Some(Item::Dim(moved)) = items.first() else {
        panic!("the size stays a dimension");
    };
    let mut own = Page::default();
    own.add(&Item::Words(moved.words()));
    let mut rest = Page::default();
    for item in items.iter().skip(1) {
        rest.add(item);
    }
    assert!(
        own.plates.iter().all(|plate| rest.cost(plate) == 0.0),
        "text still meets the outline: {}",
        own.plates.len()
    );
}

#[test]
fn two_view_large_circular_detail_fits_on_a2_by_tightening_gap() {
    let m = Margins {
        left: 20.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    let cells = [
        Cell {
            at: (0, 0),
            fold: None,
            area: rect(0.0, 0.0, 66.0, 344.0),
            items: Vec::new(),
            shades: Vec::new(),
            parts: Vec::new(),
            axes: Vec::new(),
            faces: Vec::new(),
        },
        Cell {
            at: (0, 1),
            fold: None,
            area: rect(0.0, 0.0, 344.0, 344.0),
            items: Vec::new(),
            shades: Vec::new(),
            parts: Vec::new(),
            axes: Vec::new(),
            faces: Vec::new(),
        },
    ];
    let title = block(409.0, 5.0, 589.0, 45.0);
    let (sheet, fits) = arrange(
        &cells,
        (0.5, 14.0),
        Some((("A2", 594.0, 420.0), vec![title])),
        m,
    );
    assert!(fits, "detail pair should fit cleanly on A2");
    assert_eq!(sheet.name, "A2");
}

#[test]
fn space_rows_steps_past_a_text_plate_instead_of_crossing_it() {
    let dim = |value: f64, y: f64| {
        Item::Dim(Dim {
            a: P2::new(0.0, 0.0),
            b: P2::new(100.0, 0.0),
            line: P2::new(0.0, y),
            turn: 0.0,
            label: format!("{value}"),
            value,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        })
    };
    let obstacle = Item::Words(crate::paper::Words {
        at: P2::new(50.0, 7.0),
        text: "49".to_owned(),
        height: 5.0,
        turn: 0.0,
        anchor: crate::paper::Anchor::Middle,
        ink: Ink::Dim,
    });
    let mut items = vec![dim(100.0, 0.0), dim(200.0, 2.0), obstacle.clone()];
    super::space_rows(&mut items, 3.5, rect(0.0, -100.0, 300.0, 100.0));
    let mut obs_page = Page::default();
    obs_page.add(&obstacle);
    for item in items.iter().take(2) {
        let mut own = Page::default();
        own.add(item);
        assert!(
            own.rules.iter().all(|rule| obs_page
                .plates
                .iter()
                .all(|plate| plate.span(rule, 0.25).is_none())),
            "dim line crossed obstacle plate: {item:?}"
        );
    }
}

#[test]
fn two_fit_texts_on_one_shaft_keep_air_between_them() {
    let ring = |area: Box2| {
        let (low, high) = (area.low, area.high);
        [low, P2::new(high.x, low.y), high, P2::new(low.x, high.y)]
            .map(|p| (p, 0.0))
            .to_vec()
    };
    let hatch = |area: Box2| {
        Item::Hatch(Hatch {
            loops: vec![ring(area)],
            turn: std::f64::consts::FRAC_PI_4,
            gap: 2.5,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        })
    };
    let line = |x: f64, ink: Ink| {
        Item::Stroke(Stroke {
            ink,
            path: Path2::Line(P2::new(x, -14.0), P2::new(x, 18.0)),
        })
    };
    let dim = |label: &str, (from, to): (f64, f64), (y, start): (f64, f64), slide: f64| {
        Item::Dim(Dim {
            a: P2::new(from, start),
            b: P2::new(to, start),
            line: P2::new(from, y),
            turn: 0.0,
            label: label.to_owned(),
            value: to - from,
            bare: false,
            slide,
            spot: None,
            layer: None,
        })
    };
    let mut near = Vec::new();
    for tenth in (80..=120).step_by(2) {
        let up = f64::from(tenth) / 10.0;
        let mut items = vec![
            hatch(rect(-60.0, -20.0, 0.0, 20.0)),
            hatch(rect(52.0, -20.0, 112.0, 20.0)),
            line(19.6, Ink::Outline),
            line(32.4, Ink::Outline),
            line(26.0, Ink::Center),
            dim("\u{2300}130 H7/k6", (0.0, 52.0), (0.0, -1.0), 46.4),
            dim("32 N9/h9", (19.6, 32.4), (up, up + 6.0), 0.0),
            dim("32 JS9/h9", (19.6, 32.4), (-11.5, -12.5), 0.0),
        ];
        super::space_rows(&mut items, 3.5, rect(-100.0, -100.0, 200.0, 100.0));
        let mut page = Page::default();
        for item in &items {
            if let Item::Dim(dim) = item {
                page.add(&Item::Words(dim.words()));
            }
        }
        let mut rest = page.plates.as_slice();
        while let [one, others @ ..] = rest {
            if others.iter().any(|other| one.meets_with(other, -0.5)) {
                near.push(up);
            }
            rest = others;
        }
    }
    assert!(
        near.is_empty(),
        "texts touch with rows this far apart: {near:?}"
    );
}

fn sized_beside(walls: &[(P2, P2)]) -> Words {
    let mut items: Vec<Item> = walls
        .iter()
        .map(|(a, b)| {
            Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Line(*a, *b),
            })
        })
        .collect();
    items.push(Item::Dim(Dim {
        a: P2::new(0.0, 0.0),
        b: P2::new(60.0, 0.0),
        line: P2::new(0.0, 0.0),
        turn: 0.0,
        label: "\u{2300}60 H7/k6".to_owned(),
        value: 60.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    }));
    super::space_rows(&mut items, 3.5, rect(-100.0, -100.0, 200.0, 100.0));
    let moved = items.iter().find_map(|item| match item {
        Item::Dim(dim) => Some(dim.words()),
        _ => None,
    });
    moved.unwrap()
}

#[test]
fn a_size_text_that_moves_along_its_line_stays_off_the_line() {
    let words = sized_beside(&[(P2::new(30.0, -4.0), P2::new(30.0, 20.0))]);
    assert!((words.at.x - 30.0).abs() > 5.0, "{words:?}");
    assert!((words.at.y - 1.0).abs() < 1e-6, "{words:?}");
}

#[test]
fn a_size_text_goes_under_its_line_when_an_edge_runs_along_above_it() {
    let edge = |y: f64| (P2::new(-90.0, y), P2::new(190.0, y));
    let words = sized_beside(&[edge(3.0), edge(6.0), edge(9.0)]);
    assert!(words.at.y + words.height < -0.9, "{words:?}");
}
