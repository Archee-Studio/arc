use super::{Foot, REACH, SHORT_SHELF, seat, shelves};
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::Frame;
use crate::paper::{Anchor, Item, Lead, Sign, Words};
use crate::sheet::extent;
use crate::signs::draw::SIGNS;
use crate::signs::read::{Look, Mark};
use crate::signs::site::Site;
use crate::steer::Steer;
use arc_solid::V3;

#[test]
fn vertical_shelves_include_tight_reach_and_short_elbow() {
    let foot = Foot {
        at: P2::new(100.0, 50.0),
        way: Some(P2::new(0.0, 1.0)),
    };
    assert!(REACH.iter().any(|r| (*r - 13.5).abs() < 1e-9));
    let built = shelves(
        &foot,
        crate::flat::Box2 {
            low: P2::new(50.0, 0.0),
            high: P2::new(150.0, 50.0),
        },
        &|end, points, _, _| Sign {
            name: "ARC_FRAME",
            at: end,
            turn: 0.0,
            parts: Vec::new(),
            tags: Vec::new(),
            leads: vec![Lead {
                points,
                dot: false,
                arrow: 3.0,
            }],
            code: None,
            grid: None,
            layer: None,
        },
    );
    assert!(built.iter().any(|(sign, _)| (sign.at.y - 63.5).abs() < 1e-9
        && (sign.at.x - (100.0 - SHORT_SHELF)).abs() < 1e-9));
}

fn tight_box_strokes(half_w: f64, half_h: f64) -> Vec<Stroke> {
    let corners = [
        P2::new(-half_w, -half_h),
        P2::new(half_w, -half_h),
        P2::new(half_w, half_h),
        P2::new(-half_w, half_h),
    ];
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| Stroke {
            ink: Ink::Outline,
            path: Path2::Line(*a, *b),
        })
        .collect()
}

fn blocker_text(x: f64, y: f64, text: &str) -> Item {
    Item::Words(Words {
        at: P2::new(x, y),
        text: text.to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    })
}

fn flat_mark(name: &str, at: V3, normal: V3, look: Look) -> Mark {
    Mark {
        name: name.to_owned(),
        path: name.to_owned(),
        axis: false,
        site: Site::Flat {
            corners: vec![
                V3::new(at.x - 10.0, at.y, at.z),
                V3::new(at.x + 10.0, at.y, at.z),
            ],
            normal,
        },
        also: Vec::new(),
        look,
        steer: Steer::default(),
    }
}

#[test]
fn tight_top_roughness_and_bottom_gdt_route_sideways_within_a3_border() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let half_w = 25.0;
    let half_h = 122.25;
    let sheet_h = 297.0;
    let margin = 5.0;
    let y_center = sheet_h / 2.0;
    let strokes = tight_box_strokes(half_w, half_h);
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    items.extend([
        blocker_text(0.0, half_h + 7.0, "196 ±0.1"),
        blocker_text(20.0, half_h + 14.0, "4x R8"),
        blocker_text(0.0, -half_h - 7.0, "20"),
        blocker_text(0.0, -half_h - 14.0, "100"),
    ]);
    let runout = SIGNS.iter().position(|s| s.name == "run-out").unwrap();
    let finish_mark = flat_mark(
        "top_face",
        V3::new(0.0, 0.0, half_h),
        V3::Z,
        Look::Finish {
            text: "Ra 1.25".to_owned(),
            machined: Some(true),
            around: false,
            process: String::new(),
        },
    );
    let gauge_mark = flat_mark(
        "bot_face",
        V3::new(0.0, 0.0, -half_h),
        V3::new(0.0, 0.0, -1.0),
        Look::Gauge {
            sign: runout,
            value: "0.05".to_owned(),
            round: false,
            material: None,
            zone: None,
            to: vec!["A".to_owned()],
            all_around: false,
            lower: None,
        },
    );
    let marks = [&finish_mark, &gauge_mark];
    let lost = seat(&frame, &strokes, &mut items, &marks);
    assert!(lost.is_empty(), "{lost:?}");
    let placed_box = extent(&items).unwrap();
    let total_h = placed_box.high.y - placed_box.low.y;
    let printable_h = sheet_h - 2.0 * margin;
    assert!(
        total_h <= printable_h,
        "height {total_h:.2} mm exceeds A3 border height {printable_h:.2} mm: {placed_box:?}"
    );
    let shift_y = y_center - f64::midpoint(placed_box.low.y, placed_box.high.y);
    for item in &items {
        if let Item::Sign(sign) = item {
            let b = extent(&sign.placed()).unwrap();
            let y0 = b.low.y + shift_y;
            let y1 = b.high.y + shift_y;
            assert!(
                y0 >= margin && y1 <= sheet_h - margin,
                "sign {} overflows border: y=[{y0:.2}, {y1:.2}]",
                sign.name
            );
        }
    }
}

