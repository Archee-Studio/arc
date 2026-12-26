use std::collections::HashSet;
use std::f64::consts::FRAC_PI_4;

use arc_cad::{Hatch, Item, Lead, LeaderIssueKind, P2, Sheet, Sign, compose, leader_issues, tally};

use crate::{dxf_doc, load};

fn leader_item(from: P2, angle_deg: f64, len: f64) -> Item {
    let rad = angle_deg.to_radians();
    let to = P2::new(from.x + len * rad.cos(), from.y + len * rad.sin());
    Item::Lead(Lead {
        points: vec![from, to, to.shift(8.0, 0.0)],
        dot: false,
        arrow: 3.0,
    })
}

fn hatch_box(low: P2, high: P2, turn: f64) -> Item {
    Item::Hatch(Hatch {
        loops: vec![vec![
            (low, 0.0),
            (P2::new(high.x, low.y), 0.0),
            (high, 0.0),
            (P2::new(low.x, high.y), 0.0),
        ]],
        turn,
        gap: 3.0,
        cross: false,
        phase: 0.0,
        origin: P2::new(0.0, 0.0),
    })
}

#[test]
fn iso129_12_accepts_oblique_leaders_and_flags_flat_or_steep_stems() {
    let mut valid = Sheet::blank(1.0);
    for angle in [15.0, 30.0, 45.0, 60.0, 75.0] {
        valid
            .items
            .push(leader_item(P2::new(20.0, 20.0), angle, 25.0));
    }
    assert!(leader_issues(&valid).is_empty());
    assert_eq!(tally(&valid).leader_angle, 0);

    for bad_angle in [0.0, 8.0, 82.0, 90.0] {
        let mut sheet = Sheet::blank(1.0);
        sheet
            .items
            .push(leader_item(P2::new(20.0, 20.0), bad_angle, 25.0));
        let found = leader_issues(&sheet);
        assert_eq!(found.len(), 1, "angle={bad_angle}");
        assert_eq!(found[0].kind, LeaderIssueKind::ShallowOrSteep);
        assert_eq!(tally(&sheet).leader_angle, 1);
    }

    let mut frame_sheet = Sheet::blank(1.0);
    frame_sheet.items.push(Item::Sign(Box::new(Sign {
        name: "ARC_FRAME",
        at: P2::new(50.0, 50.0),
        turn: 0.0,
        parts: Vec::new(),
        tags: Vec::new(),
        leads: vec![Lead {
            points: vec![P2::new(50.0, 20.0), P2::new(50.0, 50.0)],
            dot: false,
            arrow: 3.0,
        }],
        code: None,
        grid: None,
        layer: None,
    })));
    assert!(leader_issues(&frame_sheet).is_empty());

    let mut balloon_sheet = Sheet::blank(1.0);
    balloon_sheet.items.push(Item::Sign(Box::new(Sign {
        name: "ARC_PART",
        at: P2::new(50.0, 50.0),
        turn: 0.0,
        parts: Vec::new(),
        tags: Vec::new(),
        leads: vec![Lead {
            points: vec![P2::new(10.0, 10.0), P2::new(40.0, 12.0)],
            dot: true,
            arrow: 3.0,
        }],
        code: None,
        grid: None,
        layer: None,
    })));
    let found = leader_issues(&balloon_sheet);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, LeaderIssueKind::ShallowOrSteep);
}

#[test]
fn iso129_12_flags_leaders_parallel_to_crossed_hatching() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(hatch_box(
        P2::new(0.0, 0.0),
        P2::new(100.0, 100.0),
        FRAC_PI_4,
    ));
    sheet
        .items
        .push(leader_item(P2::new(10.0, 10.0), 47.0, 30.0));
    let found = leader_issues(&sheet);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, LeaderIssueKind::ParallelToHatch);
    assert_eq!(tally(&sheet).leader_angle, 1);

    let mut cross = Sheet::blank(1.0);
    cross.items.push(hatch_box(
        P2::new(0.0, 0.0),
        P2::new(100.0, 100.0),
        3.0 * FRAC_PI_4,
    ));
    cross
        .items
        .push(leader_item(P2::new(80.0, 10.0), 135.0, 30.0));
    let found = leader_issues(&cross);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, LeaderIssueKind::ParallelToHatch);

    let mut angled = Sheet::blank(1.0);
    angled.items.push(hatch_box(
        P2::new(0.0, 0.0),
        P2::new(100.0, 100.0),
        FRAC_PI_4,
    ));
    angled
        .items
        .push(leader_item(P2::new(10.0, 10.0), 25.0, 30.0));
    angled
        .items
        .push(leader_item(P2::new(100.0, 100.0), 45.0, 20.0));
    assert!(leader_issues(&angled).is_empty());
}

#[test]
fn dimensions_avoid_duplicate_labels_at_same_spot() {
    let src = "part stepped {\n  a = cylinder { d = 40 mm, length = 30 mm }\n  b = cylinder { d = 25 mm, length = 20 mm }\n  join b on a.end\n  cad = { standard = \"ISO\", views = [\"front\"] }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let mut seen: HashSet<(String, String, String)> = HashSet::new();
    for item in &sheet.items {
        if let Item::Dim(dim) = item {
            let key = (
                dim.label.clone(),
                format!("{:.0}", dim.line.x),
                format!("{:.0}", dim.line.y),
            );
            assert!(seen.insert(key.clone()), "duplicate dim {key:?}");
        }
    }
    assert!(!seen.is_empty());
}

#[test]
fn exported_dim_styles_enable_opaque_text_mask() {
    let src = "part block_part {\n  body = block { length = 50 mm, width = 30 mm, height = 20 mm }\n  cad = { standard = \"ISO\", views = [\"front\", \"top\"] }\n}\n";
    let (built, made) = load(src);
    let (sheet, _) = compose(&built, &made, &|| Vec::new());
    let doc = dxf_doc(&sheet);
    for style_name in ["ARC", "ARC_DOT"] {
        let style = doc.dim_styles.get(style_name).unwrap();
        assert_eq!(style.dimtfill, 1, "{style_name}");
    }
}
