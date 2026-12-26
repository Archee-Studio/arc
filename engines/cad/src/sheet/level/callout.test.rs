use super::{DrawMode, LevelInk, label};
use crate::camera::Camera;
use crate::flat::{Box2, P2};
use crate::marks::Frame;
use crate::paper::{Item, wide};
use crate::sheet::lines::Center;

#[test]
fn split_narrow_oil_segment_stays_inside_view_without_far_right_leader() {
    let camera = Camera::named("left").unwrap();
    let frame = Frame {
        camera,
        scale: 0.25,
        turn: 0.0,
    };
    let around = Box2 {
        low: P2::new(700.0, 400.0),
        high: P2::new(980.0, 560.0),
    };
    let line = Center::Level {
        from: P2::new(780.0 / frame.scale, 460.0 / frame.scale),
        to: P2::new(840.0 / frame.scale, 460.0 / frame.scale),
        text: "Mức dầu thấp nhất, 88,9\u{a0}mm trên đáy".to_owned(),
        above: false,
        mode: DrawMode::Bath,
        style: LevelInk::Hidden,
    };
    let desk = crate::sheet::clear::Desk {
        items: Vec::new(),
        labels: vec![label(&line, &frame, around).expect("label")],
    };
    let placed = desk.settle((around, 10.0), &|_| Vec::new());
    let has_lead = placed.iter().any(|item| matches!(item, Item::Lead(_)));
    assert!(
        !has_lead,
        "expected in-cavity placement instead of far leader: {placed:?}"
    );
    for item in placed {
        if let Item::Words(w) = item {
            let hw = wide(&w.text, w.height) * 0.5;
            assert!(
                w.at.x - hw >= around.low.x + 1.0 - 1e-6
                    && w.at.x + hw <= around.high.x - 1.0 + 1e-6,
                "label escaped view bounds: {w:?} vs {around:?}"
            );
        }
    }
}

#[test]
fn oil_leader_fallback_chooses_nearer_edge() {
    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };
    let around = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(60.0, 60.0),
    };
    let line = Center::Level {
        from: P2::new(4.0, 30.0),
        to: P2::new(20.0, 30.0),
        text: "Very long oil level label that cannot fit inside narrow view bounds anywhere"
            .to_owned(),
        above: false,
        mode: DrawMode::Bath,
        style: LevelInk::Hidden,
    };
    let lbl = label(&line, &frame, around).expect("label");
    let desk = crate::sheet::clear::Desk {
        items: Vec::new(),
        labels: vec![lbl],
    };
    let placed = desk.settle((around, 10.0), &|_| Vec::new());
    let lead = placed
        .iter()
        .find_map(|item| match item {
            Item::Lead(lead) => Some(lead),
            _ => None,
        })
        .expect("leader");
    assert!(
        lead.points[1].x < around.low.x,
        "expected left-edge leader for left-side segment, got {:?}",
        lead.points
    );
}