#[test]
fn clear_direct_finish_and_short_gdt_keep_compact_straight_placement() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let strokes = tight_box_strokes(25.0, 20.0);
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let runout = SIGNS.iter().position(|s| s.name == "run-out").unwrap();
    let finish_mark = flat_mark(
        "top_face",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        Look::Finish {
            text: "Ra 1.6".to_owned(),
            machined: Some(true),
            around: false,
            process: String::new(),
        },
    );
    let gauge_mark = flat_mark(
        "bot_face",
        V3::new(0.0, 0.0, -20.0),
        V3::new(0.0, 0.0, -1.0),
        Look::Gauge {
            sign: runout,
            value: "0.05".to_owned(),
            round: false,
            material: None,
            zone: None,
            to: vec!["A".to_owned()],
            all_around: false,
            lower: None,
        },
    );
    let lost = seat(&frame, &strokes, &mut items, &[&finish_mark, &gauge_mark]);
    assert!(lost.is_empty(), "{lost:?}");
    let finish_sign = items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign),
            _ => None,
        })
        .unwrap();
    assert!(finish_sign.leads.is_empty());
    let gauge_sign = items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign),
            _ => None,
        })
        .unwrap();
    assert!((gauge_sign.at.y - (-28.0 - 3.5)).abs() < 1e-6);
    assert!(gauge_sign.at.x.abs() <= 5.0);
}

fn gauge_mark(name: &str, at: V3, normal: V3, kind: &str, value: &str, to: &[&str]) -> Mark {
    let sign = SIGNS.iter().position(|s| s.name == kind).unwrap();
    flat_mark(
        name,
        at,
        normal,
        Look::Gauge {
            sign,
            value: value.to_owned(),
            round: false,
            material: None,
            zone: None,
            to: to.iter().map(|s| (*s).to_owned()).collect(),
            all_around: false,
            lower: None,
        },
    )
}

fn keyway_dim(half_w: f64, top_y: f64) -> crate::paper::Dim {
    crate::paper::Dim {
        a: P2::new(-half_w, top_y),
        b: P2::new(half_w, top_y),
        line: P2::new(0.0, top_y + 7.0),
        turn: 0.0,
        label: "32 ±0.021".to_owned(),
        value: 32.0,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    }
}

#[test]
fn stacked_gdt_frames_share_one_leader_and_datum_cell() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let strokes = tight_box_strokes(10.0, 20.0);
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let sym = gauge_mark(
        "keyway.side2",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        "symmetry",
        "0.02",
        &["A"],
    );
    let par = gauge_mark(
        "keyway.side2",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        "parallelism",
        "0.02",
        &["A"],
    );
    let lost = seat(&frame, &strokes, &mut items, &[&sym, &par]);
    assert!(lost.is_empty(), "{lost:?}");
    let frames: Vec<&Sign> = items
        .iter()
        .filter_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(frames.len(), 1);
    let stacked = frames[0];
    assert_eq!(stacked.leads.len(), 1);
    assert!(stacked.code.is_none());
    let bounds = extent(&stacked.parts).unwrap();
    let height = bounds.high.y - bounds.low.y;
    assert!((height - 2.0 * super::CELL).abs() < 1e-6);
    let datums: Vec<_> = stacked
        .tags
        .iter()
        .filter(|tag| tag.words.text == "A")
        .collect();
    assert_eq!(datums.len(), 1);
    let mid_y = datums[0].words.at.y + datums[0].words.height / 2.0;
    assert!((mid_y - super::CELL).abs() < 1e-6);
    let values: Vec<_> = stacked
        .tags
        .iter()
        .filter(|tag| tag.words.text == "0.02")
        .collect();
    assert_eq!(values.len(), 2);
    assert!(values[0].words.at.y > super::CELL);
    assert!(values[1].words.at.y < super::CELL);
}

