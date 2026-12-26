use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{
    MAX_SHOWN_PARTS, PartWitness, box_gap_and_axis, format_one, nearest_body_gap, show, show_order,
    stuck_witnesses,
};
use crate::show::steps::{Order, Stuck, Way};

fn cyl_body(path: &str, outer_d: f64, inner_d: f64, length: f64, shift_x: f64) -> Body {
    let r_in = inner_d / 2.0;
    let r_out = outer_d / 2.0;
    let outline = Outline::polygon(&[(0.0, r_in), (0.0, r_out), (length, r_out), (length, r_in)]);
    let shape = Shape::Turn {
        outline,
        sweep: TAU,
    };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            format!("{path}.turn"),
            shape,
            Pose::shift(V3::new(shift_x, 0.0, 0.0)),
        )],
    }
}

fn block_with_x_bore(path: &str, lx: f64, half_yz: f64, length: f64, bore_d: f64) -> Body {
    let mut b = box_body(path, lx, -half_yz, -half_yz, lx + length, half_yz, half_yz);
    let r = bore_d / 2.0;
    let bore_outline =
        Outline::polygon(&[(0.0, 0.0), (0.0, r), (length + 4.0, r), (length + 4.0, 0.0)]);
    let mut bore = Leaf::new(
        format!("{path}.bore"),
        Shape::Turn {
            outline: bore_outline,
            sweep: TAU,
        },
        Pose::shift(V3::new(lx - 2.0, 0.0, 0.0)),
    );
    bore.cut = true;
    b.leaves.push(bore);
    b
}

fn box_body(path: &str, lx: f64, ly: f64, lz: f64, hx: f64, hy: f64, hz: f64) -> Body {
    let outline = Outline::polygon(&[(ly, lz), (hy, lz), (hy, hz), (ly, hz)]);
    let length = hx - lx;
    let pose = Pose::shift(V3::new(lx, 0.0, 0.0));
    let shape = Shape::Extrude { outline, length };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(format!("{path}.solid"), shape, pose)],
    }
}

fn hollow_shell_body(
    path: &str,
    outer: (f64, f64, f64, f64, f64, f64),
    inner: (f64, f64, f64, f64, f64, f64),
) -> Body {
    let mut b = box_body(path, outer.0, outer.1, outer.2, outer.3, outer.4, outer.5);
    let cut_outline = Outline::polygon(&[
        (inner.1, inner.2),
        (inner.4, inner.2),
        (inner.4, inner.5),
        (inner.1, inner.5),
    ]);
    let cut_len = inner.3 - inner.0;
    let cut_pose = Pose::shift(V3::new(inner.0, 0.0, 0.0));
    let mut cut = Leaf::new(
        format!("{path}.cavity"),
        Shape::Extrude {
            outline: cut_outline,
            length: cut_len,
        },
        cut_pose,
    );
    cut.cut = true;
    b.leaves.push(cut);
    b
}

#[test]
fn witness_reports_exact_easiest_axis_blocker_and_overlap() {
    let core = box_body("assy.core", 0.0, 0.0, 0.0, 20.0, 20.0, 10.0);
    let top_cover = box_body("assy.top_cover", -2.0, 15.8, 12.0, 22.0, 30.0, 20.0);
    let bot_plate = box_body("assy.bot_plate", -2.0, -5.0, -10.0, 22.0, 25.0, -2.0);
    let left_wall = box_body("assy.left_wall", -10.0, -2.0, -2.0, -2.0, 22.0, 12.0);
    let right_wall = box_body("assy.right_wall", 22.0, -2.0, -2.0, 30.0, 22.0, 12.0);
    let back_wall = box_body("assy.back_wall", -2.0, -10.0, -2.0, 22.0, -2.0, 12.0);
    let front_stop = box_body("assy.front_stop", -2.0, 22.0, -2.0, 22.0, 30.0, 12.0);
    let order = Order {
        steps: Vec::new(),
        stuck: vec![Stuck {
            bodies: vec!["assy.core".to_owned()],
            nearest: "assy.core".to_owned(),
            along: Way([0.0, 0.0, 1.0]),
            stopped_by: vec!["assy.top_cover".to_owned()],
        }],
        skipped: false,
    };
    let witnesses = stuck_witnesses(
        &[
            core, top_cover, bot_plate, left_wall, right_wall, back_wall, front_stop,
        ],
        &order,
    );
    assert_eq!(witnesses.len(), 1);
    let w = &witnesses[0];
    assert_eq!(w.part, "assy.core");
    assert_eq!(w.best_axis, "+z");
    assert!(!w.is_sealed_cavity);
    assert_eq!(w.enclosing_body, None);
    assert_eq!(w.blockers.len(), 1);
    assert_eq!(w.blockers[0].body, "assy.top_cover");
    assert!(
        (w.overlap_mm - 4.2).abs() < 0.01,
        "overlap={}",
        w.overlap_mm
    );
    assert_eq!(w.blockers[0].u_axis, "x");
    assert_eq!(w.blockers[0].v_axis, "y");
    assert!((w.blockers[0].v_overlap_mm - 4.2).abs() < 0.01);
    let line = format_one(w);
    assert!(
        line.contains("easiest +z blocked by assy.top_cover (overlap 4.2 mm"),
        "{line}"
    );
}

