use std::f64::consts::FRAC_PI_2;

use arc_solid::V3;

use super::{dedup_rounds, trim_spans};
use crate::camera::Camera;
use crate::flat::{Box2, P2};
use crate::marks::{Frame, Size};
use crate::paper::{Dim, Item};

fn vdim(y0: f64, y1: f64, line_x: f64, value: f64, label: &str) -> Item {
    Item::Dim(Dim {
        a: P2::new(0.0, y0),
        b: P2::new(0.0, y1),
        line: P2::new(line_x, y0),
        turn: FRAC_PI_2,
        label: label.to_owned(),
        value,
        bare: false,
        slide: 0.0,
        spot: None,
        layer: None,
    })
}

#[test]
fn near_duplicate_parallel_spans_collapse_and_preserve_stated_or_fit() {
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(300.0, 410.0),
    };
    let mut items = vec![
        vdim(0.0, 408.97, -20.0, 408.97, "408.97"),
        vdim(0.0, 404.91, -10.0, 404.91, "404.91"),
        vdim(404.91, 408.97, 320.0, 4.06, "4.06"),
        vdim(0.0, 200.0, -30.0, 200.0, "200"),
    ];
    let mut stated = vec![false; items.len()];
    trim_spans(&mut items, &mut stated, area, 1.0);
    let labels: Vec<&str> = items
        .iter()
        .filter_map(|i| match i {
            Item::Dim(d) => Some(d.label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, vec!["408.97", "200"]);

    let mut with_stated = vec![
        vdim(0.0, 408.97, -20.0, 408.97, "408.97"),
        vdim(0.0, 404.91, -10.0, 404.91, "404.91"),
    ];
    let mut st = vec![false, true];
    trim_spans(&mut with_stated, &mut st, area, 1.0);
    let kept: Vec<&str> = with_stated
        .iter()
        .filter_map(|i| match i {
            Item::Dim(d) => Some(d.label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(kept, vec!["404.91"]);
}

#[test]
fn duplicate_symmetric_rounds_keep_single_best_placed_occurrence() {
    let frame = Frame {
        camera: Camera::named("top").unwrap(),
        scale: 1.0,
        turn: 0.0,
    };
    let area = Box2 {
        low: P2::new(-200.0, -200.0),
        high: P2::new(200.0, 200.0),
    };
    let edge_dup = Size::Round {
        from: V3::new(-198.0, 0.0, 0.0),
        to: V3::new(-170.0, 0.0, 0.0),
        r: 40.0,
        label: "\u{2300}80 k6".to_owned(),
        value: 80.0,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "b1".to_owned(),
        own: true,
    };
    let inner_best = Size::Round {
        from: V3::new(-40.0, 0.0, 0.0),
        to: V3::new(10.0, 0.0, 0.0),
        r: 40.0,
        label: "\u{2300}80 k6".to_owned(),
        value: 80.0,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "b2".to_owned(),
        own: true,
    };
    let distinct = Size::Round {
        from: V3::new(50.0, 0.0, 0.0),
        to: V3::new(80.0, 0.0, 0.0),
        r: 55.0,
        label: "\u{2300}110 k6".to_owned(),
        value: 110.0,
        hole: false,
        at: None,
        twins: Vec::new(),
        path: "b3".to_owned(),
        own: true,
    };
    let explicit = Size::Round {
        from: V3::new(90.0, 0.0, 0.0),
        to: V3::new(120.0, 0.0, 0.0),
        r: 40.0,
        label: "\u{2300}80 k6".to_owned(),
        value: 80.0,
        hole: false,
        at: Some(15.0),
        twins: Vec::new(),
        path: "b4".to_owned(),
        own: true,
    };
    let kept = dedup_rounds(vec![&edge_dup, &inner_best, &distinct], &frame, area, &[]);
    let paths: Vec<&str> = kept
        .iter()
        .filter_map(|s| match s {
            Size::Round { path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(paths, vec!["b2", "b3"]);

    let kept_exp = dedup_rounds(vec![&edge_dup, &inner_best, &explicit], &frame, area, &[]);
    let exp_paths: Vec<&str> = kept_exp
        .iter()
        .filter_map(|s| match s {
            Size::Round { path, .. } => Some(path.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(exp_paths, vec!["b4"]);
}

#[test]
fn identical_stacked_slot_fits_deduplicate_keeping_distinct_and_distant() {
    let hdim = |x0: f64, x1: f64, y: f64, line_y: f64, label: &str| {
        Item::Dim(Dim {
            a: P2::new(x0, y),
            b: P2::new(x1, y),
            line: P2::new(x0, line_y),
            turn: 0.0,
            label: label.to_owned(),
            value: (x1 - x0).abs(),
            bare: false,
            slide: 0.0,
            spot: None,
            layer: None,
        })
    };
    let area = Box2 {
        low: P2::new(0.0, 0.0),
        high: P2::new(300.0, 300.0),
    };
    let mut items = vec![
        hdim(100.0, 136.0, 50.0, 40.0, "36 JS9/h9"),
        hdim(100.0, 136.0, 62.0, 72.0, "36 JS9/h9"),
        hdim(100.0, 136.0, 64.0, 82.0, "36 N9/h9"),
        hdim(100.0, 136.0, 180.0, 190.0, "36 JS9/h9"),
    ];
    let mut stated = vec![false, true, false, false];
    trim_spans(&mut items, &mut stated, area, 1.0);
    let kept: Vec<(&str, f64)> = items
        .iter()
        .filter_map(|i| match i {
            Item::Dim(d) => Some((d.label.as_str(), d.a.y)),
            _ => None,
        })
        .collect();
    assert_eq!(
        kept,
        vec![
            ("36 JS9/h9", 62.0),
            ("36 N9/h9", 64.0),
            ("36 JS9/h9", 180.0)
        ]
    );
}
