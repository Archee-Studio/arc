use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

use super::*;
use crate::paper::Hatch;

fn fit_dim(x: f64, line_x: f64, label: &str) -> Dim {
    Dim {
        a: P2::new(x, -17.5),
        b: P2::new(x, 17.5),
        line: P2::new(line_x, -17.5),
        turn: FRAC_PI_2,
        label: label.to_owned(),
        value: 35.0,
        bare: true,
        slide: 0.0,
        spot: None,
        layer: None,
    }
}

#[test]
fn interior_fit_is_never_evicted_to_far_edge() {
    let area = Box2 {
        low: P2::new(0.0, -80.0),
        high: P2::new(500.0, 80.0),
    };
    let dim = fit_dim(80.0, 80.0, "\u{2300}35 k6");
    let offered = rows(&dim, (area, 10.0), Escape::SameSide);
    assert!(
        offered.iter().all(|(_, cand)| cand.line.x < area.high.x),
        "rows offered far opposite edge for interior fit"
    );
    let mut items = vec![Item::Dim(dim)];
    for lane in 1..=12 {
        items.push(Item::Dim(fit_dim(80.0, -f64::from(lane) * 10.0, "blocker")));
    }
    let hatch = Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(60.0, -30.0), 0.0),
            (P2::new(100.0, -30.0), 0.0),
            (P2::new(100.0, 30.0), 0.0),
            (P2::new(60.0, 30.0), 0.0),
        ]],
        turn: FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    avoid(&mut items, &[], &[hatch], (area, 10.0));
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        placed.line.x < area.high.x,
        "interior fit evicted to far right edge: {:?}",
        placed.line
    );
    assert!(
        (placed.line.x - 80.0).abs() <= 70.0,
        "interior fit moved too far from feature: {:?}",
        placed.line
    );
}

#[test]
fn centered_interior_fit_prefers_local_row_over_distant_boundary() {
    let area = Box2 {
        low: P2::new(0.0, -100.0),
        high: P2::new(960.0, 100.0),
    };
    let dim = fit_dim(514.0, 514.0, "\u{2300}35 k6");
    let hatch = Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(400.0, -80.0), 0.0),
            (P2::new(600.0, -80.0), 0.0),
            (P2::new(600.0, 80.0), 0.0),
            (P2::new(400.0, 80.0), 0.0),
        ]],
        turn: FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    let mut items = vec![Item::Dim(dim)];
    avoid(&mut items, &[], &[hatch], (area, 10.0));
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        placed.line.x > area.low.x && placed.line.x < area.high.x,
        "centered interior fit escaped view: {:?}",
        placed.line
    );
    assert!(
        (placed.line.x - 514.0).abs() <= 70.0,
        "centered interior fit jumped too far: {:?}",
        placed.line
    );
}

#[test]
fn shifts_never_offers_far_opposite_edge_across_wide_view() {
    let area = Box2 {
        low: P2::new(0.0, -180.0),
        high: P2::new(520.0, 180.0),
    };
    let dim = fit_dim(70.0, -10.0, "\u{2300}80 H7/h7");
    let offered = shifts(&dim, (area, 10.0));
    assert!(
        offered.iter().all(|(_, cand)| cand.line.x < area.high.x),
        "shifts offered far opposite edge for left-side fit"
    );
}

#[test]
fn bare_diameter_fit_slides_clear_of_centerline_and_solid_outline() {
    use crate::flat::{Ink, Path2, Stroke};

    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 120.0),
    };
    let dim = Dim {
        a: P2::new(72.5, 60.0),
        b: P2::new(127.5, 60.0),
        line: P2::new(72.5, 60.0),
        turn: 0.0,
        label: "\u{2300}110 k6".to_owned(),
        value: 110.0,
        bare: true,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let center_axis = Item::Stroke(Stroke {
        ink: Ink::Center,
        path: Path2::Line(P2::new(100.0, 10.0), P2::new(100.0, 110.0)),
    });
    let left_wall = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(72.5, 20.0), P2::new(72.5, 100.0)),
    });
    let right_wall = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(127.5, 20.0), P2::new(127.5, 100.0)),
    });
    let mid_blocker = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(112.0, 20.0), P2::new(112.0, 100.0)),
    });
    let mut items = vec![Item::Dim(dim)];
    avoid(
        &mut items,
        &[],
        &[center_axis, left_wall, right_wall, mid_blocker],
        (area, 10.0),
    );
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    let plate = Plate::new(&placed.words());
    let hits = |x: f64| {
        let rule = crate::clash::Rule {
            a: P2::new(x, 10.0),
            b: P2::new(x, 110.0),
            ink: Ink::Outline,
        };
        plate.span(&rule, -0.3).is_some()
    };
    assert!(!hits(72.5) && !hits(127.5) && !hits(112.0), "{placed:?}");
    assert!(
        !hits(100.0),
        "text still crossed shaft centerline: {placed:?}"
    );
}

