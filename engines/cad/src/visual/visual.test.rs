use std::f64::consts::{FRAC_PI_4, PI};

use arc_design::Design;
use arc_solid::Body;

use super::checks::{
    fast_check, validate_fit_callouts, validate_hatch_alternation,
    validate_oil_and_center_distance, validate_open_bounds, validate_sheet_layout,
};
use super::crops::{CropOptions, auto_crops, diff_sheets, mm_to_px_rect, top_crops};
use super::declutter::declutter;
use super::ground::{ground_index, where_drawn, where_drawn_all};
use super::risk::{risk_heatmap, risk_heatmap_grid};
use super::sheet_fit::{SheetFitRequest, recommend_sheet_fit};
use crate::check::audit_m6;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Drawing, Hatch, Item, Lead, Sheet, Sign, TABLE, TITLE, Words};

fn line_item(x0: f64, y0: f64, x1: f64, y1: f64, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(P2::new(x0, y0), P2::new(x1, y1)),
    })
}

fn words_item(x: f64, y: f64, text: &str) -> Item {
    Item::Words(Words {
        at: P2::new(x, y),
        text: text.to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    })
}

fn dim_item(x0: f64, y0: f64, x1: f64, y1: f64, line_y: f64, label: &str, value: f64) -> Item {
    Item::Dim(Dim {
        a: P2::new(x0, y0),
        b: P2::new(x1, y1),
        line: P2::new(x0, line_y),
        turn: 0.0,
        label: label.to_owned(),
        value,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    })
}

fn balloon_item(x: f64, y: f64, num: &str) -> Item {
    Item::Sign(Box::new(Sign {
        name: "ARC_PART",
        at: P2::new(x, y),
        turn: 0.0,
        parts: vec![Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Arc {
                center: P2::default(),
                radius: 4.0,
                from: 0.0,
                sweep: std::f64::consts::TAU,
            },
        })],
        tags: vec![crate::paper::Tag {
            name: "NO",
            words: Words {
                at: P2::default(),
                text: num.to_owned(),
                height: 3.5,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Text,
            },
        }],
        leads: vec![Lead {
            points: vec![P2::new(x - 15.0, y - 15.0), P2::new(x, y)],
            dot: true,
            arrow: 0.0,
        }],
        code: None,
        grid: None,
        layer: None,
    }))
}

fn rect_sign(name: &'static str, x0: f64, y0: f64, x1: f64, y1: f64) -> Item {
    Item::Sign(Box::new(Sign {
        name,
        at: P2::default(),
        turn: 0.0,
        parts: vec![
            line_item(x0, y0, x1, y0, Ink::Frame),
            line_item(x1, y0, x1, y1, Ink::Frame),
            line_item(x1, y1, x0, y1, Ink::Frame),
            line_item(x0, y1, x0, y0, Ink::Frame),
        ],
        tags: Vec::new(),
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    }))
}

fn rect_hatch(x0: f64, y0: f64, x1: f64, y1: f64, turn: f64, gap: f64) -> Item {
    Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(x0, y0), 0.0),
            (P2::new(x1, y0), 0.0),
            (P2::new(x1, y1), 0.0),
            (P2::new(x0, y1), 0.0),
        ]],
        turn,
        gap,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    })
}

fn load_design(src: &str) -> (Design, Vec<Body>) {
    let lib =
        arc_design::Library::load("test", &|_| Some(src.to_owned())).expect("library must load");
    let (design, bodies) = arc_design::design(&lib, None).expect("design must evaluate");
    (design, bodies)
}

#[test]
fn risk_heatmap_ranks_dense_quadrant_first() {
    let mut sheet = Sheet::blank(1.0);
    for i in 0..12 {
        let y = 200.0 + f64::from(i) * 2.0;
        sheet.items.push(line_item(40.0, y, 160.0, y, Ink::Outline));
    }
    sheet.items.push(words_item(60.0, 210.0, "A"));
    sheet.items.push(words_item(61.0, 211.0, "B"));
    sheet
        .items
        .push(dim_item(40.0, 200.0, 140.0, 200.0, 215.0, "100", 100.0));
    sheet
        .items
        .push(dim_item(40.0, 200.0, 140.0, 200.0, 217.0, "100", 100.0));
    sheet
        .items
        .push(rect_hatch(50.0, 200.0, 90.0, 230.0, FRAC_PI_4, 2.0));
    sheet
        .items
        .push(rect_hatch(70.0, 210.0, 110.0, 240.0, FRAC_PI_4, 2.0));

    let report = risk_heatmap(&sheet);
    assert_eq!(report.quadrants.len(), 4);
    assert_eq!(report.quadrants[0].name, "top_left");
    assert!(report.quadrants[0].score > report.quadrants[3].score);
    assert!(report.quadrants[0].stroke_density > 0.0);
    assert!(report.quadrants[0].text_proximity > 0.0);
    assert!(report.quadrants[0].dim_crowding > 0.0);
    assert!(report.quadrants[0].hatch_overlap > 0.0);

    let fine = risk_heatmap_grid(&sheet, 6, 4);
    assert_eq!(fine.ranked_zones.len(), 24);
}

