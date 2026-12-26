use std::f64::consts::TAU;

use super::{DEFAULT_PICK_RADIUS_MM, MAX_PICK_LIMIT, PickKind, PickOptions, pick_sheet};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Drawing, Hatch, Item, Sheet, Sign, TITLE, Tag, Words};

fn sample_sheet() -> Sheet {
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 400.0;
    sheet.height = 200.0;
    sheet.parts.push(Drawing {
        part: "shaft".to_owned(),
        paths: vec![Path2::Line(P2::new(40.0, 60.0), P2::new(140.0, 60.0))],
        axes: vec![Path2::Line(P2::new(35.0, 80.0), P2::new(145.0, 80.0))],
        faces: vec![P2::new(90.0, 70.0)],
        layer: None,
    });
    sheet.items.push(Item::Dim(Dim {
        a: P2::new(40.0, 60.0),
        b: P2::new(140.0, 60.0),
        line: P2::new(40.0, 40.0),
        turn: 0.0,
        label: "100".to_owned(),
        value: 100.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    }));
    sheet.items.push(Item::Sign(Box::new(Sign {
        name: "ARC_PART",
        at: P2::new(200.0, 100.0),
        turn: 0.0,
        parts: vec![Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Arc {
                center: P2::new(0.0, 0.0),
                radius: 6.0,
                from: 0.0,
                sweep: TAU,
            },
        })],
        tags: vec![Tag {
            name: "NUM",
            words: Words {
                at: P2::new(0.0, -1.5),
                text: "3".to_owned(),
                height: 3.5,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Text,
            },
        }],
        leads: Vec::new(),
        code: Some("gear_main".to_owned()),
        grid: None,
        layer: None,
    })));
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(250.0, 120.0), 0.0),
            (P2::new(300.0, 120.0), 0.0),
            (P2::new(300.0, 160.0), 0.0),
            (P2::new(250.0, 160.0), 0.0),
        ]],
        turn: 0.785,
        gap: 2.5,
        cross: false,
        phase: 0.0,
        origin: P2::new(0.0, 0.0),
    }));
    sheet.items.push(Item::Words(Words {
        at: P2::new(60.0, 150.0),
        text: "NOTE A".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
    sheet.frame.push(Item::Sign(Box::new(Sign {
        name: TITLE,
        at: P2::new(310.0, 10.0),
        turn: 0.0,
        parts: vec![Item::Stroke(Stroke {
            ink: Ink::Frame,
            path: Path2::Poly(vec![
                P2::new(0.0, 0.0),
                P2::new(80.0, 0.0),
                P2::new(80.0, 30.0),
                P2::new(0.0, 30.0),
                P2::new(0.0, 0.0),
            ]),
        })],
        tags: vec![Tag {
            name: "TITLE",
            words: Words {
                at: P2::new(10.0, 10.0),
                text: "GEARBOX".to_owned(),
                height: 3.5,
                turn: 0.0,
                anchor: Anchor::Left,
                ink: Ink::Text,
            },
        }],
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    })));
    sheet
}

#[test]
fn picks_part_edge_and_axis_and_dim() {
    let sheet = sample_sheet();
    let opts = PickOptions::default();

    let edge = pick_sheet(&sheet, 90.0, 60.0, opts);
    assert_eq!(edge.at_mm, [90.0, 60.0]);
    assert!(edge.total_in_radius >= 1);
    assert_eq!(edge.hits[0].kind, PickKind::PartEdge);
    assert_eq!(edge.hits[0].part, "shaft");
    assert!((edge.hits[0].distance_mm - 0.0).abs() < 1e-6);

    let axis = pick_sheet(
        &sheet,
        90.0,
        80.0,
        PickOptions {
            radius_mm: 2.0,
            ..opts
        },
    );
    assert_eq!(axis.hits[0].kind, PickKind::PartAxis);
    assert_eq!(axis.hits[0].part, "shaft");

    let dim = pick_sheet(
        &sheet,
        90.0,
        40.0,
        PickOptions {
            radius_mm: 3.0,
            ..opts
        },
    );
    assert_eq!(dim.hits[0].kind, PickKind::Dimension);
    assert_eq!(dim.hits[0].label, "100");
}

#[test]
fn picks_balloon_via_norm_and_mm_coords() {
    let sheet = sample_sheet();
    let norm = pick_sheet(
        &sheet,
        0.5,
        0.5,
        PickOptions {
            radius_mm: 8.0,
            norm: true,
            ..PickOptions::default()
        },
    );
    assert_eq!(norm.at_mm, [200.0, 100.0]);
    assert!(!norm.hits.is_empty());
    assert_eq!(norm.hits[0].kind, PickKind::Balloon);
    assert_eq!(norm.hits[0].part, "gear_main");
    assert_eq!(norm.hits[0].label, "3");
    assert!((norm.hits[0].distance_mm - 0.0).abs() < 1e-6);
}

#[test]
fn norm_maps_top_origin_to_sheet_height() {
    let sheet = sample_sheet();
    let hit = pick_sheet(
        &sheet,
        0.16,
        0.24,
        PickOptions {
            radius_mm: 10.0,
            norm: true,
            ..PickOptions::default()
        },
    );
    assert_eq!(hit.at_mm, [64.0, 152.0]);
    assert_eq!(hit.hits[0].kind, PickKind::Note);
    assert_eq!(hit.hits[0].label, "NOTE A");
}

#[test]
fn picks_hatch_interior_and_title_block() {
    let sheet = sample_sheet();
    let hatch = pick_sheet(
        &sheet,
        275.0,
        140.0,
        PickOptions {
            radius_mm: 2.0,
            ..PickOptions::default()
        },
    );
    assert_eq!(hatch.hits[0].kind, PickKind::Hatch);
    assert!((hatch.hits[0].distance_mm - 0.0).abs() < 1e-6);

    let title = pick_sheet(
        &sheet,
        350.0,
        25.0,
        PickOptions {
            radius_mm: 2.0,
            ..PickOptions::default()
        },
    );
    assert_eq!(title.hits[0].kind, PickKind::TitleBlock);
    assert_eq!(title.hits[0].view, "frame");
    assert!(title.hits[0].label.contains("GEARBOX"));
}

#[test]
fn out_of_bounds_empty_without_nearest_and_returns_nearest_when_asked() {
    let sheet = sample_sheet();
    let miss = pick_sheet(
        &sheet,
        900.0,
        900.0,
        PickOptions {
            radius_mm: DEFAULT_PICK_RADIUS_MM,
            nearest: false,
            ..PickOptions::default()
        },
    );
    assert_eq!(miss.total_in_radius, 0);
    assert!(miss.hits.is_empty());

    let fallback = pick_sheet(
        &sheet,
        900.0,
        900.0,
        PickOptions {
            radius_mm: DEFAULT_PICK_RADIUS_MM,
            limit: 1,
            nearest: true,
            ..PickOptions::default()
        },
    );
    assert_eq!(fallback.total_in_radius, 0);
    assert_eq!(fallback.hits.len(), 1);
}

#[test]
fn limit_is_clamped_and_sorting_is_deterministic() {
    let mut sheet = Sheet::blank(1.0);
    for idx in 0..24 {
        sheet.items.push(Item::Words(Words {
            at: P2::new(100.0, 100.0),
            text: format!("T{idx:02}"),
            height: 3.0,
            turn: 0.0,
            anchor: Anchor::Left,
            ink: Ink::Text,
        }));
    }
    let report = pick_sheet(
        &sheet,
        101.0,
        101.0,
        PickOptions {
            radius_mm: 10.0,
            limit: 100,
            ..PickOptions::default()
        },
    );
    assert_eq!(report.total_in_radius, 24);
    assert_eq!(report.hits.len(), MAX_PICK_LIMIT);
    let again = pick_sheet(
        &sheet,
        101.0,
        101.0,
        PickOptions {
            radius_mm: 10.0,
            limit: 100,
            ..PickOptions::default()
        },
    );
    assert_eq!(report.hits, again.hits);
}
