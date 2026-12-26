use std::f64::consts::PI;

use super::bijection::prove_bijection;
use super::hatch_proof::prove_hatch_alternation;
use super::views_proof::{ViewBox, prove_view_bounds, prove_views};
use super::watermark::{
    WATERMARK_PREFIX, WatermarkStatus, sha256_hex, stamp_dxf_comment, stamp_watermark,
    verify_watermark,
};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::grid::{Grid, Slot};
use crate::paper::{Anchor, Dim, Hatch, Item, STACK, Sheet, Sign, TABLE, TITLE, Tag, Words};

fn framed_sheet() -> Sheet {
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 297.0;
    sheet.height = 210.0;
    let corners = [
        P2::new(10.0, 10.0),
        P2::new(287.0, 10.0),
        P2::new(287.0, 200.0),
        P2::new(10.0, 200.0),
    ];
    let line = |a, b| {
        Item::Stroke(Stroke {
            ink: Ink::Frame,
            path: Path2::Line(a, b),
        })
    };
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        sheet.frame.push(line(*a, *b));
    }
    sheet.frame.extend([
        line(P2::new(180.0, 10.0), P2::new(180.0, 40.0)),
        line(P2::new(180.0, 40.0), P2::new(287.0, 40.0)),
    ]);
    sheet
}

fn slot(row: usize, column: usize, text: &str) -> Slot {
    Slot {
        row,
        column,
        down: 1,
        across: 1,
        text: text.to_owned(),
        height: 3.5,
        anchor: Anchor::Middle,
    }
}

#[derive(Clone, Copy)]
enum HeadPos {
    Top,
    Bottom,
}

#[derive(Clone, Copy)]
enum HatchKind {
    Single,
    Cross,
}

fn bom_table(head: &str, rows: &[&str], pos: HeadPos) -> Item {
    let total_rows = rows.len() + 1;
    let mut slots = Vec::with_capacity(total_rows * 2);
    if matches!(pos, HeadPos::Top) {
        slots.push(slot(0, 0, head));
        slots.push(slot(0, 1, "NAME"));
        for (idx, val) in rows.iter().enumerate() {
            slots.push(slot(idx + 1, 0, val));
            slots.push(slot(idx + 1, 1, "PART"));
        }
    } else {
        for (idx, val) in rows.iter().enumerate() {
            slots.push(slot(idx, 0, val));
            slots.push(slot(idx, 1, "PART"));
        }
        slots.push(slot(total_rows - 1, 0, head));
        slots.push(slot(total_rows - 1, 1, "NAME"));
    }
    Item::Sign(Box::new(Sign {
        name: TABLE,
        at: P2::new(200.0, 50.0),
        turn: 0.0,
        parts: Vec::new(),
        tags: Vec::new(),
        leads: Vec::new(),
        code: None,
        grid: Some(Grid {
            columns: vec![15.0, 40.0],
            rows: vec![7.0; total_rows],
            text: 3.5,
            slots,
        }),
        layer: None,
    }))
}

fn balloon(x: f64, y: f64, label: &str) -> Item {
    Item::Sign(Box::new(Sign {
        name: "ARC_PART",
        at: P2::new(x, y),
        turn: 0.0,
        parts: Vec::new(),
        tags: vec![Tag {
            name: "NUMBER",
            words: Words {
                at: P2::default(),
                text: label.to_owned(),
                height: 3.5,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Dim,
            },
        }],
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    }))
}

fn dim_label(label: &str) -> Item {
    Item::Dim(Dim {
        a: P2::new(20.0, 100.0),
        b: P2::new(60.0, 100.0),
        line: P2::new(20.0, 85.0),
        turn: 0.0,
        label: label.to_owned(),
        value: 40.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    })
}

fn rect_hatch(x0: f64, y0: f64, x1: f64, y1: f64, deg: f64, gap: f64, kind: HatchKind) -> Item {
    Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(x0, y0), 0.0),
            (P2::new(x1, y0), 0.0),
            (P2::new(x1, y1), 0.0),
            (P2::new(x0, y1), 0.0),
        ]],
        turn: deg.to_radians(),
        gap,
        cross: matches!(kind, HatchKind::Cross),
        phase: 0.0,
        origin: P2::default(),
    })
}