#[test]
fn vertical_dim_avoids_section_cut_letter_plate_with_halo() {
    use crate::flat::Ink;
    use crate::paper::{Anchor, Words};

    let area = Box2 {
        low: P2::new(400.0, 180.0),
        high: P2::new(590.0, 320.0),
    };
    let section_a = Item::Words(Words {
        at: P2::new(602.3, 241.0),
        text: "A".to_owned(),
        height: 5.0,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Text,
    });
    let dim = Dim {
        a: P2::new(590.0, 185.0),
        b: P2::new(590.0, 315.0),
        line: P2::new(602.3, 243.9),
        turn: FRAC_PI_2,
        label: "302,25".to_owned(),
        value: 302.25,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let mut items = vec![Item::Dim(dim)];
    avoid(
        &mut items,
        &[],
        std::slice::from_ref(&section_a),
        (area, 10.0),
    );
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    let Item::Words(words_a) = &section_a else {
        panic!("expected words");
    };
    let guard = Plate::section_guard(words_a, 1.0);
    let dim_plate = Plate::new(&placed.words());
    assert!(
        !dim_plate.meets_with(&guard, 0.0),
        "dim text still touches section label A: {placed:?}"
    );
}

#[test]
fn bare_diameter_clears_parallel_shoulder_edge() {
    use crate::flat::{Ink, Path2, Stroke};
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 120.0),
    };
    let dim = Dim {
        a: P2::new(50.45, 42.5),
        b: P2::new(50.45, 77.5),
        line: P2::new(50.45, 42.5),
        turn: FRAC_PI_2,
        label: "\u{2300}35 k6".to_owned(),
        value: 35.0,
        bare: true,
        slide: 32.0,
        spot: None,
        layer: None,
    };
    let shoulder = Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(50.0, 41.0), P2::new(50.0, 79.0)),
    });
    let mut items = vec![Item::Dim(dim)];
    avoid(
        &mut items,
        &[(0, P2::new(1.0, 0.0), 0.45, 40.0)],
        &[shoulder],
        (area, 10.0),
    );
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        (placed.line.x - 50.0).abs() >= LINE_OUTLINE_GAP,
        "bare dim stayed glued to vertical shoulder: {:?}",
        placed.line
    );
}

#[test]
fn tight_bare_fit_slides_past_adjacent_bevel_and_boss_outline() {
    use crate::flat::{Ink, Path2, Stroke};

    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 120.0),
    };
    let dim = Dim {
        a: P2::new(62.0, 60.0),
        b: P2::new(78.0, 60.0),
        line: P2::new(62.0, 60.0),
        turn: 0.0,
        label: "32 JS9/h9".to_owned(),
        value: 32.0,
        bare: true,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let obstacles = [
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(40.0, 50.0), P2::new(40.0, 100.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(100.0, 50.0), P2::new(100.0, 100.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(115.0, 55.0), P2::new(115.0, 70.0)),
        }),
    ];
    let offered = shifts(&dim, (area, 10.0));
    let mut items = vec![Item::Dim(dim)];
    avoid(&mut items, &[], &obstacles, (area, 10.0));
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        offered.iter().any(|(_, cand)| cand.slide >= 42.0),
        "expected extended far slide candidates"
    );
    let plate = Plate::new(&placed.words());
    for obs in &obstacles {
        let Item::Stroke(stroke) = obs else { continue };
        let Path2::Line(a, b) = stroke.path else {
            continue;
        };
        let rule = crate::clash::Rule {
            a,
            b,
            ink: Ink::Outline,
        };
        assert!(
            plate.span(&rule, -0.3).is_none(),
            "tight bare fit still crossed outline {a:?}->{b:?}: {placed:?}"
        );
    }
}