#[test]
fn auto_crops_prioritize_m6_hits_and_flip_px_y() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(balloon_item(100.0, 100.0, "1"));
    sheet.items.push(balloon_item(102.0, 100.0, "2"));
    sheet
        .items
        .push(line_item(250.0, 150.0, 350.0, 200.0, Ink::Outline));

    let m6 = audit_m6(&sheet);
    assert!(!m6.balloon_overlaps.is_empty());

    let opts = CropOptions::for_sheet(&sheet);
    let crops = auto_crops(&sheet, &m6, opts);
    assert!(!crops.is_empty());
    assert!(crops.len() <= 4);
    assert!(crops[0].source.starts_with("m6:"));
    assert!(crops[0].rect_px[2] > 0 && crops[0].rect_px[3] > 0);

    let px_top = mm_to_px_rect([0.0, 247.0, 42.0, 50.0], 420.0, 297.0, 1600, 1000);
    assert_eq!(px_top[0], 0);
    assert_eq!(px_top[1], 0);
    let top_only = top_crops(&sheet);
    assert!(!top_only.is_empty());
}

#[test]
fn ground_maps_part_and_face_queries_to_views() {
    let mut sheet = Sheet::blank(1.0);
    sheet
        .items
        .push(line_item(40.0, 60.0, 100.0, 120.0, Ink::Outline));
    sheet.items.push(words_item(70.0, 45.0, "front"));
    sheet
        .items
        .push(line_item(200.0, 60.0, 260.0, 120.0, Ink::Outline));
    sheet.items.push(words_item(230.0, 45.0, "right"));
    sheet.parts.push(Drawing {
        part: "gearbox.shaft".to_owned(),
        paths: vec![
            Path2::Line(P2::new(45.0, 70.0), P2::new(95.0, 70.0)),
            Path2::Line(P2::new(45.0, 90.0), P2::new(95.0, 90.0)),
            Path2::Line(P2::new(205.0, 80.0), P2::new(255.0, 80.0)),
        ],
        axes: vec![Path2::Line(P2::new(40.0, 80.0), P2::new(100.0, 80.0))],
        faces: vec![P2::new(70.0, 80.0)],
        layer: None,
    });

    let hits = where_drawn(&sheet, "gearbox.shaft.top");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].view_name, "front");
    assert_eq!(hits[0].visible_stroke_count, 2);
    assert_eq!(hits[0].axis_count, 1);
    assert_eq!(hits[0].face_marker_count, 1);
    assert_eq!(hits[1].view_name, "right");
    assert_eq!(hits[1].visible_stroke_count, 1);

    let all = where_drawn_all(&sheet);
    assert_eq!(all.len(), 2);
    let idx = ground_index(&sheet);
    assert_eq!(idx.get("gearbox.shaft").map(Vec::len), Some(2));
}

#[test]
fn declutter_spreads_parallel_dims_and_crowded_balloons() {
    let mut sheet = Sheet::blank(1.0);
    sheet
        .items
        .push(dim_item(50.0, 100.0, 150.0, 100.0, 120.0, "100", 100.0));
    sheet
        .items
        .push(dim_item(50.0, 100.0, 150.0, 100.0, 121.0, "100", 100.0));
    sheet.items.push(balloon_item(220.0, 140.0, "1"));
    sheet.items.push(balloon_item(222.0, 140.0, "2"));

    let before_m6 = audit_m6(&sheet).total();
    let report = declutter(&mut sheet);
    assert!(report.moved_dims >= 1);
    assert!(report.moved_balloons >= 1);
    assert!(report.remaining_m6_hits < before_m6);

    let dims: Vec<f64> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.line.y),
            _ => None,
        })
        .collect();
    assert!((dims[0] - dims[1]).abs() >= 6.5);
}