#[test]
fn stacked_gdt_frames_with_different_datums_keep_per_row_cells() {
    let sym = gauge_mark(
        "keyway.side2",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        "symmetry",
        "0.02",
        &["A"],
    );
    let perp = gauge_mark(
        "keyway.side2",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        "perpendicularity",
        "0.05",
        &["A", "B"],
    );
    let (drawn, height) = super::stack::draw(&[&sym, &perp]).unwrap();
    assert!((height - 2.0 * super::CELL).abs() < 1e-6);
    let datums_a: Vec<_> = drawn
        .tags
        .iter()
        .filter(|tag| tag.words.text == "A")
        .collect();
    let datums_b: Vec<_> = drawn
        .tags
        .iter()
        .filter(|tag| tag.words.text == "B")
        .collect();
    assert_eq!((datums_a.len(), datums_b.len()), (2, 1));
    assert!(datums_a[0].words.at.y > super::CELL);
    assert!(datums_a[1].words.at.y < super::CELL);
}

#[test]
fn gdt_leader_avoids_crossing_dimension_line() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let strokes = tight_box_strokes(10.0, 20.0);
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let dim = keyway_dim(8.0, 20.0);
    let dim_span = dim.lines()[0];
    items.push(Item::Dim(dim));
    let sym = gauge_mark(
        "keyway.side2",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        "symmetry",
        "0.02",
        &["A"],
    );
    let par = gauge_mark(
        "keyway.side2",
        V3::new(0.0, 0.0, 20.0),
        V3::Z,
        "parallelism",
        "0.02",
        &["A"],
    );
    let lost = seat(&frame, &strokes, &mut items, &[&sym, &par]);
    assert!(lost.is_empty(), "{lost:?}");
    let frames: Vec<&Sign> = items
        .iter()
        .filter_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(frames.len(), 1);
    let lead = &frames[0].leads[0];
    for pair in lead.points.windows(2) {
        let [a, b] = *pair else { continue };
        assert!(
            crate::check::crossing(&(a, b), &dim_span).is_none(),
            "leader segment ({a:?} -> {b:?}) crossed dim line {dim_span:?}"
        );
    }
}

fn vertical_wall_site(x: f64, y_lo: f64, y_hi: f64, nx: f64) -> Site {
    Site::Flat {
        corners: vec![
            V3::new(x, 0.0, y_lo),
            V3::new(x, 0.0, y_hi),
            V3::new(x, 10.0, y_lo),
            V3::new(x, 10.0, y_hi),
        ],
        normal: V3::new(nx, 0.0, 0.0),
    }
}

fn spec_table(low: P2, high: P2) -> Item {
    use crate::grid::{Grid, Slot};
    let grid = Grid {
        columns: vec![high.x - low.x],
        rows: vec![high.y - low.y],
        text: 3.5,
        slots: vec![Slot {
            row: 0,
            column: 0,
            down: 1,
            across: 1,
            text: "DATA".to_owned(),
            height: 3.5,
            anchor: Anchor::Left,
        }],
    };
    let w = high.x - low.x;
    let h = high.y - low.y;
    let lines = vec![
        Path2::Line(P2::new(0.0, 0.0), P2::new(w, 0.0)),
        Path2::Line(P2::new(w, 0.0), P2::new(w, h)),
        Path2::Line(P2::new(w, h), P2::new(0.0, h)),
        Path2::Line(P2::new(0.0, h), P2::new(0.0, 0.0)),
    ]
    .into_iter()
    .map(|path| {
        Item::Stroke(Stroke {
            ink: Ink::Frame,
            path,
        })
    })
    .collect();
    Item::Sign(Box::new(Sign {
        name: "ARC_TABLE",
        at: low,
        turn: 0.0,
        parts: lines,
        tags: Vec::new(),
        leads: Vec::new(),
        code: None,
        grid: Some(grid),
        layer: None,
    }))
}