fn rect_outline(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Item> {
    let pts = [
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ];
    pts.iter()
        .zip(pts.iter().cycle().skip(1))
        .map(|(&a, &b)| {
            Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Line(a, b),
            })
        })
        .collect()
}

fn view_label(x: f64, y: f64, text: &str) -> Item {
    Item::Words(Words {
        at: P2::new(x, y),
        text: text.to_owned(),
        height: 4.0,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    })
}

#[test]
fn fv42_bijection_pass_and_fit_coverage() {
    let mut sheet = framed_sheet();
    sheet
        .frame
        .push(bom_table("POS.", &["1", "2", "3"], HeadPos::Bottom));
    sheet.items.extend([
        balloon(40.0, 150.0, "1"),
        balloon(70.0, 150.0, "2"),
        balloon(100.0, 150.0, "3"),
        dim_label("\u{2300}40 H7/g6"),
        dim_label("\u{2300}25 \u{b1}0.05"),
        dim_label(&format!("\u{2300}30 {STACK}+0.03{STACK}0{STACK}")),
        dim_label("\u{2300}20H7"),
        dim_label("%%c16 k6"),
        dim_label("\u{2300}12 +0.02 -0.01"),
        dim_label("\u{2300}50"),
        dim_label("\u{2300}140 M12"),
        dim_label("80"),
    ]);
    let report = prove_bijection(&sheet);
    assert!(report.is_bijection(), "{report:?}");
    assert_eq!(report.bom_parts, vec![1, 2, 3]);
    assert_eq!(report.balloon_parts, vec![1, 2, 3]);
    assert!(report.missing.is_empty());
    assert!(report.unknown.is_empty());
    assert!(report.duplicates.is_empty());
    assert_eq!(report.toleranced_diameters, 6);
    assert_eq!(report.bare_diameters, 2);
    assert_eq!(report.diameter_total(), 8);
    assert!((report.fit_coverage() - 0.75).abs() < 1e-9);
}

#[test]
fn fv42_bijection_catches_missing_unknown_and_duplicates() {
    let mut sheet = framed_sheet();
    sheet
        .frame
        .push(bom_table("STT", &["1", "2", "3", "2"], HeadPos::Top));
    sheet.items.extend([
        balloon(40.0, 150.0, "1"),
        balloon(60.0, 150.0, "1"),
        balloon(80.0, 150.0, "4"),
    ]);
    let report = prove_bijection(&sheet);
    assert!(!report.is_bijection());
    assert_eq!(report.missing, vec![2, 3]);
    assert_eq!(report.unknown, vec![4]);
    assert_eq!(report.duplicates, vec![1, 2]);
}

#[test]
fn fv42_bijection_empty_and_items_table_fallback() {
    let empty = framed_sheet();
    let report = prove_bijection(&empty);
    assert!(report.is_bijection());
    assert_eq!(report.diameter_total(), 0);
    assert!((report.fit_coverage() - 1.0).abs() < 1e-9);

    let mut fallback = framed_sheet();
    fallback
        .items
        .push(bom_table("ITEM", &["1", "2"], HeadPos::Top));
    fallback.items.push(balloon(40.0, 100.0, "1"));
    fallback.items.push(balloon(60.0, 100.0, "2"));
    assert!(prove_bijection(&fallback).is_bijection());
}

#[test]
fn fv43_hatch_alternation_passes_when_distinct_or_separated() {
    let mut alternating = framed_sheet();
    alternating.items.extend([
        rect_hatch(20.0, 60.0, 50.0, 100.0, 45.0, 2.0, HatchKind::Single),
        rect_hatch(50.0, 60.0, 80.0, 100.0, 135.0, 2.0, HatchKind::Single),
        rect_hatch(80.0, 60.0, 110.0, 100.0, 135.0, 3.5, HatchKind::Single),
        rect_hatch(110.0, 60.0, 140.0, 100.0, 142.0, 3.5, HatchKind::Single),
        rect_hatch(140.0, 60.0, 170.0, 100.0, 142.0, 3.5, HatchKind::Cross),
        rect_hatch(200.0, 60.0, 230.0, 100.0, 45.0, 2.0, HatchKind::Single),
    ]);
    let report = prove_hatch_alternation(&alternating);
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(report.checked_regions, 6);
    assert_eq!(report.adjacent_pairs, 4);
}

