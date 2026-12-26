use super::{M6Report, audit_m6};
use crate::check::layout::PART;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Dim, Item, Lead, Sheet, Sign, Tag, Words};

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

fn text(x: f64, y: f64, value: &str) -> Item {
    Item::Words(Words {
        at: P2::new(x, y),
        text: value.to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    })
}

fn stroke(a: (f64, f64), b: (f64, f64), ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
    })
}

fn dim(a: (f64, f64), b: (f64, f64), line_y: f64, label: &str) -> Item {
    Item::Dim(Dim {
        a: P2::new(a.0, a.1),
        b: P2::new(b.0, b.1),
        line: P2::new(a.0, line_y),
        turn: 0.0,
        label: label.to_owned(),
        value: (b.0 - a.0).abs(),
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    })
}

fn balloon(x: f64, y: f64, label: &str) -> Item {
    Item::Sign(Box::new(Sign {
        name: PART,
        at: P2::new(x, y),
        turn: 0.0,
        parts: vec![Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Arc {
                center: P2::default(),
                radius: 5.0,
                from: 0.0,
                sweep: std::f64::consts::TAU,
            },
        })],
        tags: vec![Tag {
            name: "NUMBER",
            words: Words {
                at: P2::new(0.0, -1.75),
                text: label.to_owned(),
                height: 3.5,
                turn: 0.0,
                anchor: Anchor::Middle,
                ink: Ink::Dim,
            },
        }],
        leads: vec![Lead {
            points: vec![P2::new(x - 10.0, y), P2::new(x - 5.0, y)],
            dot: false,
            arrow: 2.5,
        }],
        code: None,
        grid: None,
        layer: None,
    }))
}

#[test]
fn clean_sheet_reports_zero_across_all_m6_invariants() {
    let mut sheet = framed_sheet();
    sheet.frame.push(text(230.0, 25.0, "TITLE"));
    sheet.items.extend([
        stroke((40.0, 80.0), (120.0, 80.0), Ink::Outline),
        stroke((120.0, 80.0), (120.0, 140.0), Ink::Outline),
        dim((40.0, 80.0), (120.0, 80.0), 65.0, "80"),
        text(80.0, 160.0, "VIEW A"),
        balloon(50.0, 150.0, "1"),
        balloon(110.0, 150.0, "2"),
    ]);
    let report = audit_m6(&sheet);
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(report.total(), 0);
    assert_eq!(report.counts(), (0, 0, 0, 0));
}

#[test]
fn catches_balloon_circle_and_text_collisions() {
    let mut hit = framed_sheet();
    hit.items
        .extend([balloon(60.0, 120.0, "1"), balloon(66.0, 120.0, "2")]);
    let report = audit_m6(&hit);
    assert_eq!(report.counts(), (1, 0, 0, 0), "{report:?}");
    assert_eq!(report.balloon_overlaps[0].a, "1");
    assert_eq!(report.balloon_overlaps[0].b, "2");
    assert!((report.balloon_overlaps[0].at[0] - 63.0).abs() < 1e-6);
    assert!((report.balloon_overlaps[0].at[1] - 120.0).abs() < 1e-6);

    let mut on_text = framed_sheet();
    on_text
        .items
        .extend([balloon(60.0, 120.0, "3"), text(62.0, 120.0, "50")]);
    let report = audit_m6(&on_text);
    assert_eq!(report.balloon_overlaps.len(), 1, "{report:?}");
    assert_eq!(report.balloon_overlaps[0].a, "3");
    assert_eq!(report.balloon_overlaps[0].b, "50");
}

#[test]
fn catches_text_overlaps_across_items_and_frame() {
    let mut bad = framed_sheet();
    bad.items
        .extend([text(80.0, 100.0, "100"), text(82.0, 100.5, "200")]);
    let report = audit_m6(&bad);
    assert_eq!(report.counts(), (0, 1, 0, 0), "{report:?}");
    assert_eq!(report.text_overlaps[0].a, "100");
    assert_eq!(report.text_overlaps[0].b, "200");

    let mut same_spot_diff = framed_sheet();
    same_spot_diff
        .items
        .extend([text(80.0, 100.0, "100"), text(80.0, 100.0, "200")]);
    let report = audit_m6(&same_spot_diff);
    assert_eq!(report.counts(), (0, 1, 0, 0), "{report:?}");

    let mut frame_hit = framed_sheet();
    frame_hit
        .frame
        .extend([text(220.0, 25.0, "PART"), text(222.0, 25.5, "REV")]);
    let report = audit_m6(&frame_hit);
    assert_eq!(report.counts(), (0, 1, 0, 0), "{report:?}");
}