#[test]
fn dual_branch_roughness_v_leader_shares_fork_and_points_to_both_walls() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let strokes = vec![
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-8.0, 0.0), P2::new(-8.0, 12.0)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(8.0, 0.0), P2::new(8.0, 12.0)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-8.0, 0.0), P2::new(8.0, 0.0)),
        },
    ];
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let ra_mark = Mark {
        path: "slot".to_owned(),
        name: "slot.left, slot.right".to_owned(),
        axis: false,
        site: vertical_wall_site(-8.0, 0.0, 12.0, 1.0),
        also: vec![vertical_wall_site(8.0, 0.0, 12.0, -1.0)],
        look: Look::Finish {
            text: "Ra 1.6".to_owned(),
            machined: Some(true),
            around: false,
            process: String::new(),
        },
        steer: Steer::default(),
    };
    let lost = seat(&frame, &strokes, &mut items, &[&ra_mark]);
    assert!(lost.is_empty(), "{lost:?}");
    let finishes: Vec<&Sign> = items
        .iter()
        .filter_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(finishes.len(), 1);
    let sign = finishes[0];
    assert_eq!(sign.leads.len(), 2);
    let tip0 = sign.leads[0].points[0];
    let fork0 = sign.leads[0].points[1];
    let tip1 = sign.leads[1].points[0];
    let fork1 = sign.leads[1].points[1];
    assert!(
        fork0.to(fork1) < 1e-6,
        "branches must share fork: {fork0:?} vs {fork1:?}"
    );
    assert!((tip0.x - (-8.0)).abs() < 1e-6 || (tip1.x - (-8.0)).abs() < 1e-6);
    assert!((tip0.x - 8.0).abs() < 1e-6 || (tip1.x - 8.0).abs() < 1e-6);
    assert!(sign.leads[0].arrow > 0.0 && sign.leads[1].arrow > 0.0);
    assert!(sign.leads[0].points.len() == 3);
}

#[test]
fn stacked_gdt_on_side_wall_routes_around_table_to_clear_side() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let strokes = tight_box_strokes(10.0, 20.0);
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let table_box = crate::flat::Box2 {
        low: P2::new(-75.0, -30.0),
        high: P2::new(-16.0, 35.0),
    };
    items.push(spec_table(table_box.low, table_box.high));
    let sym = Mark {
        path: "slot".to_owned(),
        name: "slot.left".to_owned(),
        axis: false,
        site: vertical_wall_site(-10.0, -20.0, 20.0, -1.0),
        also: Vec::new(),
        look: Look::Gauge {
            sign: SIGNS.iter().position(|s| s.name == "symmetry").unwrap(),
            value: "0.02".to_owned(),
            round: false,
            material: None,
            zone: None,
            to: vec!["A".to_owned()],
            all_around: false,
            lower: None,
        },
        steer: Steer::default(),
    };
    let par = Mark {
        look: Look::Gauge {
            sign: SIGNS.iter().position(|s| s.name == "parallelism").unwrap(),
            value: "0.02".to_owned(),
            round: false,
            material: None,
            zone: None,
            to: vec!["A".to_owned()],
            all_around: false,
            lower: None,
        },
        ..sym.clone()
    };
    let lost = seat(&frame, &strokes, &mut items, &[&sym, &par]);
    assert!(lost.is_empty(), "{lost:?}");
    let stacked = items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign.as_ref()),
            _ => None,
        })
        .unwrap();
    let placed_box = extent(&stacked.placed()).unwrap();
    assert!(
        !placed_box.meets(table_box),
        "stacked frame {placed_box:?} overlapped table {table_box:?}"
    );
}

#[test]
fn stacked_gdt_on_inner_horizontal_wall_escapes_sideways_around_table() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let mut strokes = tight_box_strokes(15.0, 25.0);
    strokes.push(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(-10.0, 6.0), P2::new(10.0, 6.0)),
    });
    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    let table_box = crate::flat::Box2 {
        low: P2::new(-30.0, 19.0),
        high: P2::new(30.0, 60.0),
    };
    items.push(spec_table(table_box.low, table_box.high));
    let sym = gauge_mark(
        "slot.top",
        V3::new(0.0, 0.0, 6.0),
        V3::Z,
        "symmetry",
        "0.02",
        &["A"],
    );
    let par = gauge_mark(
        "slot.top",
        V3::new(0.0, 0.0, 6.0),
        V3::Z,
        "parallelism",
        "0.02",
        &["A"],
    );
    let lost = seat(&frame, &strokes, &mut items, &[&sym, &par]);
    assert!(lost.is_empty(), "{lost:?}");
    let stacked = items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign.as_ref()),
            _ => None,
        })
        .unwrap();
    let placed_box = extent(&stacked.placed()).unwrap();
    assert!(
        !placed_box.meets(table_box),
        "stacked frame {placed_box:?} overlapped table {table_box:?}"
    );
    assert!(
        placed_box.high.x > 15.0 || placed_box.low.x < -15.0,
        "expected stacked frame to escape sideways outside body: {placed_box:?}"
    );
}
