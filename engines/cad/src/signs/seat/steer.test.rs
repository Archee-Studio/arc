use super::seat;
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::grid::{Grid, Slot};
use crate::marks::Frame;
use crate::paper::{Anchor, Item, Sign};
use crate::sheet::extent;
use crate::signs::draw::SIGNS;
use crate::signs::read::{Look, Mark};
use crate::signs::site::Site;
use crate::steer::{Side, Steer};
use arc_solid::V3;

fn box_strokes(half_w: f64, half_h: f64) -> Vec<Stroke> {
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

fn gauge(kind: &str, steer: Steer) -> Mark {
    let sign = SIGNS.iter().position(|s| s.name == kind).unwrap();
    Mark {
        name: "slot.top".to_owned(),
        path: "slot.top".to_owned(),
        axis: false,
        site: Site::Flat {
            corners: vec![V3::new(-10.0, 0.0, 20.0), V3::new(10.0, 0.0, 20.0)],
            normal: V3::Z,
        },
        also: Vec::new(),
        look: Look::Gauge {
            sign,
            value: "0.02".to_owned(),
            round: false,
            material: None,
            zone: None,
            to: vec!["A".to_owned()],
            all_around: false,
            lower: None,
        },
        steer,
    }
}

fn blocker(low: P2, high: P2) -> Item {
    let (w, h) = (high.x - low.x, high.y - low.y);
    let lines = [
        (0.0, 0.0, w, 0.0),
        (w, 0.0, w, h),
        (w, h, 0.0, h),
        (0.0, h, 0.0, 0.0),
    ]
    .into_iter()
    .map(|(x0, y0, x1, y1)| {
        Item::Stroke(Stroke {
            ink: Ink::Frame,
            path: Path2::Line(P2::new(x0, y0), P2::new(x1, y1)),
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
        grid: Some(Grid {
            columns: vec![w],
            rows: vec![h],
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
        }),
        layer: None,
    }))
}

#[test]
fn side_right_biases_stacked_frame_without_forcing_overlap() {
    let frame = Frame {
        camera: Camera::named("front").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let strokes = box_strokes(15.0, 20.0);
    let steer = Steer {
        view: None,
        side: Some(Side::Right),
        layer: Some("GDT_CUSTOM".to_owned()),
    };
    let sym = gauge("symmetry", steer.clone());
    let par = gauge("parallelism", steer);

    let mut items: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    assert!(seat(&frame, &strokes, &mut items, &[&sym, &par]).is_empty());
    let stacked = items
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign.as_ref()),
            _ => None,
        })
        .unwrap();
    assert_eq!(stacked.layer.as_deref(), Some("GDT_CUSTOM"));
    let body = extent(
        &Sign {
            leads: Vec::new(),
            ..stacked.clone()
        }
        .placed(),
    )
    .unwrap();
    let mid = body.low.mix(body.high, 0.5);
    let tip = stacked.leads[0].points[0];
    assert!(mid.x > tip.x, "mid={mid:?} tip={tip:?}");

    let table_box = Box2 {
        low: P2::new(1.0, 15.0),
        high: P2::new(80.0, 60.0),
    };
    let mut blocked: Vec<Item> = strokes.iter().cloned().map(Item::Stroke).collect();
    blocked.push(blocker(table_box.low, table_box.high));
    assert!(seat(&frame, &strokes, &mut blocked, &[&sym, &par]).is_empty());
    let placed = blocked
        .iter()
        .find_map(|item| match item {
            Item::Sign(sign) if sign.name == "ARC_FRAME" => Some(sign.as_ref()),
            _ => None,
        })
        .unwrap();
    assert!(!extent(&placed.placed()).unwrap().meets(table_box));
}
