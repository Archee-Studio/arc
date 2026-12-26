use std::f64::consts::FRAC_PI_6;

use arc_solid::Pose;

use super::holes::{HoleConstraint, MAX_HOLE_STEPS, narrow_hole_candidates, narrow_hole_smallest};
use super::mates::{classify_node, infer_join_props, infer_mate_fits, mesh_center_distance};
use super::patterns::{ThroughHardware, around_offsets, grid_offsets, mirror_pose, through_plan};
use super::ports::{
    along_to_view, deep_merge_records, expand_corner_shorthand, facing_to_flip,
    resolve_export_chain, validate_direction,
};
use super::stack::{compute_stack_offsets, stack_chain_summary};
use super::{InferredFrom, MateClass, infer_design, run_inline_tests};
use crate::library::Library;
use crate::model::{Fact, Node, Rim, Seat, design};
use crate::value::{Quantity, Value};

fn bare_node(name: &str, of: &str, host: Option<&str>, facts: Vec<(&str, Value, &str)>) -> Node {
    Node {
        name: name.to_owned(),
        path: format!("asm.{name}"),
        of: of.to_owned(),
        solid: false,
        cut: false,
        facts: facts
            .into_iter()
            .map(|(k, v, f)| Fact {
                name: k.to_owned(),
                value: v,
                formula: f.to_owned(),
                input: true,
                hidden: false,
                file: String::new(),
                line: 0,
                spot: None,
                origin: None,
                rests: Vec::new(),
            })
            .collect(),
        poses: vec![Pose::default()],
        pieces: Vec::new(),
        piece_kinds: Vec::new(),
        piece_edge_kinds: Vec::new(),
        host: host.map(str::to_owned),
        seat: Seat::default(),
        sunk: None,
        loose: false,
        rim: Rim::Whole,
        shifts: Vec::new(),
        evens: Vec::new(),
        rounds: Vec::new(),
        rests: Vec::new(),
        role: None,
        frame: None,
        nodes: Vec::new(),
    }
}

fn load_design(text: &str) -> crate::Design {
    let lib = Library::load("test.arcl", &|_| Some(text.to_owned())).expect("load");
    let (d, _) = design(&lib, None).expect("design");
    d
}

#[test]
fn infer_join_prop_and_explicit_override() {
    let mut parent = bare_node("asm", "asm", None, vec![]);
    parent.path = "asm".to_owned();
    let brg = bare_node(
        "brg",
        "bearing",
        None,
        vec![("d", Value::Number(Quantity::length(40.0)), "40 mm")],
    );
    let cover_infer = bare_node("cover", "cover", Some("asm.brg"), vec![]);
    let cover_explicit = bare_node(
        "cap",
        "cover",
        Some("asm.brg"),
        vec![("d", Value::Number(Quantity::length(55.0)), "55 mm")],
    );
    parent.nodes = vec![brg, cover_infer, cover_explicit];
    let mut out = Vec::new();
    infer_join_props(&mut parent, &mut out);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].from, InferredFrom::JoinProp);
    assert_eq!(out[0].path, "asm.cover");
    assert_eq!(out[0].field, "d");
    let inferred = parent.nodes[1]
        .facts
        .iter()
        .find(|f| f.name == "d")
        .unwrap();
    assert_eq!(inferred.value.number().unwrap().base, 40.0);
    let explicit = parent.nodes[2]
        .facts
        .iter()
        .find(|f| f.name == "d")
        .unwrap();
    assert_eq!(explicit.value.number().unwrap().base, 55.0);
}

