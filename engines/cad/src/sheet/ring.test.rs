use super::{Field, Form, Spot, Stand, Tip, Wish, crossed, gap, ring};
use crate::flat::{Box2, P2};
use crate::norm::Number;

#[test]
fn leader_leaves_the_rail_for_a_free_box_when_every_rail_crosses_text() {
    use crate::clash::{Plate, Rule};
    use crate::flat::Ink;
    use crate::paper::{Anchor, Words};

    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 100.0),
    };
    let wall = |at: P2, turn: f64| {
        Plate::new(&Words {
            at,
            text: "XXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXX".to_owned(),
            height: 8.0,
            turn,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        })
    };
    let texts = [
        wall(P2::new(60.0, 35.0), 0.0),
        wall(P2::new(60.0, 65.0), 0.0),
        wall(P2::new(5.0, 50.0), std::f64::consts::FRAC_PI_2),
        wall(P2::new(115.0, 50.0), std::f64::consts::FRAC_PI_2),
    ];
    let wishes = [Wish {
        numbers: vec![1],
        tips: vec![Tip {
            at: P2::new(60.0, 50.0),
            beside: Vec::new(),
        }],
    }];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &texts,
        hatched: false,
        form,
        shut: [false; 4],
    };
    let spots = ring(&wishes, &field);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    let leader = (spot.tip, form.end(spot.center, spot.tip));
    for text in &texts {
        let rule = Rule {
            a: leader.0,
            b: leader.1,
            ink: Ink::Dim,
        };
        assert!(
            text.span(&rule, 0.25).is_none(),
            "leader {leader:?} crosses text at {:?} -> {spot:?}",
            text.center()
        );
    }
}

#[test]
fn leaders_never_cross_and_balloons_keep_their_pitch() {
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(360.0, 270.0),
    };
    let wishes: Vec<Wish> = (0..36_u32)
        .map(|index| {
            let spin = f64::from(index) * 2.399_963;
            let r = 19.5 * f64::from(index).sqrt();
            Wish {
                numbers: vec![usize::try_from(index).unwrap() + 1],
                tips: vec![Tip {
                    at: P2::new(r.mul_add(spin.cos(), 180.0), r.mul_add(spin.sin(), 135.0)),
                    beside: Vec::new(),
                }],
            }
        })
        .collect();
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [false; 4],
    };
    let spots = ring(&wishes, &field);
    assert_eq!(spots.len(), 36);
    for (index, a) in spots.iter().enumerate() {
        for b in spots.iter().skip(index + 1) {
            let leader = |spot: &Spot| (spot.tip, form.end(spot.center, spot.tip));
            assert!(!crossed(leader(a), leader(b)));
            assert!(a.center.to(b.center) > 13.999);
        }
    }
}

fn lone(at: &[(f64, f64)]) -> Vec<Wish> {
    let wish = |(index, (x, y)): (usize, &(f64, f64))| Wish {
        numbers: vec![index + 1],
        tips: vec![Tip {
            at: P2::new(*x, *y),
            beside: Vec::new(),
        }],
    };
    at.iter().enumerate().map(wish).collect()
}

fn open(area: Box2) -> Field<'static> {
    Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form: Form::new(Stand::Shelf, Number::USUAL),
        shut: [false; 4],
    }
}

#[test]
fn a_balloon_takes_the_near_side_of_its_part() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(240.0, 120.0),
    };
    let wishes = lone(&[(232.0, 20.0), (230.0, 60.0), (234.0, 100.0), (8.0, 60.0)]);
    let field = open(area);
    let spots = ring(&wishes, &field);
    for spot in &spots {
        let tip = spot.tip;
        let near = [
            tip.x - area.low.x,
            area.high.x - tip.x,
            tip.y - area.low.y,
            area.high.y - tip.y,
        ]
        .into_iter()
        .fold(f64::INFINITY, f64::min);
        let leader = tip.to(field.form.end(spot.center, tip));
        assert!(leader < near + 60.0, "{spot:?} {spots:?}");
    }
}