#[test]
fn fv43_hatch_alternation_catches_matching_adjacent_patterns() {
    let mut same = framed_sheet();
    same.items.extend([
        rect_hatch(20.0, 60.0, 50.0, 100.0, 45.0, 2.0, HatchKind::Single),
        rect_hatch(50.0, 60.0, 80.0, 100.0, 48.0, 2.15, HatchKind::Single),
    ]);
    let report = prove_hatch_alternation(&same);
    assert!(!report.is_clean());
    assert_eq!(report.conflicts.len(), 1, "{report:?}");
    let hit = &report.conflicts[0];
    assert_eq!((hit.first, hit.second), (0, 1));
    assert!((hit.at[0] - 50.0).abs() < 1e-6, "{hit:?}");
    assert!((hit.angle_a_deg - 45.0).abs() < 1e-6);
    assert!((hit.angle_b_deg - 48.0).abs() < 1e-6);

    let mut mod_pi = framed_sheet();
    mod_pi.items.extend([
        rect_hatch(20.0, 60.0, 50.0, 100.0, 45.0, 2.0, HatchKind::Single),
        rect_hatch(
            50.0,
            60.0,
            80.0,
            100.0,
            45.0 + PI.to_degrees(),
            2.0,
            HatchKind::Single,
        ),
    ]);
    assert_eq!(prove_hatch_alternation(&mod_pi).conflicts.len(), 1);

    let mut cross_same = framed_sheet();
    cross_same.items.extend([
        rect_hatch(20.0, 60.0, 50.0, 100.0, 45.0, 2.0, HatchKind::Cross),
        rect_hatch(50.0, 60.0, 80.0, 100.0, 135.0, 2.0, HatchKind::Cross),
    ]);
    assert_eq!(prove_hatch_alternation(&cross_same).conflicts.len(), 1);

    let mut nested = framed_sheet();
    nested.items.extend([
        rect_hatch(20.0, 60.0, 90.0, 130.0, 30.0, 2.0, HatchKind::Single),
        rect_hatch(35.0, 75.0, 70.0, 110.0, 30.0, 2.0, HatchKind::Single),
    ]);
    assert_eq!(prove_hatch_alternation(&nested).conflicts.len(), 1);
}

#[test]
fn fv44_views_pass_aligned_orthographic_trio() {
    let mut sheet = framed_sheet();
    sheet.items.extend(rect_outline(30.0, 110.0, 120.0, 170.0));
    sheet.items.push(view_label(75.0, 176.0, "FRONT"));
    sheet.items.extend(rect_outline(30.0, 30.0, 120.0, 80.0));
    sheet.items.push(view_label(75.0, 86.0, "TOP"));
    sheet.items.extend(rect_outline(150.0, 110.0, 210.0, 170.0));
    sheet.items.push(view_label(180.0, 176.0, "LEFT"));
    sheet.items.extend(rect_outline(225.0, 90.0, 275.0, 150.0));
    sheet.items.push(view_label(250.0, 156.0, "ISO"));

    let report = prove_views(&sheet);
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(report.views.len(), 4);
}