#[test]
fn sheet_fit_selects_iso_sheet_and_scale_with_margin() {
    let small = recommend_sheet_fit(&SheetFitRequest::new([80.0, 60.0, 40.0]));
    assert!(["A4", "A3", "A2", "A1", "A0"].contains(&small.sheet));
    assert!(small.meets_margin);
    assert!(small.margin_fraction >= 0.15);

    let medium = recommend_sheet_fit(&SheetFitRequest {
        extents_mm: [240.0, 180.0, 160.0],
        view_count: 3,
        has_bom: true,
        bom_rows: 8,
        min_margin_frac: 0.15,
    });
    assert!(medium.meets_margin);
    assert!(medium.margin_fraction >= 0.15);
    assert!(medium.bom_height_mm > 0.0);
    assert!(["2:1", "1:1", "1:2", "1:2.5", "1:5", "1:10"].contains(&medium.scale_label.as_str()));
}

#[test]
fn open_bounds_validator_flags_disjoint_and_zero_area() {
    let bad_zero = "arc 0.1.0\npart asm {\n  cad = { open = [{ of = \"body\", outline = [[0 mm, 0 mm], [10 mm, 0 mm], [20 mm, 0 mm]] }] }\n  body = cylinder { d = 40 mm, length = 40 mm }\n}\n";
    let (d1, b1) = load_design(bad_zero);
    let issues1 = validate_open_bounds(&d1, &b1);
    assert_eq!(issues1.len(), 1);
    assert_eq!(issues1[0].reason, "zero_area");

    let bad_far = "arc 0.1.0\npart asm {\n  cad = { open = [{ of = \"body\", outline = [[200 mm, 200 mm], [240 mm, 200 mm], [240 mm, 240 mm]] }] }\n  body = cylinder { d = 40 mm, length = 40 mm }\n}\n";
    let (d2, b2) = load_design(bad_far);
    let issues2 = validate_open_bounds(&d2, &b2);
    assert_eq!(issues2.len(), 1);
    assert_eq!(issues2[0].reason, "disjoint_from_target");

    let ok_src = "arc 0.1.0\npart asm {\n  cad = { open = [{ of = \"body\", outline = [[-10 mm, -10 mm], [10 mm, -10 mm], [10 mm, 10 mm], [-10 mm, 10 mm]] }] }\n  body = cylinder { d = 40 mm, length = 40 mm }\n}\n";
    let (d3, b3) = load_design(ok_src);
    assert!(validate_open_bounds(&d3, &b3).is_empty());
}

#[test]
fn hatch_alternation_validator_emits_alternate_angle_fix() {
    let mut sheet = Sheet::blank(1.0);
    sheet
        .items
        .push(rect_hatch(20.0, 20.0, 60.0, 60.0, FRAC_PI_4, 2.0));
    sheet
        .items
        .push(rect_hatch(60.0, 20.0, 100.0, 60.0, FRAC_PI_4, 2.0));
    let fixes = validate_hatch_alternation(&sheet);
    assert_eq!(fixes.len(), 1);
    assert!((fixes[0].suggested_angle_deg - 135.0).abs() < 1.0);

    let mut clean = Sheet::blank(1.0);
    clean
        .items
        .push(rect_hatch(20.0, 20.0, 60.0, 60.0, FRAC_PI_4, 2.0));
    clean
        .items
        .push(rect_hatch(60.0, 20.0, 100.0, 60.0, 3.0 * PI / 4.0, 2.0));
    assert!(validate_hatch_alternation(&clean).is_empty());
}

#[test]
fn fit_oil_cd_and_layout_validators_catch_missing_items() {
    let src = "arc 0.1.0\npart gearbox {\n  centre_distance = 120 mm\n  cad = { level = \"oil\" }\n  bearing = cylinder { d = 20 mm, length = 20 mm }\n  body = cylinder { d = 60 mm, length = 100 mm }\n  join body on bearing\n}\n";
    let (design, bodies) = load_design(src);
    let mut sheet = Sheet::blank(1.0);
    assert!(!validate_fit_callouts(&design, &sheet).is_empty());
    let stage = validate_oil_and_center_distance(&design, &sheet);
    assert!(stage.iter().any(|i| i.kind == "missing_oil_level"));
    assert!(stage.iter().any(|i| i.kind == "missing_center_distance"));

    sheet.items.push(words_item(40.0, 80.0, "H7/k6"));
    sheet.items.push(words_item(40.0, 90.0, "OIL MAX / MIN"));
    sheet
        .items
        .push(dim_item(50.0, 50.0, 170.0, 50.0, 40.0, "120", 120.0));
    assert!(validate_fit_callouts(&design, &sheet).is_empty());
    assert!(validate_oil_and_center_distance(&design, &sheet).is_empty());

    let fast = fast_check(&design, &bodies, &sheet);
    assert!(fast.passed);
    assert!(fast.elapsed_ms < 200.0);
}