#[test]
fn a_tip_keeps_off_the_next_leader_where_the_part_has_room() {
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(120.0, 80.0),
    };
    let wish = |number: usize, spots: &[(f64, f64)]| Wish {
        numbers: vec![number],
        tips: spots
            .iter()
            .map(|spot| Tip {
                at: P2::new(spot.0, spot.1),
                beside: Vec::new(),
            })
            .collect(),
    };
    let wishes = [
        wish(1, &[(50.0, 60.0), (44.0, 60.0)]),
        wish(2, &[(50.5, 56.0), (58.0, 56.0)]),
    ];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [false; 4],
    };
    let spots = ring(&wishes, &field);
    let leader = |spot: &Spot| (spot.tip, form.end(spot.center, spot.tip));
    let [one, two] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    assert!(gap(leader(one), two.tip) >= 3.0, "{spots:?}");
    assert!(gap(leader(two), one.tip) >= 3.0, "{spots:?}");
}

#[test]
fn bottom_half_feature_avoids_spearing_across_upper_body_to_top() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 320.0),
    };
    let rules = [
        (P2::new(0.0, 140.0), P2::new(200.0, 140.0)),
        (P2::new(0.0, 190.0), P2::new(200.0, 190.0)),
        (P2::new(0.0, 240.0), P2::new(200.0, 240.0)),
        (P2::new(0.0, 290.0), P2::new(200.0, 290.0)),
    ];
    let wishes = [Wish {
        numbers: vec![1],
        tips: vec![Tip {
            at: P2::new(100.0, 110.0),
            beside: Vec::new(),
        }],
    }];
    let field = Field {
        area,
        rules: &rules,
        outlines: &[],
        texts: &[],
        hatched: false,
        form: Form::new(Stand::Shelf, Number::USUAL),
        shut: [false; 4],
    };
    let spots = ring(&wishes, &field);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    assert!(!spot.up, "bottom-half part speared to Top rail: {spot:?}");
    let end = field.form.end(spot.center, spot.tip);
    assert!(
        spot.tip.to(end) < 160.0,
        "leader too long across view: {} in {spot:?}",
        spot.tip.to(end)
    );
}

#[test]
fn oblique_leader_preferred_over_vertical_axis_parallel() {
    use super::weigh::axis_penalty;

    let vertical = P2::new(0.0, 1.0);
    let horizontal = P2::new(1.0, 0.0);
    let steep_3deg = P2::new(3.0_f64.to_radians().sin(), 3.0_f64.to_radians().cos());
    let oblique_20deg = P2::new(20.0_f64.to_radians().sin(), 20.0_f64.to_radians().cos());
    assert!(axis_penalty(vertical) > axis_penalty(steep_3deg));
    assert!(axis_penalty(horizontal) > axis_penalty(steep_3deg));
    assert!(axis_penalty(steep_3deg) > axis_penalty(oblique_20deg));
    assert!((axis_penalty(oblique_20deg)).abs() < 1e-9);
}

#[test]
fn bottom_shelf_balloon_never_pierces_own_label() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 120.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let wishes: Vec<Wish> = [40.0, 70.0, 100.0, 130.0, 160.0]
        .into_iter()
        .enumerate()
        .map(|(i, x)| Wish {
            numbers: vec![i + 1],
            tips: vec![Tip {
                at: P2::new(x, 20.0),
                beside: Vec::new(),
            }],
        })
        .collect();
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [true, true, true, false],
    };
    let spots = ring(&wishes, &field);
    for spot in &spots {
        let lead = (spot.tip, form.end(spot.center, spot.tip));
        assert!(
            !form.own(lead, spot.center, super::Side::Bottom),
            "leader pierced own shelf label: {spot:?}"
        );
    }
}