#[test]
fn infer_mate_fit_for_bearing_on_shaft_and_bore() {
    let mut parent = bare_node("asm", "asm", None, vec![]);
    parent.path = "asm".to_owned();
    let shaft = bare_node(
        "shaft",
        "shaft",
        None,
        vec![("d", Value::Number(Quantity::length(40.0)), "40 mm")],
    );
    let brg_shaft = bare_node(
        "brg1",
        "rolling_bearing",
        Some("asm.shaft"),
        vec![
            ("d", Value::Number(Quantity::length(40.0)), "40 mm"),
            ("corner", Value::Number(Quantity::length(1.5)), "1.5 mm"),
        ],
    );
    let housing = bare_node(
        "housing",
        "housing_bore",
        None,
        vec![("bore", Value::Number(Quantity::length(80.0)), "80 mm")],
    );
    let brg_bore = bare_node(
        "brg2",
        "rolling_bearing",
        Some("asm.housing"),
        vec![
            ("d", Value::Number(Quantity::length(80.0)), "80 mm"),
            ("corner", Value::Number(Quantity::length(2.0)), "2.0 mm"),
            ("fit", Value::Text("J7".to_owned()), "\"J7\""),
        ],
    );
    assert_eq!(classify_node(&brg_shaft), MateClass::RollingBearing);
    assert_eq!(classify_node(&shaft), MateClass::Spindle);
    assert_eq!(classify_node(&housing), MateClass::Bore);
    parent.nodes = vec![shaft, brg_shaft, housing, brg_bore];
    let mut out = Vec::new();
    infer_mate_fits(&mut parent, &mut out);
    let fit1 = parent.nodes[1]
        .facts
        .iter()
        .find(|f| f.name == "fit")
        .unwrap();
    assert_eq!(fit1.value.text(), Some("k6"));
    let ra1 = parent.nodes[1]
        .facts
        .iter()
        .find(|f| f.name == "ra")
        .unwrap();
    assert!((ra1.value.number().unwrap().base - 1.6).abs() < 1e-9);
    let fillet1 = parent.nodes[1]
        .facts
        .iter()
        .find(|f| f.name == "shoulder_fillet")
        .unwrap();
    assert!(fillet1.value.number().unwrap().base < 1.5);
    let fit2 = parent.nodes[3]
        .facts
        .iter()
        .find(|f| f.name == "fit")
        .unwrap();
    assert_eq!(fit2.value.text(), Some("J7"));
    assert!(out.iter().all(|i| i.from == InferredFrom::MateFit));
}

#[test]
fn hole_narrowing_picks_smallest_and_fails_closed() {
    let cands = vec![
        Value::Number(Quantity::length(20.0)),
        Value::Number(Quantity::length(30.0)),
        Value::Number(Quantity::length(25.0)),
        Value::Number(Quantity::length(40.0)),
    ];
    let constraints = vec![HoleConstraint::MinMm(25.0), HoleConstraint::MaxMm(35.0)];
    let (picked, inf) =
        narrow_hole_smallest("asm.shaft", "d", &cands, &constraints, |_| true).expect("narrow");
    assert_eq!(picked.number().unwrap().base, 25.0);
    assert_eq!(inf.from, InferredFrom::HoleNarrow);

    let none = narrow_hole_candidates(&cands, &[HoleConstraint::MinMm(100.0)], |_| true);
    assert!(none.is_err());

    let tied = vec![
        Value::Number(Quantity::length(25.0)),
        Value::Number(Quantity::length(25.0)),
    ];
    let ambig = narrow_hole_smallest("asm.shaft", "d", &tied, &[], |_| true);
    assert!(ambig.is_err());

    let huge = vec![Value::Number(Quantity::length(10.0)); MAX_HOLE_STEPS + 1];
    assert!(narrow_hole_candidates(&huge, &[], |_| true).is_err());
}

#[test]
fn stack_pattern_and_mesh_helpers() {
    let steps = compute_stack_offsets(
        &[
            ("spacer".to_owned(), 10.0),
            ("bearing".to_owned(), 20.0),
            ("gear".to_owned(), 30.0),
        ],
        2.0,
        1.0,
    )
    .expect("stack");
    assert_eq!(steps[0].start_mm, 0.0);
    assert_eq!(steps[1].start_mm, 11.0);
    assert_eq!(steps[2].start_mm, 32.0);
    let (total, names) = stack_chain_summary(&steps);
    assert!((total - 62.0).abs() < 1e-9);
    assert_eq!(names, vec!["spacer", "bearing", "gear"]);

    let around = around_offsets(6, 80.0, 0.0).expect("around");
    assert_eq!(around.len(), 6);
    assert!((around[0].0 - 80.0).abs() < 1e-9);

    let grid = grid_offsets(2, 4, 180.0, 90.0).expect("grid");
    assert_eq!(grid.len(), 8);
    assert!((grid[0].0 - (-90.0)).abs() < 1e-9);

    assert!(mirror_pose(Pose::default(), "xz").is_ok());
    assert!(
        mirror_pose(Pose::default(), "xw")
            .unwrap_err()
            .contains("xz")
    );

    let plan = through_plan(
        &["lid.flange".to_owned(), "base.flange".to_owned()],
        ThroughHardware {
            nut: true,
            flat_ring: true,
        },
    );
    assert_eq!(plan.hole_kind, "clearance");
    assert!(plan.nut && plan.flat_ring);

    let spur = mesh_center_distance(2.0, 20.0, 40.0, 0.0).expect("spur");
    assert!((spur - 60.0).abs() < 1e-9);
    let helical = mesh_center_distance(2.0, 20.0, 40.0, FRAC_PI_6).expect("helical");
    assert!(helical > spur);
}

