use super::PART;
use crate::check::faults;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Item, Lead, Sheet, Sign, Tag, Words};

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

fn circle_balloon(x: f64, y: f64, label: &str) -> Item {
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

fn assert_fault(sheet: &Sheet, pat: &str) {
    let found = faults(sheet);
    let ok = found
        .iter()
        .any(|t| t.say().is_some_and(|s| s.contains(pat)));
    assert!(ok, "{found:?}");
}

#[test]
fn clean_sheet_passes_all_layout_checks() {
    let mut sheet = framed_sheet();
    sheet.items.extend([
        text(60.0, 120.0, "100"),
        text(120.0, 120.0, "80"),
        circle_balloon(60.0, 150.0, "1"),
        circle_balloon(80.0, 150.0, "2"),
    ]);
    assert!(faults(&sheet).is_empty(), "{:?}", faults(&sheet));
}

#[test]
fn catches_text_overlap_and_skips_same_anchor() {
    let mut bad = framed_sheet();
    bad.items
        .extend([text(80.0, 100.0, "100"), text(82.0, 100.5, "200")]);
    assert_fault(&bad, "overlaps");

    let mut stacked = framed_sheet();
    stacked
        .items
        .extend([text(80.0, 100.0, "100"), text(80.0, 100.0, "100")]);
    assert!(faults(&stacked).is_empty(), "{:?}", faults(&stacked));

    let mut distinct = framed_sheet();
    distinct
        .items
        .extend([text(80.0, 100.0, "100"), text(80.0, 100.0, "200")]);
    assert_fault(&distinct, "overlaps");
}

#[test]
fn catches_balloon_frame_overflow_and_rotated_tag_bounds() {
    let mut outside = framed_sheet();
    outside.items.push(circle_balloon(288.0, 120.0, "9"));
    assert_fault(&outside, "balloon \"9\" overflows");

    let mut rotated = framed_sheet();
    if let Item::Sign(mut sign) = circle_balloon(120.0, 120.0, "7") {
        sign.turn = std::f64::consts::FRAC_PI_2;
        if let Some(tag) = sign.tags.first_mut() {
            tag.words.at = P2::new(10.0, 0.0);
        }
        rotated.items.push(Item::Sign(sign));
    }
    rotated.items.push(text(120.0, 130.0, "X"));
    let area = super::balloons_of(&rotated)[0].area.unwrap();
    assert!(area.high.y >= 129.0, "{area:?}");
}

#[test]
fn catches_frame_and_title_block_overflow() {
    let mut s = framed_sheet();
    s.items.push(text(295.0, 120.0, "120"));
    assert_fault(&s, "overflows the printable frame");

    let mut s = framed_sheet();
    s.items.push(text(220.0, 25.0, "45"));
    assert_fault(&s, "title block");
}

#[test]
fn catches_balloon_overlap_and_balloon_on_text() {
    let mut hit = framed_sheet();
    hit.items.extend([
        circle_balloon(60.0, 120.0, "1"),
        circle_balloon(66.0, 120.0, "2"),
    ]);
    assert_fault(&hit, "overlaps balloon");

    let mut on_text = framed_sheet();
    on_text
        .items
        .extend([circle_balloon(60.0, 120.0, "3"), text(62.0, 120.0, "50")]);
    assert_fault(&on_text, "overlaps text");
}

#[test]
fn sweep_matches_brute_force_on_hundred_items() {
    let mut sheet = framed_sheet();
    for k in 0_u32..70 {
        let x = 25.0 + f64::from(k % 10) * 24.0 + if k % 7 == 0 { 2.0 } else { 0.0 };
        let y = 55.0 + f64::from(k / 10) * 18.0 + if k % 5 == 0 { 1.0 } else { 0.0 };
        let s = match k {
            14 => "LONG_SPANNING_NOTE_TEXT".to_owned(),
            21 => "L20".to_owned(),
            _ => format!("L{k}"),
        };
        let (x, y) = if k == 21 { (49.0, 91.0) } else { (x, y) };
        sheet.items.push(text(x, y, &s));
    }
    for k in 0_u32..30 {
        let x = 28.0 + f64::from(k % 10) * 24.0 + if k % 4 == 0 { 17.0 } else { 0.0 };
        sheet.items.push(circle_balloon(
            x,
            58.0 + f64::from(k / 10) * 22.0,
            &format!("B{k}"),
        ));
    }
    assert_eq!(sheet.items.len(), 100);
    let items = super::item_plates(&sheet.items);
    let frames = super::item_plates(&[text(25.0, 55.0, "F0"), text(200.0, 180.0, "HDR")])
        .into_iter()
        .map(|(_, p)| p)
        .collect::<Vec<_>>();
    let (mut st, mut bt, mut sb, mut bb) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    super::text_overlaps(&items, &frames, &mut st);
    super::balloon_overlaps(&sheet, &items, &mut sb);
    for (i, (oi, a)) in items.iter().enumerate() {
        for (oj, b) in items.iter().skip(i + 1) {
            if oi != oj && !super::same_label(a, b) && a.meets_with(b, super::OVERLAP_INSET) {
                bt.push(super::text_fault(a, b, ""));
            }
        }
        for b in &frames {
            if !super::same_label(a, b) && a.meets_with(b, super::OVERLAP_INSET) {
                bt.push(super::text_fault(a, b, "frame text "));
            }
        }
    }
    let bal = super::balloons_of(&sheet);
    for (i, a) in bal.iter().enumerate() {
        for b in bal.iter().skip(i + 1) {
            if super::balloons_hit(a, b) {
                let s = format!("balloon \"{}\" overlaps balloon \"{}\"", a.label, b.label);
                bb.push(super::Told::fault(&a.label, s));
            }
        }
        for (oi, pl) in &items {
            if *oi != a.item_idx && super::balloon_hits_plate(a, pl) {
                let s = format!("balloon \"{}\" overlaps text \"{}\"", a.label, pl.label());
                bb.push(super::Told::fault(&a.label, s));
            }
        }
    }
    assert!(!st.is_empty() && !sb.is_empty());
    assert_eq!((st, sb), (bt, bb));
}

fn turned_text(x: f64, y: f64, turn: f64, value: &str) -> Item {
    Item::Words(Words {
        at: P2::new(x, y),
        text: value.to_owned(),
        height: 3.5,
        turn,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    })
}

#[test]
fn rotated_parallel_text_obbs_avoid_aabb_false_positives() {
    let angle = std::f64::consts::FRAC_PI_4;
    let mut separated = framed_sheet();
    let one = turned_text(100.0, 100.0, angle, "LONG_DIM_LABEL");
    let two = turned_text(95.0, 105.0, angle, "LONG_DIM_LABEL");
    separated.items.extend([one, two]);
    let plates = super::item_plates(&separated.items);
    assert!(super::boxes_overlap(
        plates[0].1.bounds(),
        plates[1].1.bounds(),
        super::OVERLAP_INSET
    ));
    assert!(
        !super::Obb2::from_plate(&plates[0].1)
            .overlaps(super::Obb2::from_plate(&plates[1].1), super::OVERLAP_INSET)
    );
    assert!(faults(&separated).is_empty(), "{:?}", faults(&separated));

    let mut overlapping = framed_sheet();
    overlapping.items.extend([
        turned_text(100.0, 100.0, angle, "LONG_DIM_LABEL"),
        turned_text(99.0, 101.0, angle, "LONG_DIM_LABEL"),
    ]);
    assert_fault(&overlapping, "overlaps");
}

#[test]
fn rotated_text_uses_obb_against_title_block_and_balloon() {
    let angle = std::f64::consts::FRAC_PI_4;
    let mut near_block = framed_sheet();
    near_block
        .items
        .push(turned_text(177.0, 48.0, angle, "DIAGONAL_CALLOUT"));
    let plate = super::item_plates(&near_block.items);
    let (_, reserved) = super::frame_boxes(&near_block);
    assert!(super::boxes_overlap(
        plate[0].1.bounds(),
        reserved[0],
        super::FRAME_TOL
    ));
    assert!(
        !super::Obb2::from_plate(&plate[0].1)
            .overlaps(super::Obb2::from_box(reserved[0]), super::FRAME_TOL)
    );
    assert!(faults(&near_block).is_empty(), "{:?}", faults(&near_block));

    let mut in_block = framed_sheet();
    in_block
        .items
        .push(turned_text(185.0, 35.0, angle, "DIAGONAL_CALLOUT"));
    assert_fault(&in_block, "title block");

    let mut near_balloon = framed_sheet();
    near_balloon.items.extend([
        turned_text(100.0, 100.0, angle, "DIAGONAL_CALLOUT"),
        circle_balloon(90.0, 112.0, "1"),
    ]);
    let b_plate = super::item_plates(&near_balloon.items);
    let balloon_area = super::balloons_of(&near_balloon)[0].area.unwrap();
    assert!(super::boxes_overlap(
        b_plate[0].1.bounds(),
        balloon_area,
        super::OVERLAP_INSET
    ));
    assert!(
        faults(&near_balloon).is_empty(),
        "{:?}",
        faults(&near_balloon)
    );

    let mut hit_balloon = framed_sheet();
    hit_balloon.items.extend([
        turned_text(100.0, 100.0, angle, "DIAGONAL_CALLOUT"),
        circle_balloon(100.0, 101.0, "2"),
    ]);
    assert_fault(&hit_balloon, "overlaps text");
}

#[test]
fn precomputed_obb_matches_four_axis_sat_across_rotated_pairs() {
    let reference = |a: super::Obb2, b: super::Obb2, tol: f64| {
        let dx = b.center.x - a.center.x;
        let dy = b.center.y - a.center.y;
        [a.axes[0], a.axes[1], b.axes[0], b.axes[1]]
            .into_iter()
            .all(|axis| {
                let reach = |obb: super::Obb2| {
                    obb.half[0].mul_add(
                        obb.axes[0].x.mul_add(axis.x, obb.axes[0].y * axis.y).abs(),
                        obb.half[1] * obb.axes[1].x.mul_add(axis.x, obb.axes[1].y * axis.y).abs(),
                    )
                };
                dx.mul_add(axis.x, dy * axis.y).abs() < reach(a) + reach(b) - tol
            })
    };
    let mut sheet = framed_sheet();
    for k in 0_u32..40 {
        let angle = f64::from(k) * 0.23;
        let x = 40.0 + f64::from(k % 8) * 14.0;
        let y = 50.0 + f64::from(k / 8) * 12.0;
        sheet.items.push(turned_text(x, y, angle, "OBB_TEST"));
    }
    let plates = super::item_plates(&sheet.items);
    let obbs: Vec<_> = plates
        .iter()
        .map(|(_, p)| super::Obb2::from_plate(p))
        .collect();
    for i in 0..obbs.len() {
        for j in (i + 1)..obbs.len() {
            assert_eq!(
                obbs[i].overlaps(obbs[j], super::OVERLAP_INSET),
                reference(obbs[i], obbs[j], super::OVERLAP_INSET),
                "pair ({i}, {j})"
            );
        }
    }
}
