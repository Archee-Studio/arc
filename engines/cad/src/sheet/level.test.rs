use arc_solid::{Box3, V3};

use super::{DESCENT, DrawMode, GAP, Medium, MediumKind, ROW, SHELF_PAD, SPAN_GAP, halves, label};
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::{Anchor, Item, Lead, TEXT, Words, wide};
use crate::sheet::lines::Center;
use crate::sheet::open::Piece;
use crate::sight::Plane;

fn make_level(
    room: Box3,
    high: f64,
    low: f64,
    words: [String; 2],
    views: Option<Vec<String>>,
) -> Medium {
    let [hi_w, lo_w] = words;
    Medium {
        of: "room".to_owned(),
        room,
        kind: MediumKind::Oil,
        mode: DrawMode::Bath,
        up: V3::Z,
        high,
        words: vec![(high, hi_w, true), (low, lo_w, false)],
        views,
    }
}

#[test]
fn views_filter_distinguishes_omitted_and_empty() {
    let base = make_level(
        Box3 {
            low: V3::default(),
            high: V3::new(10.0, 10.0, 10.0),
        },
        5.0,
        2.0,
        [String::new(), String::new()],
        None,
    );
    assert!(base.shows("front"));
    assert!(base.shows("left"));
    let only_front = Medium {
        views: Some(vec!["front".to_owned()]),
        ..base
    };
    assert!(only_front.shows("front"));
    assert!(!only_front.shows("left"));
    let none = Medium {
        views: Some(Vec::new()),
        ..only_front
    };
    assert!(!none.shows("front"));
}

#[test]
fn wrapped_oil_labels_and_leaders_do_not_overlap() {
    let font_top = 1.48 * TEXT;
    let parts = halves("Max, 129,9\u{a0}mm trên đáy");
    assert_eq!(parts.len(), 2, "{parts:?}");
    assert!(
        ROW >= font_top + DESCENT,
        "ROW {ROW:.3} < full font height {:.3}",
        font_top + DESCENT
    );

    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let span_x = |w: &Words| {
        let width = wide(&w.text, w.height);
        match w.anchor {
            Anchor::Left => (w.at.x, w.at.x + width),
            Anchor::Middle => (w.at.x - width / 2.0, w.at.x + width / 2.0),
            Anchor::Right => (w.at.x - width, w.at.x),
        }
    };
    let narrow = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(30.0, 60.0),
    };
    let high = Center::Level {
        from: P2::new(0.0, 40.0),
        to: P2::new(30.0, 40.0),
        text: "Max, 129,9\u{a0}mm trên đáy".to_owned(),
        above: true,
        mode: DrawMode::Bath,
        style: super::LevelInk::Thin,
    };
    let low = Center::Level {
        from: P2::new(0.0, 20.0),
        to: P2::new(30.0, 20.0),
        text: "Min, 100,0\u{a0}mm trên đáy".to_owned(),
        above: false,
        mode: DrawMode::Bath,
        style: super::LevelInk::Thin,
    };
    let desk = crate::sheet::clear::Desk {
        items: Vec::new(),
        labels: vec![
            label(&high, &frame, narrow).unwrap(),
            label(&low, &frame, narrow).unwrap(),
        ],
    };
    let placed = desk.settle((narrow, 10.0), &|_| Vec::new());
    let all: Vec<&Words> = placed
        .iter()
        .filter_map(|item| match item {
            Item::Words(w) => Some(w),
            _ => None,
        })
        .collect();
    assert!(all.len() >= 2, "{all:?}");
    for (i, a) in all.iter().enumerate() {
        for b in all.iter().skip(i + 1) {
            let (a_lo, a_hi) = (a.at.y - DESCENT, a.at.y + font_top);
            let (b_lo, b_hi) = (b.at.y - DESCENT, b.at.y + font_top);
            let overlap_y = a_hi.min(b_hi) - a_lo.max(b_lo);
            let (a_l, a_r) = span_x(a);
            let (b_l, b_r) = span_x(b);
            let overlap_x = a_r.min(b_r) - a_l.max(b_l);
            assert!(
                overlap_y <= 0.0 || overlap_x <= 0.0,
                "overlap between {:?} and {:?}",
                a.text,
                b.text
            );
        }
    }
    let leads: Vec<_> = placed
        .iter()
        .filter_map(|item| match item {
            Item::Lead(Lead { points, .. }) => Some(points),
            _ => None,
        })
        .collect();
    assert!(!leads.is_empty(), "expected leader for narrow oil room");
    for lead in leads {
        if let [_, knee, end] = lead.as_slice() {
            let shelf_y = knee.y.max(end.y);
            let near = all
                .iter()
                .find(|w| (w.at.y - (shelf_y + GAP + DESCENT)).abs() < 1e-6);
            assert!(
                near.is_some(),
                "expected text above leader {knee:?}: {all:?}"
            );
        }
    }

    let wide_box = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(40.0, 60.0),
    };
    let high_w = Center::Level {
        from: P2::new(0.0, 40.0),
        to: P2::new(40.0, 40.0),
        text: "Max, 129,9\u{a0}mm trên đáy".to_owned(),
        above: true,
        mode: DrawMode::Bath,
        style: super::LevelInk::Thin,
    };
    let desk_w = crate::sheet::clear::Desk {
        items: Vec::new(),
        labels: vec![label(&high_w, &frame, wide_box).unwrap()],
    };
    let placed_w = desk_w.settle((wide_box, 10.0), &|_| Vec::new());
    let rows: Vec<&Words> = placed_w
        .iter()
        .filter_map(|item| match item {
            Item::Words(w) => Some(w),
            _ => None,
        })
        .collect();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let [top_row, bot_row] = rows.as_slice() else {
        return;
    };
    assert!(
        bot_row.at.y - DESCENT >= 40.0 + GAP - 1e-6,
        "{bot_row:?} too close to oil line"
    );
    assert!(
        (top_row.at.y - DESCENT) >= (bot_row.at.y + font_top) - 1e-6,
        "wrapped rows overlap: {top_row:?} vs {bot_row:?}"
    );
}