#[test]
fn catches_frame_border_and_title_block_touches() {
    let mut text_out = framed_sheet();
    text_out.items.push(text(295.0, 120.0, "120"));
    assert_eq!(audit_m6(&text_out).counts(), (0, 0, 1, 0));

    let mut text_title = framed_sheet();
    text_title.items.push(text(220.0, 25.0, "45"));
    assert_eq!(audit_m6(&text_title).counts(), (0, 0, 1, 0));

    let mut balloon_out = framed_sheet();
    balloon_out.items.push(balloon(285.0, 120.0, "9"));
    assert_eq!(audit_m6(&balloon_out).counts(), (0, 0, 1, 0));

    let mut dim_out = framed_sheet();
    dim_out
        .items
        .push(dim((250.0, 100.0), (294.0, 100.0), 120.0, "44"));
    let report = audit_m6(&dim_out);
    assert!(
        report.frame_touches.iter().any(|h| h.b == "frame"),
        "{report:?}"
    );

    let mut dim_title = framed_sheet();
    dim_title
        .items
        .push(dim((160.0, 25.0), (200.0, 25.0), 25.0, "40"));
    let report = audit_m6(&dim_title);
    assert!(
        report.frame_touches.iter().any(|h| h.b == "title_block"),
        "{report:?}"
    );
}

#[test]
fn catches_duplicate_text_and_segment_overprints() {
    let mut dup_text = framed_sheet();
    dup_text
        .items
        .extend([text(80.0, 100.0, "100"), text(80.0, 100.0, "100")]);
    let report = audit_m6(&dup_text);
    assert_eq!(report.counts(), (0, 0, 0, 1), "{report:?}");
    assert_eq!(report.duplicate_overprints[0].a, "100");
    assert_eq!(report.duplicate_overprints[0].b, "100");

    let mut rotated_same = framed_sheet();
    rotated_same.items.extend([
        text(80.0, 100.0, "100"),
        Item::Words(Words {
            at: P2::new(80.0, 100.0),
            text: "100".to_owned(),
            height: 3.5,
            turn: std::f64::consts::FRAC_PI_2,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        }),
    ]);
    let report = audit_m6(&rotated_same);
    assert_eq!(report.duplicate_overprints.len(), 0, "{report:?}");
    assert_eq!(report.text_overlaps.len(), 1, "{report:?}");

    let mut dup_seg = framed_sheet();
    dup_seg.items.extend([
        stroke((30.0, 60.0), (90.0, 60.0), Ink::Outline),
        stroke((90.0, 60.0), (30.0, 60.0), Ink::Outline),
        stroke((90.0, 60.0), (140.0, 60.0), Ink::Outline),
        stroke((30.0, 70.0), (90.0, 70.0), Ink::Outline),
    ]);
    let report = audit_m6(&dup_seg);
    assert_eq!(report.counts(), (0, 0, 0, 1), "{report:?}");
    assert!(
        report.duplicate_overprints[0]
            .detail
            .contains("duplicate segment"),
        "{report:?}"
    );
}

#[test]
fn audit_m6_is_deterministic() {
    let mut sheet = framed_sheet();
    sheet.items.extend([
        balloon(60.0, 120.0, "1"),
        balloon(66.0, 120.0, "2"),
        text(100.0, 100.0, "A"),
        text(100.5, 100.0, "B"),
        text(295.0, 120.0, "OUT"),
        stroke((40.0, 70.0), (80.0, 70.0), Ink::Outline),
        stroke((40.0, 70.0), (80.0, 70.0), Ink::Outline),
    ]);
    let first: M6Report = audit_m6(&sheet);
    let second: M6Report = audit_m6(&sheet);
    assert_eq!(first, second);
    assert_eq!(first.total(), 4);
    assert!(!first.is_clean());
}