#[test]
fn leader_cost_prefers_outer_edge_spot_over_deep_interior_spot() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(300.0, 200.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let wishes = [Wish {
        numbers: vec![1],
        tips: vec![
            Tip {
                at: P2::new(150.0, 100.0),
                beside: Vec::new(),
            },
            Tip {
                at: P2::new(150.0, 188.0),
                beside: Vec::new(),
            },
        ],
    }];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [false, true, true, true],
    };
    let spots = ring(&wishes, &field);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    assert!(
        spot.tip.y > 180.0,
        "picked deep interior spot instead of outer edge: {spot:?}"
    );
}

#[test]
fn balloon_router_rejects_outline_coincident_leader_when_clear_route_exists() {
    use super::weigh::coincident_outline;

    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(100.0, 100.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let wall = (P2::new(50.0, 0.0), P2::new(50.0, 100.0));
    let wishes = [Wish {
        numbers: vec![58],
        tips: vec![
            Tip {
                at: P2::new(50.2, 70.0),
                beside: Vec::new(),
            },
            Tip {
                at: P2::new(82.0, 70.0),
                beside: Vec::new(),
            },
        ],
    }];
    let field = Field {
        area,
        rules: &[],
        outlines: &[wall],
        texts: &[],
        hatched: false,
        form,
        shut: [false, true, true, true],
    };
    let spots = ring(&wishes, &field);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    let lead = (spot.tip, form.end(spot.center, spot.tip));
    assert!(
        !coincident_outline(lead, wall),
        "leader rode coincident with solid outline: {lead:?} vs {wall:?}"
    );
}

#[test]
fn short_outline_segments_are_filtered_without_changing_routing() {
    use super::weigh::COINCIDENT_OVERLAP;

    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(200.0, 140.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let long_wall = (P2::new(60.0, 0.0), P2::new(60.0, 140.0));
    let mut mixed_outlines = vec![long_wall];
    for i in 0..10_000_u32 {
        let x = f64::from(i % 100) * 1.9 + 1.0;
        let y = f64::from(i / 100) * 1.3 + 1.0;
        mixed_outlines.push((P2::new(x, y), P2::new(x + 1.5, y + 0.5)));
    }
    assert!(mixed_outlines[1].0.to(mixed_outlines[1].1) < COINCIDENT_OVERLAP);
    let wishes: Vec<Wish> = (0..8_u32)
        .map(|i| Wish {
            numbers: vec![usize::try_from(i).unwrap_or(0) + 1],
            tips: (0..12_u32)
                .map(|j| Tip {
                    at: P2::new(20.0 + f64::from(i) * 22.0, 15.0 + f64::from(j) * 9.0),
                    beside: Vec::new(),
                })
                .collect(),
        })
        .collect();
    let long_field = Field {
        area,
        rules: &[long_wall],
        outlines: &[long_wall],
        texts: &[],
        hatched: false,
        form,
        shut: [false; 4],
    };
    let mixed_field = Field {
        outlines: &mixed_outlines,
        ..long_field
    };
    let start = std::time::Instant::now();
    let got_mixed = ring(&wishes, &mixed_field);
    let elapsed = start.elapsed();
    let got_long = ring(&wishes, &long_field);
    assert_eq!(got_mixed, got_long);
    assert!(
        elapsed.as_secs() < 5,
        "ring routing with short outlines took {elapsed:?}"
    );
}

#[test]
fn memo_matches_uncached_seg_penalty() {
    use super::cache::Memo;
    use super::index::Index;
    use super::weigh::seg_penalty;

    let rules = vec![
        (P2::new(0.0, 50.0), P2::new(100.0, 50.0)),
        (P2::new(30.0, 0.0), P2::new(30.0, 100.0)),
    ];
    let outlines = vec![
        (P2::new(50.0, 0.0), P2::new(50.0, 100.0)),
        (P2::new(10.0, 10.0), P2::new(12.0, 10.0)),
    ];
    let index = Index::new(&rules, &outlines, &[]);
    let mut memo = Memo::default();
    for seg in [
        (P2::new(10.0, 20.0), P2::new(80.0, 80.0)),
        (P2::new(50.2, 10.0), P2::new(50.2, 90.0)),
        (P2::new(10.0, 20.0), P2::new(80.0, 80.0)),
    ] {
        assert!((memo.penalty(seg.0, seg.1, &index) - seg_penalty(seg, &index)).abs() < 1e-12);
    }
}

#[test]
fn leader_prefers_crossing_thin_line_over_solid_outline_wall() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(160.0, 100.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let wall = (P2::new(30.0, 25.0), P2::new(70.0, 25.0));
    let thin = (P2::new(90.0, 25.0), P2::new(130.0, 25.0));
    let rules = [wall, thin];
    let outlines = [wall];
    let wishes = [Wish {
        numbers: vec![1],
        tips: vec![
            Tip {
                at: P2::new(50.0, 40.0),
                beside: Vec::new(),
            },
            Tip {
                at: P2::new(110.0, 40.0),
                beside: Vec::new(),
            },
        ],
    }];
    let field = Field {
        area,
        rules: &rules,
        outlines: &outlines,
        texts: &[],
        hatched: false,
        form,
        shut: [true, true, true, false],
    };
    let spots = ring(&wishes, &field);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    assert!(
        !crossed((spot.tip, form.end(spot.center, spot.tip)), wall),
        "leader crossed solid outline wall instead of clear/thin path: {spot:?}"
    );
}

#[test]
fn ring_in_clamps_every_balloon_strictly_inside_inner_border() {
    use super::ring_in;
    use super::row::FRAME_PAD;

    let form = Form::new(Stand::Shelf, Number::USUAL);
    let inner = Box2 {
        low: P2::new(20.0, 10.0),
        high: P2::new(1184.0, 836.0),
    };
    let area = Box2 {
        low: P2::new(28.0, 14.0),
        high: P2::new(1176.0, 832.0),
    };
    let wishes: Vec<Wish> = (0..24_usize)
        .map(|i| {
            let x = 60.0 + f64::from(u32::try_from(i % 12).unwrap_or(0)) * 90.0;
            let y = if i < 12 { 822.0 } else { 22.0 };
            Wish {
                numbers: vec![i + 1],
                tips: vec![Tip {
                    at: P2::new(x, y),
                    beside: Vec::new(),
                }],
            }
        })
        .collect();
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: false,
        form,
        shut: [false; 4],
    };
    let spots = ring_in(&wishes, &field, inner);
    assert_eq!(spots.len(), wishes.len());
    let inset = Box2 {
        low: inner.low.shift(FRAME_PAD, FRAME_PAD),
        high: inner.high.shift(-FRAME_PAD, -FRAME_PAD),
    };
    for spot in &spots {
        let side = if spot.up {
            super::Side::Top
        } else if spot.center.y <= area.low.y + 1e-6 {
            super::Side::Bottom
        } else if spot.center.x <= area.low.x + 1e-6 {
            super::Side::Left
        } else {
            super::Side::Right
        };
        let space = form.many(spot.numbers.len()).space(spot.center, side);
        assert!(
            space.low.x >= inset.low.x - 1e-6
                && space.high.x <= inset.high.x + 1e-6
                && space.low.y >= inset.low.y - 1e-6
                && space.high.y <= inset.high.y + 1e-6,
            "balloon escaped inner border: spot={spot:?} space={space:?} inset={inset:?}"
        );
    }
}

#[test]
fn leader_avoids_neighboring_hatched_solid_when_clean_route_exists() {
    use super::{HatchRegion, ring_hatched};

    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(160.0, 120.0),
    };
    let form = Form::new(Stand::Shelf, Number::USUAL);
    let rect_loop = |x0: f64, y0: f64, x1: f64, y1: f64| {
        vec![
            (P2::new(x0, y0), 0.0),
            (P2::new(x1, y0), 0.0),
            (P2::new(x1, y1), 0.0),
            (P2::new(x0, y1), 0.0),
        ]
    };
    let blocker = HatchRegion::from_loops(&[rect_loop(20.0, 65.0, 140.0, 110.0)]).expect("hatch");
    let wishes = [Wish {
        numbers: vec![1],
        tips: vec![Tip {
            at: P2::new(80.0, 50.0),
            beside: Vec::new(),
        }],
    }];
    let field = Field {
        area,
        rules: &[],
        outlines: &[],
        texts: &[],
        hatched: true,
        form,
        shut: [false, true, true, false],
    };
    let spots = ring_hatched(&wishes, &field, std::slice::from_ref(&blocker), &[], None);
    let [spot] = spots.as_slice() else {
        panic!("{spots:?}");
    };
    let end = form.end(spot.center, spot.tip);
    assert!(
        blocker.crossed_len(spot.tip, end) <= 0.5,
        "leader slashed through neighboring hatched solid: tip={:?} end={:?}",
        spot.tip,
        end
    );
    assert!(
        !spot.up,
        "expected leader to route cleanly downward away from upper hatched solid: {spot:?}"
    );
}