#[test]
fn layout_validator_detects_title_table_and_border_collisions() {
    let mut sheet = Sheet::blank(1.0);
    sheet.frame.push(rect_sign(TITLE, 230.0, 10.0, 410.0, 66.0));
    sheet
        .frame
        .push(rect_sign(TABLE, 230.0, 50.0, 410.0, 120.0));
    let hits = validate_sheet_layout(&sheet);
    assert!(
        hits.iter()
            .any(|c| c.a.starts_with("title_block") && c.b.starts_with("table"))
    );

    let mut clean = Sheet::blank(1.0);
    clean.frame.push(rect_sign(TITLE, 230.0, 10.0, 410.0, 66.0));
    clean
        .frame
        .push(rect_sign(TABLE, 230.0, 70.0, 410.0, 130.0));
    assert!(validate_sheet_layout(&clean).is_empty());
}

#[test]
fn diff_sheets_reports_entity_deltas_overlap_and_regions() {
    let mut old = Sheet::blank(1.0);
    old.items
        .push(line_item(40.0, 40.0, 120.0, 40.0, Ink::Outline));
    old.items
        .push(line_item(40.0, 80.0, 120.0, 80.0, Ink::Outline));
    old.items.push(words_item(60.0, 50.0, "OLD"));

    let mut new = Sheet::blank(1.0);
    new.items
        .push(line_item(40.0, 40.0, 120.0, 40.0, Ink::Outline));
    new.items
        .push(line_item(220.0, 180.0, 300.0, 180.0, Ink::Outline));
    new.items.push(words_item(60.0, 50.0, "NEW"));

    let same = diff_sheets(&old, &old);
    assert!((same.ink_overlap_score - 1.0).abs() < 1e-6);
    assert!(same.changed_regions_mm.is_empty());

    let diff = diff_sheets(&old, &new);
    assert_eq!(diff.strokes.unchanged, 1);
    assert_eq!(diff.strokes.added, 1);
    assert_eq!(diff.strokes.removed, 1);
    assert_eq!(diff.texts.added, 1);
    assert_eq!(diff.texts.removed, 1);
    assert!(diff.ink_overlap_score < 1.0);
    assert!(!diff.changed_regions_mm.is_empty());
}

#[test]
fn guards_non_finite_sheet_sizes_tiny_declutter_bow_angle_and_negative_arc() {
    let mut bad = Sheet::blank(1.0);
    bad.width = f64::NAN;
    bad.height = -10.0;
    bad.items.push(line_item(0.0, 0.0, 5.0, 5.0, Ink::Outline));
    let risk = risk_heatmap(&bad);
    assert!(risk.quadrants.iter().all(|z| z.score.is_finite()));

    let mut tiny = Sheet::blank(1.0);
    tiny.width = 4.0;
    tiny.height = 4.0;
    tiny.items.push(balloon_item(2.0, 2.0, "1"));
    tiny.items.push(balloon_item(2.1, 2.0, "2"));
    let _ = declutter(&mut tiny);

    assert!(matches!(
        crate::flat::bow(P2::new(0.0, 0.0), P2::new(10.0, 0.0), f64::NAN),
        Path2::Line(_, _)
    ));
    assert!(matches!(
        crate::flat::bow(P2::new(0.0, 0.0), P2::new(10.0, 0.0), f64::INFINITY),
        Path2::Line(_, _)
    ));

    let deg_angle = crate::angle::Angle {
        center: P2::new(10.0, 10.0),
        from: 0.0,
        sweep: 0.5,
        r: 0.0,
        starts: (0.0, 0.0),
        label: "30\u{b0}".to_owned(),
        long: None,
        spot: None,
        layer: None,
    };
    assert!(deg_angle.parts().is_empty());
    let words = deg_angle.words();
    assert!(words.at.x.is_finite() && words.at.y.is_finite());

    let mut neg_arc = Sheet::blank(1.0);
    neg_arc.items.push(Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Arc {
            center: P2::new(100.0, 100.0),
            radius: -20.0,
            from: 0.0,
            sweep: std::f64::consts::TAU,
        },
    }));
    let report = crate::check::prove_views(&neg_arc);
    assert_eq!(report.views.len(), 1);
    let [x0, y0, x1, y1] = report.views[0].bounds;
    assert!(x0 < x1 && y0 < y1);
}