#[test]
fn witness_detects_sealed_cavity_and_open_channel() {
    let core = box_body("sealed.core", 13.0, 13.0, 13.0, 27.0, 27.0, 27.0);
    let closed_shell = hollow_shell_body(
        "sealed.shell",
        (0.0, 0.0, 0.0, 40.0, 40.0, 40.0),
        (8.0, 8.0, 8.0, 32.0, 32.0, 32.0),
    );
    let order = Order {
        steps: Vec::new(),
        stuck: vec![Stuck {
            bodies: vec!["sealed.core".to_owned(), "sealed.shell".to_owned()],
            nearest: "sealed.core".to_owned(),
            along: Way([0.0, 0.0, 1.0]),
            stopped_by: vec!["sealed.shell".to_owned()],
        }],
        skipped: false,
    };
    let ws = stuck_witnesses(&[core.clone(), closed_shell], &order);
    let core_w = ws.iter().find(|w| w.part == "sealed.core").unwrap();
    assert!(core_w.is_sealed_cavity);
    assert_eq!(core_w.enclosing_body.as_deref(), Some("sealed.shell"));
    let shell_w = ws.iter().find(|w| w.part == "sealed.shell").unwrap();
    assert!(!shell_w.is_sealed_cavity);
    assert_eq!(shell_w.enclosing_body, None);
    let line = format_one(core_w);
    assert!(
        line.contains("trapped inside sealed.shell on all 6 axes"),
        "{line}"
    );

    let open_top = hollow_shell_body(
        "sealed.shell",
        (0.0, 0.0, 0.0, 40.0, 40.0, 40.0),
        (8.0, 8.0, 8.0, 32.0, 32.0, 45.0),
    );
    let open_ws = stuck_witnesses(&[core, open_top], &order);
    let open_core = open_ws.iter().find(|w| w.part == "sealed.core").unwrap();
    assert!(!open_core.is_sealed_cavity);
    assert_eq!(open_core.best_axis, "+z");
    assert!(open_core.blockers.is_empty());
}

#[test]
fn witness_caps_output_to_eight_parts() {
    let ws: Vec<PartWitness> = (0..12)
        .map(|i| PartWitness {
            part: format!("p{i}"),
            best_axis: "+z",
            blocker_count: 1,
            blockers: Vec::new(),
            overlap_mm: 2.0,
            is_sealed_cavity: false,
            enclosing_body: None,
        })
        .collect();
    let mut out = String::new();
    show(&ws, &mut out);
    assert_eq!(MAX_SHOWN_PARTS, 8);
    assert_eq!(
        out.lines()
            .filter(|l| l.trim_start().starts_with("stuck p"))
            .count(),
        8
    );
    assert!(out.contains("... and 4 more stuck parts"), "{out}");
}

#[test]
fn box_gap_and_nearest_body_report_axis_and_mm() {
    let a = box_body("assy.a", 0.0, 0.0, 0.0, 10.0, 10.0, 10.0);
    let b = box_body("assy.b", 0.0, 0.0, 14.5, 10.0, 10.0, 20.0);
    let (gap, axis) = box_gap_and_axis(a.bounds().unwrap(), b.bounds().unwrap());
    assert!((gap - 4.5).abs() < 1e-6);
    assert_eq!(axis, "+z");
    let near = nearest_body_gap(&[a, b], "assy.a").unwrap();
    assert_eq!(near.0, "assy.b");
    assert!((near.1 - 4.5).abs() < 1e-6);
    assert_eq!(near.2, "+z");
}