#[test]
fn dimension_crossing_outline_shifts_outside() {
    use crate::flat::{Ink, Path2, Stroke};

    let area = Box2 {
        low: P2::new(40.0, 20.0),
        high: P2::new(140.0, 80.0),
    };
    let box_edges = [
        (P2::new(40.0, 20.0), P2::new(140.0, 20.0)),
        (P2::new(140.0, 20.0), P2::new(140.0, 80.0)),
        (P2::new(140.0, 80.0), P2::new(40.0, 80.0)),
        (P2::new(40.0, 80.0), P2::new(40.0, 20.0)),
        (P2::new(90.0, 20.0), P2::new(90.0, 80.0)),
    ];
    let others: Vec<Item> = box_edges
        .into_iter()
        .map(|(a, b)| {
            Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Line(a, b),
            })
        })
        .collect();
    let dim = Dim {
        a: P2::new(60.0, 50.0),
        b: P2::new(120.0, 50.0),
        line: P2::new(60.0, 50.0),
        turn: 0.0,
        label: "60".to_owned(),
        value: 60.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let mut items = vec![Item::Dim(dim)];
    avoid(&mut items, &[], &others, (area, 10.0));
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    assert!(
        placed.line.y <= area.low.y || placed.line.y >= area.high.y,
        "dim stayed inside part outline: {:?}",
        placed.line
    );
}

#[test]
fn extension_attachment_at_anchor_has_zero_false_penalty() {
    let rules = vec![
        Rule {
            a: P2::new(40.0, 0.0),
            b: P2::new(40.0, 20.0),
            ink: Ink::Outline,
        },
        Rule {
            a: P2::new(100.0, 0.0),
            b: P2::new(100.0, 20.0),
            ink: Ink::Outline,
        },
        Rule {
            a: P2::new(40.0, 20.0),
            b: P2::new(100.0, 20.0),
            ink: Ink::Outline,
        },
    ];
    let index = OutlineIndex::build(&rules);
    let mut scratch = Scratch::new();
    let dim = Dim {
        a: P2::new(40.0, 20.0),
        b: P2::new(100.0, 20.0),
        line: P2::new(40.0, 40.0),
        turn: 0.0,
        label: "60".to_owned(),
        value: 60.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let penalty = crossing_cost(&dim, &index, &mut scratch, 0.0, f64::INFINITY);
    assert!(
        penalty.abs() < 1e-9,
        "legitimate anchor attachment got false crossing penalty: {penalty}"
    );
}

#[test]
fn dda_crossing_index_handles_2000_segments_under_5ms() {
    use std::time::Instant;

    let mut rules = Vec::with_capacity(2000);
    for i in 0..1000_u32 {
        let x = f64::from(i) * 2.0;
        rules.push(Rule {
            a: P2::new(x, 0.0),
            b: P2::new(x, 200.0),
            ink: Ink::Outline,
        });
    }
    for i in 0..1000_u32 {
        let y = f64::from(i) * 0.2;
        rules.push(Rule {
            a: P2::new(0.0, y),
            b: P2::new(2000.0, y),
            ink: Ink::Outline,
        });
    }
    let start = Instant::now();
    let index = OutlineIndex::build(&rules);
    let mut scratch = Scratch::new();
    let mut hits = 0_u32;
    for i in 0..200_u32 {
        let y = f64::from(i) + 0.1;
        let x0 = f64::from(i) * 5.0;
        index.crossings_dda(
            P2::new(x0, y),
            P2::new(x0 + 40.0, y + 3.0),
            0.01,
            0.01,
            &mut scratch,
            |_| {
                hits += 1;
                hits >= 500
            },
        );
    }
    let elapsed = start.elapsed();
    assert!(hits > 0);
    assert!(
        elapsed.as_secs_f64() < 0.005,
        "2000-segment DDA build+query took {:.3} ms",
        elapsed.as_secs_f64() * 1000.0
    );
}

#[test]
fn fit_label_escapes_hatched_interior_and_hatch_strokes() {
    use crate::flat::{Ink, Path2, Stroke};

    let area = Box2 {
        low: P2::new(0.0, -50.0),
        high: P2::new(120.0, 50.0),
    };
    let dim = fit_dim(45.0, 45.0, "\u{2300}80 H7/k6");
    let hatch_loop = Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(0.0, -45.0), 0.0),
            (P2::new(120.0, -45.0), 0.0),
            (P2::new(120.0, 45.0), 0.0),
            (P2::new(0.0, 45.0), 0.0),
        ]],
        turn: FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    let mut items = vec![Item::Dim(dim.clone())];
    avoid(
        &mut items,
        &[],
        std::slice::from_ref(&hatch_loop),
        (area, 10.0),
    );
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    let mut page = Page::default();
    page.add(&hatch_loop);
    assert!(
        !page.plate_hatched(&Plate::new(&placed.words())),
        "fit label stayed inside hatched region: {placed:?}"
    );

    let hatch_lines: Vec<Item> = (0..10)
        .map(|step| {
            let x = 25.0 + f64::from(step) * 4.0;
            Item::Stroke(Stroke {
                ink: Ink::Hatch,
                path: Path2::Line(P2::new(x, -40.0), P2::new(x, 40.0)),
            })
        })
        .collect();
    let mut stroke_items = vec![Item::Dim(dim)];
    avoid(&mut stroke_items, &[], &hatch_lines, (area, 10.0));
    let Item::Dim(placed_stroke) = &stroke_items[0] else {
        panic!("expected dim");
    };
    let plate = Plate::new(&placed_stroke.words());
    let bounds = plate.bounds();
    assert!(
        bounds.high.x < 25.0 || bounds.low.x > 61.0,
        "fit label plate stayed inside hatch band: {bounds:?} ({placed_stroke:?})"
    );
    assert!(
        !hatch_lines.iter().any(|item| {
            let Item::Stroke(stroke) = item else {
                return false;
            };
            let Path2::Line(a, b) = stroke.path else {
                return false;
            };
            plate
                .span(
                    &Rule {
                        a,
                        b,
                        ink: Ink::Hatch,
                    },
                    -AROUND,
                )
                .is_some()
        }),
        "fit label plate still crosses hatch line: {placed_stroke:?}"
    );
}

