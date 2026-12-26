use super::{skipped, svg};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Dim, Item, Sheet};

fn seg(a: (f64, f64), b: (f64, f64), ink: Ink) -> Item {
    Item::Stroke(Stroke {
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        ink,
    })
}

#[test]
fn dedup_emits_single_line_with_highest_priority_class() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items = vec![
        seg((20.0, 0.0), (0.0, 0.0), Ink::Center),
        seg((0.0, 0.0), (20.0, 0.0), Ink::Hidden),
        seg((20.0 + 1e-9, -1e-9), (0.0, 1e-9), Ink::Outline),
        seg((0.0, 0.0), (20.0, 0.0), Ink::Thin),
        seg((0.0, 10.0), (20.0, 10.0), Ink::Center),
        seg((20.0, 10.0), (0.0, 10.0), Ink::Hidden),
    ];
    let rendered = svg(&sheet);
    let paths: Vec<&str> = rendered
        .lines()
        .filter(|line| line.starts_with("<path "))
        .collect();
    assert_eq!(paths.len(), 2, "{rendered}");
    assert!(paths[0].starts_with("<path class=\"o\" "), "{rendered}");
    assert!(paths[1].starts_with("<path class=\"h\" "), "{rendered}");
}

#[test]
fn dedup_respects_rank_order_and_shade_boundaries() {
    let frame_over_outline = [
        seg((0.0, 0.0), (10.0, 0.0), Ink::Outline),
        seg((10.0, 0.0), (0.0, 0.0), Ink::Frame),
    ];
    let refs: Vec<&Item> = frame_over_outline.iter().collect();
    assert_eq!(skipped(&refs), vec![true, false]);

    let shade = Item::Shade {
        points: vec![P2::new(0.0, 0.0), P2::new(10.0, 0.0), P2::new(10.0, 10.0)],
        gray: 0.8,
    };
    let across_shade = [
        seg((0.0, 5.0), (10.0, 5.0), Ink::Outline),
        shade,
        seg((0.0, 5.0), (10.0, 5.0), Ink::Thin),
    ];
    let refs: Vec<&Item> = across_shade.iter().collect();
    assert_eq!(skipped(&refs), vec![false, false, false]);
}

#[test]
fn dedup_leaves_non_line_degenerate_and_dim_items_untouched() {
    let items = [
        Item::Stroke(Stroke {
            path: Path2::Arc {
                center: P2::new(0.0, 0.0),
                radius: 5.0,
                from: 0.0,
                sweep: 1.0,
            },
            ink: Ink::Outline,
        }),
        Item::Stroke(Stroke {
            path: Path2::Arc {
                center: P2::new(0.0, 0.0),
                radius: 5.0,
                from: 0.0,
                sweep: 1.0,
            },
            ink: Ink::Outline,
        }),
        seg((3.0, 3.0), (3.0, 3.0), Ink::Outline),
        seg((3.0, 3.0), (3.0, 3.0), Ink::Outline),
        seg((f64::NAN, 0.0), (1.0, 0.0), Ink::Outline),
        seg((f64::INFINITY, 0.0), (1.0, 0.0), Ink::Outline),
        Item::Dim(Dim {
            a: P2::new(0.0, 0.0),
            b: P2::new(20.0, 0.0),
            line: P2::new(0.0, -5.0),
            turn: 0.0,
            label: "20".to_owned(),
            value: 20.0,
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        }),
    ];
    let refs: Vec<&Item> = items.iter().collect();
    assert_eq!(skipped(&refs), vec![false; items.len()]);
}

#[test]
fn svg_emits_accessibility_layers_round_join_and_hoisted_defs() {
    use crate::paper::Hatch;
    let mut sheet = Sheet::blank(1.0);
    sheet.source = Some("flange & cover".to_owned());
    sheet.frame = vec![seg((0.0, 0.0), (100.0, 0.0), Ink::Frame)];
    let sq = |x: f64| {
        vec![
            (P2::new(x, 10.0), 0.0),
            (P2::new(x + 10.0, 10.0), 0.0),
            (P2::new(x + 10.0, 20.0), 0.0),
            (P2::new(x, 20.0), 0.0),
        ]
    };
    sheet.items = vec![
        Item::Hatch(Hatch {
            loops: vec![sq(10.0)],
            turn: 0.785,
            gap: 2.0,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        }),
        Item::Hatch(Hatch {
            loops: vec![sq(30.0)],
            turn: -0.785,
            gap: 2.0,
            cross: true,
            phase: 0.0,
            origin: P2::default(),
        }),
    ];
    let rendered = svg(&sheet);
    assert!(rendered.contains("role=\"img\""), "{rendered}");
    assert!(
        rendered.contains("<title>flange &amp; cover</title>"),
        "{rendered}"
    );
    assert!(rendered.contains("<desc>"), "{rendered}");
    assert!(rendered.contains("stroke-linejoin:round"), "{rendered}");
    assert_eq!(rendered.matches("<defs>").count(), 1, "{rendered}");
    assert!(rendered.contains("id=\"p1\""), "{rendered}");
    assert!(rendered.contains("id=\"p2\""), "{rendered}");
    assert!(
        rendered.contains("<g id=\"layer-frame\" data-layer=\"frame\">"),
        "{rendered}"
    );
    assert!(
        rendered.contains("<g id=\"layer-drawing\" data-layer=\"drawing\">"),
        "{rendered}"
    );
}

#[test]
fn nan_hatch_gap_and_shade_gray_do_not_emit_nan_svg() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Hatch(crate::paper::Hatch {
        loops: vec![vec![
            (P2::new(0.0, 0.0), 0.0),
            (P2::new(10.0, 0.0), 0.0),
            (P2::new(10.0, 10.0), 0.0),
        ]],
        turn: 0.785,
        gap: f64::NAN,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    }));
    sheet.items.push(Item::Shade {
        points: vec![P2::new(0.0, 0.0), P2::new(10.0, 0.0), P2::new(10.0, 10.0)],
        gray: f64::NAN,
    });
    let rendered = svg(&sheet);
    assert!(!rendered.contains("NaN"), "{rendered}");
}