#[test]
fn witness_open_ended_cylindrical_housing_never_reports_sealed_cavity() {
    let housing = cyl_body("assy.housing", 40.0, 16.0, 30.0, 0.0);
    let shaft = cyl_body("assy.shaft", 15.2, 0.0, 20.0, 5.0);
    let gear = cyl_body("assy.gear", 15.2, 6.0, 12.0, 9.0);
    let order_shaft = Order {
        steps: Vec::new(),
        stuck: vec![Stuck {
            bodies: vec!["assy.shaft".to_owned(), "assy.housing".to_owned()],
            nearest: "assy.shaft".to_owned(),
            along: Way([0.0, 0.0, 1.0]),
            stopped_by: vec!["assy.housing".to_owned()],
        }],
        skipped: false,
    };
    let ws = stuck_witnesses(&[housing.clone(), shaft], &order_shaft);
    let sw = ws.iter().find(|w| w.part == "assy.shaft").unwrap();
    assert!(!sw.is_sealed_cavity, "{sw:?}");
    assert_eq!(sw.enclosing_body, None, "{sw:?}");
    assert!(sw.blockers.is_empty(), "{sw:?}");
    assert!(matches!(sw.best_axis, "+x" | "-x"), "{sw:?}");
    assert!(!format_one(sw).contains("trapped inside"));

    let order_gear = Order {
        steps: Vec::new(),
        stuck: vec![Stuck {
            bodies: vec!["assy.gear".to_owned()],
            nearest: "assy.gear".to_owned(),
            along: Way([0.0, 1.0, 0.0]),
            stopped_by: vec!["assy.housing".to_owned()],
        }],
        skipped: false,
    };
    let gws = stuck_witnesses(&[housing, gear], &order_gear);
    assert!(!gws[0].is_sealed_cavity, "{gws:?}");
    assert_eq!(gws[0].enclosing_body, None, "{gws:?}");
    assert!(gws[0].blockers.is_empty(), "{gws:?}");
}

#[test]
fn witness_tight_shaft_in_cut_bore_skips_empty_aabb_corners() {
    let housing = block_with_x_bore("assy.block", 0.0, 20.0, 30.0, 16.0);
    let shaft = cyl_body("assy.shaft", 15.2, 0.0, 20.0, 5.0);
    let order = Order {
        steps: Vec::new(),
        stuck: vec![Stuck {
            bodies: vec!["assy.shaft".to_owned()],
            nearest: "assy.shaft".to_owned(),
            along: Way([0.0, 1.0, 0.0]),
            stopped_by: vec!["assy.block".to_owned()],
        }],
        skipped: false,
    };
    let ws = stuck_witnesses(&[housing, shaft], &order);
    let sw = &ws[0];
    assert!(!sw.is_sealed_cavity, "{sw:?}");
    assert_eq!(sw.enclosing_body, None, "{sw:?}");
    assert!(sw.blockers.is_empty(), "{sw:?}");
    assert!(matches!(sw.best_axis, "+x" | "-x"), "{sw:?}");
}

#[test]
fn witness_caps_large_stuck_stack_to_max_shown_parts() {
    let count = 120;
    let bodies: Vec<Body> = (0..count)
        .map(|i| {
            let z = f64::from(i) * 5.0;
            box_body(&format!("stack.p{i}"), 0.0, 0.0, z, 20.0, 20.0, z + 5.0)
        })
        .collect();
    let names: Vec<String> = (0..count).map(|i| format!("stack.p{i}")).collect();
    let order = Order {
        steps: Vec::new(),
        stuck: vec![Stuck {
            bodies: names,
            nearest: "stack.p0".to_owned(),
            along: Way([0.0, 0.0, 1.0]),
            stopped_by: vec!["stack.p1".to_owned()],
        }],
        skipped: false,
    };
    let ws = stuck_witnesses(&bodies, &order);
    assert_eq!(ws.len(), MAX_SHOWN_PARTS);
    assert_eq!(ws[0].part, "stack.p0");
    let mut out = String::new();
    show_order(&ws, &order, &mut out);
    assert!(out.contains("... and 112 more stuck parts"), "{out}");
}