#[test]
fn fit_label_uses_opposite_side_escape_when_primary_side_hatched() {
    let area = Box2 {
        low: P2::new(0.0, -40.0),
        high: P2::new(140.0, 40.0),
    };
    let dim = fit_dim(95.0, 150.0, "\u{2300}120 H7");
    let right_hatch = Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(135.0, -60.0), 0.0),
            (P2::new(320.0, -60.0), 0.0),
            (P2::new(320.0, 60.0), 0.0),
            (P2::new(135.0, 60.0), 0.0),
        ]],
        turn: FRAC_PI_4,
        gap: 4.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    });
    let mut items = vec![Item::Dim(dim)];
    avoid(
        &mut items,
        &[],
        std::slice::from_ref(&right_hatch),
        (area, 10.0),
    );
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    let mut page = Page::default();
    page.add(&right_hatch);
    assert!(
        !page.plate_hatched(&Plate::new(&placed.words())),
        "fit label remained inside hatch instead of escaping: {placed:?}"
    );
}

#[test]
fn seal_bore_chooses_short_extension_side_over_long_shaft_stub_drop() {
    use crate::flat::{Ink, Path2, Stroke};

    let area = Box2 {
        low: P2::new(0.0, -90.0),
        high: P2::new(160.0, 90.0),
    };
    let dim = Dim {
        a: P2::new(20.0, -75.0),
        b: P2::new(20.0, 75.0),
        line: P2::new(170.0, -75.0),
        turn: FRAC_PI_2,
        label: "\u{2300}150 H8".to_owned(),
        value: 150.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let others = [
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(20.0, -60.0), P2::new(160.0, -60.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(20.0, 60.0), P2::new(160.0, 60.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(90.0, -60.0), P2::new(90.0, 60.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-5.0, -85.0), P2::new(-5.0, 85.0)),
        }),
    ];
    let mut items = vec![Item::Dim(dim)];
    avoid(&mut items, &[], &others, (area, 10.0));
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    let ext_len = max_ext(placed);
    assert!(
        ext_len < 45.0,
        "seal bore kept long extension line {ext_len:.1} mm past shaft stub: {placed:?}"
    );
    assert!(
        placed.line.x < area.low.x,
        "seal bore did not snap to short left side: {placed:?}"
    );
}

#[test]
fn horizontal_seal_bore_escapes_long_protruding_shaft_drop() {
    use crate::flat::{Ink, Path2, Stroke};

    let area = Box2 {
        low: P2::new(-90.0, 0.0),
        high: P2::new(90.0, 160.0),
    };
    let dim = Dim {
        a: P2::new(-75.0, 140.0),
        b: P2::new(75.0, 140.0),
        line: P2::new(-75.0, -10.0),
        turn: 0.0,
        label: "\u{2300}150 H8".to_owned(),
        value: 150.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    };
    let shaft = [
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-60.0, 0.0), P2::new(-60.0, 140.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(60.0, 0.0), P2::new(60.0, 140.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-60.0, 70.0), P2::new(60.0, 70.0)),
        }),
    ];
    let mut items = vec![Item::Dim(dim)];
    avoid(&mut items, &[], &shaft, (area, 10.0));
    let Item::Dim(placed) = &items[0] else {
        panic!("expected dim");
    };
    let ext_len = max_ext(placed);
    assert!(
        ext_len < 45.0,
        "horizontal seal bore dropped {ext_len:.1} mm across shaft stub: {placed:?}"
    );
    assert!(
        placed.line.y > area.high.y,
        "horizontal seal bore did not choose short side above cover: {placed:?}"
    );
}