#[test]
fn fv44_views_catches_border_clip_overlap_and_misalignment() {
    let mut sheet = framed_sheet();
    sheet.frame.push(Item::Sign(Box::new(Sign {
        name: TITLE,
        at: P2::new(200.0, 50.0),
        turn: 0.0,
        parts: rect_outline(0.0, 0.0, 60.0, 25.0)
            .into_iter()
            .map(|item| match item {
                Item::Stroke(stroke) => Item::Stroke(Stroke {
                    ink: Ink::Outline,
                    path: stroke.path,
                }),
                other => other,
            })
            .collect(),
        tags: Vec::new(),
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    })));
    let views = vec![
        ViewBox {
            name: "Front".to_owned(),
            bounds: [5.0, 100.0, 100.0, 160.0],
        },
        ViewBox {
            name: "Top".to_owned(),
            bounds: [12.0, 20.0, 107.0, 80.0],
        },
        ViewBox {
            name: "Left".to_owned(),
            bounds: [90.0, 108.0, 170.0, 168.0],
        },
        ViewBox {
            name: "Detail".to_owned(),
            bounds: [195.0, 45.0, 240.0, 70.0],
        },
    ];
    let report = prove_view_bounds(&sheet, &views);
    assert!(!report.is_clean());
    assert_eq!(report.border_clips.len(), 1, "{report:?}");
    assert_eq!(report.border_clips[0].view, "Front");
    assert!(
        report
            .overlaps
            .iter()
            .any(|hit| hit.view == "Front" && hit.target == "Left"),
        "{report:?}"
    );
    assert!(
        report
            .overlaps
            .iter()
            .any(|hit| hit.view == "Detail" && hit.target.starts_with("reserved_")),
        "{report:?}"
    );
    assert!(
        report
            .misalignments
            .iter()
            .any(|m| m.axis == "x" && (m.delta_min_mm - 7.0).abs() < 1e-6),
        "{report:?}"
    );
    assert!(
        report
            .misalignments
            .iter()
            .any(|m| m.axis == "y" && (m.delta_min_mm - 8.0).abs() < 1e-6),
        "{report:?}"
    );

    let mut raw = framed_sheet();
    raw.items.extend(rect_outline(30.0, 110.0, 120.0, 170.0));
    raw.items.push(view_label(75.0, 176.0, "FRONT"));
    raw.items.extend(rect_outline(36.0, 30.0, 126.0, 80.0));
    raw.items.push(view_label(81.0, 86.0, "TOP"));
    let raw_report = prove_views(&raw);
    assert!(!raw_report.is_clean());
    assert_eq!(raw_report.misalignments.len(), 1, "{raw_report:?}");
}

#[test]
fn fv45_sha256_matches_nist_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"The quick brown fox jumps over the lazy dog"),
        "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
    );
}

#[test]
fn fv45_watermark_fresh_stale_missing_and_spoof_resistant() {
    let digest = sha256_hex(b"gearbox_housing_v1");
    let other = sha256_hex(b"gearbox_housing_v2");
    let tag = stamp_watermark(&digest.to_ascii_uppercase());
    assert_eq!(tag, format!("{WATERMARK_PREFIX}{digest}"));

    let dxf = format!(
        "0\nSECTION\n2\nHEADER\n999\nother comment\n{}0\nENDSEC\n0\nEOF\n",
        stamp_dxf_comment(&digest)
    );
    assert_eq!(verify_watermark(&dxf, &digest), WatermarkStatus::Fresh);
    assert!(verify_watermark(&dxf, &digest.to_ascii_uppercase()).is_fresh());

    let svg = format!("<!-- {tag} --><svg></svg>");
    assert_eq!(verify_watermark(&svg, &digest), WatermarkStatus::Fresh);

    let json = format!("{{\"watermark\":\"{tag}\"}}");
    assert_eq!(verify_watermark(&json, &digest), WatermarkStatus::Fresh);

    assert_eq!(
        verify_watermark(&dxf, &other),
        WatermarkStatus::Stale {
            found: digest.clone(),
            expected: other.clone(),
        }
    );

    assert_eq!(
        verify_watermark("0\nSECTION\n2\nHEADER\n0\nEOF\n", &digest),
        WatermarkStatus::Missing
    );
    assert_eq!(
        verify_watermark(&format!("{WATERMARK_PREFIX}   \n"), &digest),
        WatermarkStatus::Missing
    );

    let spoofed = format!("999\n{}\n999\n{}\n", stamp_watermark(&other), tag);
    assert_eq!(
        verify_watermark(&spoofed, &digest),
        WatermarkStatus::Stale {
            found: other,
            expected: digest,
        }
    );
}