#[test]
fn cutaway_clips_level_lines_and_keeps_label_in_widest_pocket() {
    let camera = Camera::named("front").unwrap();
    let level = make_level(
        Box3 {
            low: V3::new(-100.0, -50.0, -60.0),
            high: V3::new(100.0, 50.0, 60.0),
        },
        -20.0,
        -40.0,
        ["High".to_owned(), "Low".to_owned()],
        None,
    );
    let plane = Some(Plane {
        at: V3::default(),
        toward: camera.toward,
    });
    let box_piece = |x0: f64, x1: f64, y0: f64, y1: f64| {
        let ring = vec![
            P2::new(x0, y0),
            P2::new(x1, y0),
            P2::new(x1, y1),
            P2::new(x0, y1),
        ];
        let reach = Box2::around(ring.iter().copied());
        Piece::with_reach(plane, ring, reach, camera, Vec::new())
    };

    let unclipped = level.lines(&camera, &[]);
    assert_eq!(unclipped.len(), 2);
    if let Center::Level { from, to, .. } = &unclipped[0] {
        assert!((from.x + 100.0).abs() < 1e-6 && (to.x - 100.0).abs() < 1e-6);
    }

    let above_only = [box_piece(20.0, 70.0, 10.0, 50.0)];
    let untouched = level.lines(&camera, &above_only);
    assert_eq!(untouched.len(), 2);
    if let Center::Level { from, to, .. } = &untouched[0] {
        assert!((from.x + 100.0).abs() < 1e-6 && (to.x - 100.0).abs() < 1e-6);
    }

    let pockets = [
        box_piece(30.0, 80.0, -50.0, -10.0),
        box_piece(-70.0, -50.0, -30.0, -10.0),
    ];
    let clipped = level.lines(&camera, &pockets);
    let highs: Vec<_> = clipped
        .iter()
        .filter_map(|c| match c {
            Center::Level { from, to, text, .. } if (from.y + 20.0).abs() < 1e-6 => {
                Some((from.x, to.x, text.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(highs.len(), 2);
    assert!((highs[0].0 + 70.0).abs() < 1e-4 && (highs[0].1 + 50.0).abs() < 1e-4);
    assert_eq!(highs[0].2, "");
    let high_shelf = wide("High", TEXT) + SHELF_PAD;
    let high_lo = (30.0 - high_shelf).max(-50.0 + SPAN_GAP);
    assert!((highs[1].0 - high_lo).abs() < 1e-4 && (highs[1].1 - 80.0).abs() < 1e-4);
    assert_eq!(highs[1].2, "High");

    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };
    let room_box = Box2 {
        low: P2::new(-100.0, -60.0),
        high: P2::new(100.0, 60.0),
    };
    assert!(label(&clipped[0], &frame, room_box).is_none());
    let lows: Vec<_> = clipped
        .iter()
        .filter_map(|c| match c {
            Center::Level { from, to, text, .. } if (from.y + 40.0).abs() < 1e-6 => {
                Some((from.x, to.x, text.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(lows.len(), 1);
    let low_shelf = wide("Low", TEXT) + SHELF_PAD;
    assert!((lows[0].0 - (30.0 - low_shelf)).abs() < 1e-4 && (lows[0].1 - 80.0).abs() < 1e-4);
    assert_eq!(lows[0].2, "Low");
}

#[test]
fn cutaway_labels_seat_on_shelf_beside_pocket_without_overlap() {
    let camera = Camera::named("front").unwrap();
    let high_text = "Mức dầu cao nhất, 108,3\u{a0}mm trên đáy";
    let low_text = "Mức dầu thấp nhất, 94,4\u{a0}mm trên đáy";
    let level = make_level(
        Box3 {
            low: V3::new(-230.0, -100.0, -289.43),
            high: V3::new(600.0, 100.0, 0.0),
        },
        -181.1,
        -195.0,
        [high_text.to_owned(), low_text.to_owned()],
        None,
    );
    let plane = Some(Plane {
        at: V3::default(),
        toward: camera.toward,
    });
    let ring = vec![
        P2::new(450.0, -289.43),
        P2::new(600.0, -289.43),
        P2::new(600.0, -100.0),
        P2::new(450.0, -100.0),
    ];
    let reach = Box2::around(ring.iter().copied());
    let pocket = [Piece::with_reach(plane, ring, reach, camera, Vec::new())];
    let lines = level.lines(&camera, &pocket);
    assert_eq!(lines.len(), 2);

    let shelf_hi = wide(high_text, TEXT) + SHELF_PAD;
    let shelf_lo = wide(low_text, TEXT) + SHELF_PAD;
    let (
        Center::Level {
            from: h_from,
            to: h_to,
            ..
        },
        Center::Level {
            from: l_from,
            to: l_to,
            ..
        },
    ) = (&lines[0], &lines[1])
    else {
        panic!("expected Center::Level");
    };
    assert!((h_from.x - (450.0 - shelf_hi)).abs() < 1e-3 && (h_to.x - 600.0).abs() < 1e-3);
    assert!((l_from.x - (450.0 - shelf_lo)).abs() < 1e-3 && (l_to.x - 600.0).abs() < 1e-3);
    assert!(h_from.x >= level.room.low.x && l_from.x >= level.room.low.x);

    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };
    let around = Box2 {
        low: P2::new(-230.0, -300.0),
        high: P2::new(600.0, 200.0),
    };
    let mut items = vec![
        Item::Stroke(Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(500.0, -230.0), P2::new(590.0, -120.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(400.0, -230.0), P2::new(440.0, -140.0)),
        }),
        Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(415.0, -230.0), P2::new(455.0, -140.0)),
        }),
    ];
    for c in &lines {
        if let Center::Level { from, to, .. } = c {
            items.push(Item::Stroke(Stroke {
                ink: Ink::Hidden,
                path: frame.path(&Path2::Line(*from, *to)),
            }));
        }
    }
    let desk = crate::sheet::clear::Desk {
        items,
        labels: lines
            .iter()
            .filter_map(|c| label(c, &frame, around))
            .collect(),
    };
    let placed = desk.settle((around, 10.0), &|_| Vec::new());
    let leads: Vec<_> = placed
        .iter()
        .filter(|item| matches!(item, Item::Lead(_)))
        .collect();
    assert!(
        leads.is_empty(),
        "expected shelf labels without far leader: {leads:?}"
    );

    let span_x = |w: &Words| {
        let width = wide(&w.text, w.height);
        match w.anchor {
            Anchor::Left => (w.at.x, w.at.x + width),
            Anchor::Middle => (w.at.x - width / 2.0, w.at.x + width / 2.0),
            Anchor::Right => (w.at.x - width, w.at.x),
        }
    };
    let all: Vec<&Words> = placed
        .iter()
        .filter_map(|item| match item {
            Item::Words(w) => Some(w),
            _ => None,
        })
        .collect();
    let high_w = all
        .iter()
        .find(|w| w.text == high_text)
        .expect("high label");
    let low_w = all.iter().find(|w| w.text == low_text).expect("low label");
    let font_top = 1.48 * TEXT;
    assert!(high_w.at.y - DESCENT >= level.high + GAP - 1e-6);
    assert!(low_w.at.y + font_top <= level.words[1].0 - GAP + 1e-6);
    for w in [high_w, low_w] {
        let (wl, wr) = span_x(w);
        assert!(
            wl >= level.room.low.x && wr <= level.room.high.x,
            "{w:?} outside room"
        );
        assert!(wl < 450.0, "{w:?} did not seat on cutaway shelf");
    }
    let (hl, hr) = span_x(high_w);
    let (ll, lr) = span_x(low_w);
    let overlap_x = hr.min(lr) - hl.max(ll);
    let overlap_y = (high_w.at.y + font_top).min(low_w.at.y + font_top)
        - (high_w.at.y - DESCENT).max(low_w.at.y - DESCENT);
    assert!(overlap_x <= 0.0 || overlap_y <= 0.0);

    let left_ring = vec![
        P2::new(-230.0, -289.43),
        P2::new(-80.0, -289.43),
        P2::new(-80.0, -100.0),
        P2::new(-230.0, -100.0),
    ];
    let left_reach = Box2::around(left_ring.iter().copied());
    let left_pocket = [Piece::with_reach(
        plane,
        left_ring,
        left_reach,
        camera,
        Vec::new(),
    )];
    let left_lines = level.lines(&camera, &left_pocket);
    if let Center::Level { from, to, .. } = &left_lines[0] {
        assert!((from.x + 230.0).abs() < 1e-3);
        assert!((to.x - (-80.0 + shelf_hi)).abs() < 1e-3);
        assert!(to.x <= level.room.high.x);
    } else {
        panic!("expected Center::Level");
    }
}

#[test]
fn oil_ripples_use_steady_pitch() {
    let camera = Camera::named("front").unwrap();
    let level = make_level(
        Box3 {
            low: V3::new(0.0, -50.0, -289.43),
            high: V3::new(200.0, 50.0, 0.0),
        },
        -181.1,
        -195.0,
        ["H".to_owned(), "L".to_owned()],
        None,
    );
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let strokes = level.section_rows(&camera, &[], plane, 1.0, super::LevelInk::Thin);
    let mut ys: Vec<f64> = strokes
        .iter()
        .filter_map(|s| match s.path {
            Path2::Line(a, b) if (a.y - b.y).abs() < 1e-6 => Some(a.y),
            _ => None,
        })
        .collect();
    ys.sort_by(|a, b| b.total_cmp(a));
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    assert!(
        ys.len() >= 15,
        "expected steady ripple density, got {}",
        ys.len()
    );
    let gaps: Vec<f64> = ys.windows(2).skip(1).map(|w| w[0] - w[1]).collect();
    let first = gaps[0];
    let last = gaps[gaps.len() - 1];
    assert!(
        (last - first).abs() < 1e-4,
        "expected uniform ripple pitch, first={first:.3} last={last:.3}"
    );
}

#[test]
fn elevation_views_emit_clipped_ripples_in_lower_cutaway_without_full_lines() {
    use arc_solid::{Body, Leaf, Outline, Pose, Shape};

    let outer = Outline::polygon(&[
        (-100.0, -80.0),
        (100.0, -80.0),
        (100.0, 20.0),
        (-100.0, 20.0),
    ]);
    let cavity = Outline::polygon(&[(-90.0, -70.0), (90.0, -70.0), (90.0, 20.0), (-90.0, 20.0)]);
    let mut room = Leaf::new(
        "base.room",
        Shape::Extrude {
            outline: cavity,
            length: 100.0,
        },
        Pose::new(V3::new(0.0, 50.0, 0.0), V3::new(0.0, -1.0, 0.0), V3::X),
    );
    room.cut = true;
    let base = Body {
        path: "base".to_owned(),
        leaves: vec![
            Leaf::new(
                "base.walls",
                Shape::Extrude {
                    outline: outer,
                    length: 120.0,
                },
                Pose::new(V3::new(0.0, 60.0, 0.0), V3::new(0.0, -1.0, 0.0), V3::X),
            ),
            room,
        ],
    };
    let level = make_level(
        Box3 {
            low: V3::new(-90.0, -50.0, -70.0),
            high: V3::new(90.0, 50.0, 20.0),
        },
        -20.0,
        -30.0,
        ["High".to_owned(), "Low".to_owned()],
        None,
    );
    let back = Camera {
        right: V3::new(-1.0, 0.0, 0.0),
        up: V3::Z,
        toward: V3::Y,
    };
    let views = [
        ("front", Camera::named("front").unwrap(), (10.0, 100.0)),
        ("back", back, (10.0, 100.0)),
        ("left", Camera::named("left").unwrap(), (10.0, 60.0)),
        ("right", Camera::named("right").unwrap(), (10.0, 60.0)),
    ];
    for (name, camera, (x0, x1)) in views {
        let plane = Some(Plane {
            at: V3::new(0.0, 0.0, -55.0),
            toward: camera.toward,
        });
        let ring = vec![
            P2::new(x0, -75.0),
            P2::new(x1, -75.0),
            P2::new(x1, -40.0),
            P2::new(x0, -40.0),
        ];
        let reach = Box2::around(ring.iter().copied());
        let pocket = [Piece::with_reach(plane, ring, reach, camera, Vec::new())];
        let strokes = level.rows(
            &camera,
            std::slice::from_ref(&base),
            &pocket,
            1.0,
            super::LevelInk::Thin,
        );
        assert!(
            !strokes.is_empty(),
            "{name}: expected oil ripples in lower cutaway pocket"
        );
        let limit_x = camera.flat(level.room.high).x.abs().min(x1);
        for stroke in &strokes {
            assert_eq!(stroke.ink, Ink::Thin);
            let Path2::Line(a, b) = stroke.path else {
                panic!("{name}: expected line ripple, got {:?}", stroke.path);
            };
            assert!((a.y - b.y).abs() < 1e-6);
            assert!(a.y > -70.0 && a.y < -40.0, "{name}: y out of pocket {a:?}");
            let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
            assert!(
                lo >= x0 - 1e-3 && hi <= limit_x + 1e-3,
                "{name}: x [{lo:.2}, {hi:.2}] outside [{x0:.2}, {limit_x:.2}]"
            );
        }
        assert!(
            level.lines(&camera, &pocket).is_empty(),
            "{name}: lower-only cutaway must not emit full-width oil lines"
        );
        let outside = [Piece::with_reach(
            Some(Plane {
                at: camera.toward * 999.0,
                toward: camera.toward,
            }),
            vec![
                P2::new(x0, -75.0),
                P2::new(x1, -75.0),
                P2::new(x1, -40.0),
                P2::new(x0, -40.0),
            ],
            reach,
            camera,
            Vec::new(),
        )];
        assert!(
            level
                .rows(
                    &camera,
                    std::slice::from_ref(&base),
                    &outside,
                    1.0,
                    super::LevelInk::Thin
                )
                .is_empty(),
            "{name}: plane outside room must emit no ripples"
        );
    }
}

#[test]
fn oil_label_candidates_stay_within_view_bounds() {
    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 0.5,
        turn: 0.0,
    };
    let around = Box2 {
        low: P2::new(-20.0, -100.0),
        high: P2::new(80.0, 100.0),
    };
    let line = Center::Level {
        from: P2::new(-120.0, -40.0),
        to: P2::new(120.0, -40.0),
        text: "Mức dầu thấp nhất, 95,9\u{a0}mm trên đáy".to_owned(),
        above: false,
        mode: DrawMode::Bath,
        style: super::LevelInk::Thin,
    };
    let lbl = label(&line, &frame, around).expect("label");
    let desk = crate::sheet::clear::Desk {
        items: Vec::new(),
        labels: vec![lbl],
    };
    let placed = desk.settle((around, 10.0), &|_| Vec::new());
    for item in placed {
        if let Item::Words(w) = item {
            let hw = wide(&w.text, w.height) * 0.5;
            assert!(
                w.at.x - hw >= around.low.x + 1.0 - 1e-6,
                "label clipped left: at={} hw={hw} low={}",
                w.at.x,
                around.low.x
            );
            assert!(
                w.at.x + hw <= around.high.x - 1.0 + 1e-6,
                "label clipped right: at={} hw={hw} high={}",
                w.at.x,
                around.high.x
            );
        }
    }
}