#[test]
fn port_direction_corner_and_merge_helpers() {
    assert_eq!(expand_corner_shorthand("all").unwrap().len(), 4);
    assert_eq!(expand_corner_shorthand("upright").unwrap().len(), 4);
    assert_eq!(expand_corner_shorthand("top").unwrap().len(), 4);
    assert_eq!(expand_corner_shorthand("bottom").unwrap().len(), 4);

    assert_eq!(validate_direction("front").unwrap(), "front");
    assert!(validate_direction("frnt").unwrap_err().contains("front"));
    assert!(!facing_to_flip("out").unwrap());
    assert!(facing_to_flip("in").unwrap());
    assert_eq!(along_to_view("x").unwrap(), "right");
    assert_eq!(along_to_view("z").unwrap(), "top");
    assert!(along_to_view("w").is_err());

    let exports = vec![
        ("bore_one".to_owned(), "sub_bore".to_owned()),
        ("sub_bore".to_owned(), "base.bore_one".to_owned()),
    ];
    assert_eq!(
        resolve_export_chain(&exports, "bore_one").as_deref(),
        Some("base.bore_one")
    );
    let cycle = vec![
        ("a".to_owned(), "b".to_owned()),
        ("b".to_owned(), "a".to_owned()),
    ];
    assert!(resolve_export_chain(&cycle, "a").is_some());

    let mut base = vec![(
        "cad".to_owned(),
        Value::Record(vec![
            ("scale".to_owned(), Value::Number(Quantity::plain(0.5))),
            ("dims".to_owned(), Value::Flag(true)),
        ]),
    )];
    let over = vec![(
        "cad".to_owned(),
        Value::Record(vec![(
            "scale".to_owned(),
            Value::Number(Quantity::plain(0.2)),
        )]),
    )];
    deep_merge_records(&mut base, over);
    let Value::Record(merged) = &base[0].1 else {
        panic!("expected record");
    };
    assert_eq!(merged.len(), 2);
}

#[test]
fn end_to_end_default_export_cad_merge_when_and_inline_tests() {
    let src = "arc 0.1.0\npart base {\n  b = block { length = 20 mm, width = 20 mm, height = 20 mm, corners = [\"all\"], round = 2 mm }\n  export bore_one = b\n}\npart asm {\n  default material = \"GX15-32\"\n  in include_cap = false\n  p = { d = 30 mm, t = 10 mm }\n  with p {\n    d_val = d\n  }\n  main = base { }\n  when include_cap {\n    cap = cylinder { d = p.d, length = p.t }\n    join cap on main.end\n  }\n  cad = { dims = true, open = @main.b }\n  cad += { heading = \"asm\" }\n  test check_dims {\n    check d_val == 30 mm\n  }\n}\n";
    let mut d = load_design(src);
    assert_eq!(d.root.nodes.len(), 1);
    let _inferences = infer_design(&mut d);
    let d_val = d
        .root
        .facts
        .iter()
        .find(|f| f.name == "d_val")
        .expect("d_val");
    assert_eq!(d_val.value.number().unwrap().base, 30.0);
    let cad = d.root.facts.iter().find(|f| f.name == "cad").expect("cad");
    assert!(cad.value.field("dims").is_some());
    assert!(cad.value.field("heading").is_some());
    assert!(
        matches!(cad.value.field("open"), Some(Value::Thing { path, .. }) if path.ends_with(".b")),
        "cad = {:?}",
        cad.value
    );

    let lib = Library::load("test.arcl", &|_| Some(src.to_owned())).expect("lib");
    let results = run_inline_tests(&lib);
    assert_eq!(results.len(), 1);
    assert!(
        results[0].pass,
        "inline test failed: {:?}",
        results[0].failed
    );
}