#[test]
fn compose_clamps_congested_assembly_balloons_inside_inner_border() {
    use crate::paper::Item;
    use crate::sheet::compose;

    let mut lines = String::from(
        "arc 0.1.0\npart piece {\n  in len: length\n  in wide: length\n  in tall: length\n  body = block { length = len, width = wide, height = tall }\n}\npart asm {\n  cad = { sheet = \"A4\", scale = 1, views = [\"front\"] }\n  p0 = piece { len = 240 mm, wide = 160 mm, tall = 12 mm }\n",
    );
    for i in 1..16 {
        let len = 22 + i * 2;
        let x = -80 + (i % 4) * 52;
        let y = -55 + (i / 4) * 36;
        std::fmt::Write::write_fmt(
            &mut lines,
            format_args!(
                "  p{i} = piece {{ len = {len} mm, wide = 22 mm, tall = 16 mm }}\n  join p{i}.body on p0.body.top {{ at = {x} mm, across = {y} mm }}\n"
            ),
        )
        .expect("write");
    }
    lines.push_str("}\n");
    let lib = arc_design::Library::load("test", &|_| Some(lines.clone())).expect("load");
    let (design, bodies) = arc_design::design(&lib, None).expect("design");
    let (sheet, _) = compose(&design, &bodies, &Vec::new);
    assert!(!sheet.frame.is_empty(), "expected framed sheet");
    let m = sheet.look.margins;
    let top_y = sheet.height - m.top;
    let right_x = sheet.width - m.right;
    let inner = Box2 {
        low: P2::new(m.left, m.bottom),
        high: P2::new(right_x, top_y),
    };
    let mut balloons = 0_usize;
    for item in &sheet.items {
        let Item::Sign(sign) = item else {
            continue;
        };
        if sign.name != "ARC_PART" {
            continue;
        }
        balloons += 1;
        let mut bbox = crate::sheet::plan::extent(&sign.parts);
        for tag in &sign.tags {
            let s = crate::sheet::plan::span(&tag.words);
            bbox = Some(bbox.map_or(s, |cur| cur.joined(s)));
        }
        let local = bbox.expect("balloon bounds");
        let world = Box2 {
            low: local.low.shift(sign.at.x, sign.at.y),
            high: local.high.shift(sign.at.x, sign.at.y),
        };
        assert!(
            world.low.x >= inner.low.x - 1e-6
                && world.high.x <= inner.high.x + 1e-6
                && world.low.y >= inner.low.y - 1e-6
                && world.high.y <= inner.high.y + 1e-6,
            "balloon escaped sheet inner frame: world={world:?} inner={inner:?}"
        );
    }
    assert!(
        balloons >= 12,
        "expected >=12 assembly balloons, got {balloons}"
    );
}
