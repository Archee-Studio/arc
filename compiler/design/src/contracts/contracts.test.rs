use arc_solid::{Pose, V3};

use super::{
    ContractKind, axial_stop_gap_to_machine_fix, balloon_fix_from_report,
    check_axial_stop_gaps_with_sources, check_conservation, check_disassembly_openings,
    check_hub_clamp, check_joint_visibility, check_lifting_points, check_split_line,
    check_uncut_hardware, check_wet_enclosure, missing_balloon_fixes, verify_spec_source,
};
use crate::model::{Check, Design, Fact, Node, Rim, Seat, WorldFrame};
use crate::value::{Quantity, Value};

fn mm(val: f64) -> Value {
    Value::Number(Quantity::length(val))
}

fn kw(val: f64) -> Value {
    Value::Number(Quantity {
        base: val * 1e9,
        dims: [12, 6, -18, 0, 0],
        unit: Some("kW".to_owned()),
        fit: None,
        worked: true,
    })
}

fn rpm(val: f64) -> Value {
    Value::Number(Quantity {
        base: val * std::f64::consts::TAU / 60.0,
        dims: [0, 0, -6, 0, 6],
        unit: Some("rpm".to_owned()),
        fit: None,
        worked: true,
    })
}

fn nm(val: f64) -> Value {
    Value::Number(Quantity {
        base: val * 1e6,
        dims: [12, 6, -12, 0, 0],
        unit: Some("Nm".to_owned()),
        fit: None,
        worked: true,
    })
}

fn kg(val: f64) -> Value {
    Value::Number(Quantity {
        base: val,
        dims: [0, 6, 0, 0, 0],
        unit: Some("kg".to_owned()),
        fit: None,
        worked: true,
    })
}

fn plain_num(val: f64) -> Value {
    Value::Number(Quantity::plain(val))
}

fn fact(name: &str, value: Value, formula: &str, file: &str, line: usize) -> Fact {
    Fact {
        name: name.to_owned(),
        value,
        formula: formula.to_owned(),
        input: false,
        hidden: false,
        file: file.to_owned(),
        line,
        spot: None,
        origin: None,
        rests: Vec::new(),
    }
}

fn node(name: &str, path: &str, of: &str, facts: Vec<Fact>, nodes: Vec<Node>) -> Node {
    Node {
        name: name.to_owned(),
        path: path.to_owned(),
        of: of.to_owned(),
        solid: false,
        cut: false,
        facts,
        poses: vec![Pose::default()],
        pieces: Vec::new(),
        piece_kinds: Vec::new(),
        piece_edge_kinds: Vec::new(),
        host: None,
        seat: Seat::default(),
        sunk: None,
        loose: false,
        rim: Rim::Whole,
        shifts: Vec::new(),
        evens: Vec::new(),
        rounds: Vec::new(),
        rests: Vec::new(),
        role: None,
        frame: Some(WorldFrame::from_pose(&Pose::default())),
        nodes,
    }
}

fn make_design(root: Node, checks: Vec<Check>) -> Design {
    Design {
        arc: "0.1.0".to_owned(),
        file: "pump.arcl".to_owned(),
        root,
        checks,
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    }
}

fn make_check(path: &str, label: &str, test: &str) -> Check {
    Check {
        path: path.to_owned(),
        label: Some(label.to_owned()),
        test: test.to_owned(),
        detail: test.to_owned(),
        say: None,
        pass: true,
        file: "pump.arcl".to_owned(),
        line: 10,
        rests: Vec::new(),
        tried: None,
    }
}

#[test]
fn spec_contract_detects_unbound_and_unchecked_seals() {
    let spec = "arc 0.2.0\nexport seal rated_power = 11 kW\nexport seal max_bore = 80 mm\nexport seal shaft_d = 40 mm\n";
    let root = node(
        "winch",
        "winch",
        "winch",
        vec![
            fact("rated_power", kw(11.0), "11 kW", "winch.arcl", 2),
            fact("max_bore", mm(80.0), "80 mm", "winch.arcl", 3),
        ],
        Vec::new(),
    );
    let design = make_design(
        root,
        vec![make_check("winch", "power_ok", "rated_power >= 10 kW")],
    );
    let report = verify_spec_source(&design, "spec.arcl", spec).unwrap();
    assert!(!report.passed());
    assert_eq!(report.bound_names, vec!["rated_power", "max_bore"]);
    assert_eq!(report.checked_names, vec!["rated_power"]);
    assert_eq!(report.unbound, vec!["shaft_d"]);
    assert_eq!(report.unchecked, vec!["max_bore", "shaft_d"]);
}

#[test]
fn spec_contract_passes_when_all_seals_bound_and_checked() {
    let spec = "arc 0.2.0\nexport seal center_d = 120 mm\nexport seal wall_t = 12 mm\n";
    let root = node(
        "housing",
        "housing",
        "housing",
        vec![
            fact("center_d", mm(120.0), "center_d", "a.arcl", 2),
            fact("thick", mm(12.0), "wall_t", "a.arcl", 3),
        ],
        Vec::new(),
    );
    let design = make_design(
        root,
        vec![
            make_check("housing", "cd_ok", "center_d == 120 mm"),
            make_check("housing", "wall_ok", "thick >= 10 mm"),
        ],
    );
    let report = verify_spec_source(&design, "spec.arcl", spec).unwrap();
    assert!(report.passed());
    assert!(report.unbound.is_empty());
    assert!(report.unchecked.is_empty());
}

#[test]
fn conservation_catches_power_growth_ratio_and_torque_errors() {
    let table = Value::Record(vec![(
        "rows".to_owned(),
        Value::List(vec![
            Value::List(vec![
                Value::Text("Stage".to_owned()),
                Value::Text("Motor".to_owned()),
                Value::Text("Drum".to_owned()),
            ]),
            Value::List(vec![
                Value::Text("Power".to_owned()),
                Value::Text("11 kW".to_owned()),
                Value::Text("11.05 kW".to_owned()),
            ]),
            Value::List(vec![
                Value::Text("Speed".to_owned()),
                Value::Text("1500 rpm".to_owned()),
                Value::Text("600 rpm".to_owned()),
            ]),
            Value::List(vec![
                Value::Text("Torque".to_owned()),
                Value::Text("70.0 Nm".to_owned()),
                Value::Text("250.0 Nm".to_owned()),
            ]),
            Value::List(vec![
                Value::Text("Ratio".to_owned()),
                Value::Text("1".to_owned()),
                Value::Text("4.0".to_owned()),
            ]),
        ]),
    )]);
    let root = node(
        "hoist",
        "hoist",
        "hoist",
        vec![fact(
            "cad",
            Value::Record(vec![("tables".to_owned(), table)]),
            "{}",
            "hoist.arcl",
            2,
        )],
        Vec::new(),
    );
    let report = check_conservation(&make_design(root, Vec::new()));
    assert!(!report.passed());
    assert_eq!(report.tables_checked, 1);
    let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
    assert!(
        messages.iter().any(|m| m.contains("power increases")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("speed-ratio mismatch")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("T = P / omega")),
        "{messages:?}"
    );
}

#[test]
fn conservation_accepts_valid_staged_drive() {
    let stages = Value::List(vec![
        Value::Record(vec![
            ("name".to_owned(), Value::Text("input".to_owned())),
            ("power".to_owned(), kw(11.0)),
            ("speed".to_owned(), rpm(1460.0)),
            ("torque".to_owned(), nm(71.95)),
        ]),
        Value::Record(vec![
            ("name".to_owned(), Value::Text("output".to_owned())),
            ("power".to_owned(), kw(10.34)),
            ("speed".to_owned(), rpm(365.0)),
            ("torque".to_owned(), nm(270.5)),
            ("ratio".to_owned(), plain_num(4.0)),
        ]),
    ]);
    let root = node(
        "pump_drive",
        "pump_drive",
        "pump_drive",
        vec![fact(
            "cad",
            Value::Record(vec![("shafts".to_owned(), stages)]),
            "{}",
            "pump.arcl",
            2,
        )],
        Vec::new(),
    );
    let report = check_conservation(&make_design(root, Vec::new()));
    assert!(report.passed(), "{:?}", report.findings);
}

#[test]
fn axial_stop_gap_emits_machine_fix_for_spacer() {
    let src = "part shaft {\n  seat_len = 64 mm\n  stack_len = 60 mm\n}\n";
    let spacer = node(
        "spacer_1",
        "shaft.spacer_1",
        "spacer",
        Vec::new(),
        Vec::new(),
    );
    let root = node(
        "shaft",
        "shaft",
        "shaft",
        vec![
            fact("seat_len", mm(64.0), "64 mm", "shaft.arcl", 2),
            fact("stack_len", mm(60.0), "60 mm", "shaft.arcl", 3),
        ],
        vec![spacer],
    );
    let findings = check_axial_stop_gaps_with_sources(
        &make_design(root, Vec::new()),
        &[("shaft.arcl".to_owned(), src.to_owned())],
    );
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].kind, ContractKind::AxialStopGap);
    let fix = findings[0].machine_fix.as_ref().unwrap();
    assert!(fix.title.contains("adjust spacer"), "{}", fix.title);
    assert!(fix.replacement.contains("64.00 mm"), "{}", fix.replacement);
    assert!(fix.end > fix.start);

    let shift_fix = axial_stop_gap_to_machine_fix(
        &super::assembly::AxialStopGap {
            node: "shaft".to_owned(),
            seat_name: "seat_len".to_owned(),
            seat_len_mm: 64.0,
            stack_len_mm: 60.0,
            gap_mm: 4.0,
            target_node: None,
            file: "shaft.arcl".to_owned(),
            line: 2,
        },
        Some(src),
    );
    assert!(shift_fix.title.contains("shift axial stop"));
}

#[test]
fn hub_clamp_detects_short_hub() {
    let bad = node(
        "pulley_mount",
        "pulley_mount",
        "mount",
        vec![
            fact("hub_len", mm(38.0), "38 mm", "a.arcl", 1),
            fact("seat_len", mm(40.0), "40 mm", "a.arcl", 2),
        ],
        Vec::new(),
    );
    let good = node(
        "flywheel_mount",
        "flywheel_mount",
        "mount",
        vec![
            fact("hub_len", mm(42.0), "42 mm", "a.arcl", 3),
            fact("seat_len", mm(40.0), "40 mm", "a.arcl", 4),
        ],
        Vec::new(),
    );
    assert_eq!(check_hub_clamp(&make_design(bad, Vec::new())).len(), 1);
    assert!(check_hub_clamp(&make_design(good, Vec::new())).is_empty());
}

#[test]
fn disassembly_opening_catches_trapped_rotor() {
    let way = node(
        "way",
        "asm.way",
        "way_in",
        vec![
            fact("widest", mm(125.0), "125 mm", "a.arcl", 1),
            fact("bore", mm(110.0), "110 mm", "a.arcl", 2),
            fact("split", Value::Flag(false), "false", "a.arcl", 3),
        ],
        Vec::new(),
    );
    let root = node("asm", "asm", "asm", Vec::new(), vec![way]);
    let findings = check_disassembly_openings(&make_design(root, Vec::new()));
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].kind, ContractKind::DisassemblyOpening);
}

#[test]
fn split_line_requires_two_pins_and_clear_bolt_plane() {
    let one_pin = node(
        "dowel_a",
        "housing.dowel_a",
        "dowel",
        Vec::new(),
        Vec::new(),
    );
    let bad = node(
        "housing",
        "housing",
        "housing",
        vec![
            fact("split", Value::Flag(true), "true", "a.arcl", 1),
            fact("split_z", mm(50.0), "50 mm", "a.arcl", 2),
            fact("cover_bolt_z", mm(52.0), "52 mm", "a.arcl", 3),
            fact("bolt_d", mm(10.0), "10 mm", "a.arcl", 4),
        ],
        vec![one_pin],
    );
    let findings = check_split_line(&make_design(bad, Vec::new()));
    assert_eq!(findings.len(), 2, "{findings:?}");

    let mut pin_a = node(
        "dowel_a",
        "housing.dowel_a",
        "dowel",
        Vec::new(),
        Vec::new(),
    );
    pin_a.poses = vec![Pose::default(), Pose::default()];
    let good = node(
        "housing",
        "housing",
        "housing",
        vec![
            fact("split", Value::Flag(true), "true", "a.arcl", 1),
            fact("split_z", mm(50.0), "50 mm", "a.arcl", 2),
            fact("cover_bolt_z", mm(80.0), "80 mm", "a.arcl", 3),
            fact("bolt_d", mm(10.0), "10 mm", "a.arcl", 4),
        ],
        vec![pin_a],
    );
    assert!(check_split_line(&make_design(good, Vec::new())).is_empty());
}

#[test]
fn wet_housing_checks_seal_and_low_drain() {
    let mut shaft = node(
        "drive_shaft",
        "box.drive_shaft",
        "shaft",
        Vec::new(),
        Vec::new(),
    );
    shaft.frame = Some(WorldFrame::from_pose(&Pose::shift(V3::new(
        0.0, 0.0, 100.0,
    ))));
    let mut high_drain = node(
        "drain_plug",
        "box.drain_plug",
        "oil_plug",
        Vec::new(),
        Vec::new(),
    );
    high_drain.frame = Some(WorldFrame::from_pose(&Pose::shift(V3::new(0.0, 0.0, 80.0))));
    let mut base = node(
        "base_floor",
        "box.base_floor",
        "block",
        Vec::new(),
        Vec::new(),
    );
    base.frame = Some(WorldFrame::from_pose(&Pose::shift(V3::new(0.0, 0.0, 0.0))));

    let bad = node(
        "box",
        "box",
        "housing",
        vec![fact(
            "cad",
            Value::Record(vec![("medium".to_owned(), Value::Text("oil".to_owned()))]),
            "{}",
            "a.arcl",
            1,
        )],
        vec![shaft, high_drain, base],
    );
    let findings = check_wet_enclosure(&make_design(bad, Vec::new()));
    assert_eq!(findings.len(), 2, "{findings:?}");

    let grease = node(
        "box",
        "box",
        "housing",
        vec![fact(
            "cad",
            Value::Record(vec![(
                "medium".to_owned(),
                Value::Text("grease".to_owned()),
            )]),
            "{}",
            "a.arcl",
            1,
        )],
        Vec::new(),
    );
    assert!(check_wet_enclosure(&make_design(grease, Vec::new())).is_empty());
}

#[test]
fn heavy_assembly_requires_lifting_point_or_check() {
    let bad = node(
        "crane_drum",
        "crane_drum",
        "crane_drum",
        vec![fact("mass", kg(42.0), "42 kg", "a.arcl", 1)],
        Vec::new(),
    );
    assert_eq!(check_lifting_points(&make_design(bad, Vec::new())).len(), 1);

    let lug = node(
        "lifting_lug",
        "crane_drum.lifting_lug",
        "lug",
        Vec::new(),
        Vec::new(),
    );
    let good = node(
        "crane_drum",
        "crane_drum",
        "crane_drum",
        vec![fact("mass", kg(42.0), "42 kg", "a.arcl", 1)],
        vec![lug],
    );
    assert!(check_lifting_points(&make_design(good, Vec::new())).is_empty());
}

#[test]
fn missing_balloon_fixes_emit_actionable_view_and_anchor() {
    let findings = missing_balloon_fixes(
        &[3, 7],
        &[(3, "spacer".to_owned())],
        "section",
        [120.0, 80.0],
        "asm.arcl",
    );
    assert_eq!(findings.len(), 2);
    let first = findings[0].machine_fix.as_ref().unwrap();
    assert!(first.replacement.contains("item = 3"));
    assert!(first.replacement.contains("section"));
    assert!(findings[0].message.contains("spacer"));

    let bare = balloon_fix_from_report(&[5], "asm.arcl", "front", [10.0, 20.0]);
    assert_eq!(bare.len(), 1);
    assert!(bare[0].message.contains("item_5"));
}

#[test]
fn joint_visibility_and_uncut_hardware_checks() {
    let bolt = node("hex_bolt", "asm.hex_bolt", "bolt", Vec::new(), Vec::new());
    let mut shaft_ok = node(
        "main_shaft",
        "asm.main_shaft",
        "shaft",
        Vec::new(),
        Vec::new(),
    );
    shaft_ok.facts.push(fact(
        "cad",
        Value::Record(vec![("whole".to_owned(), Value::Flag(true))]),
        "{}",
        "a.arcl",
        1,
    ));
    let root = node(
        "asm",
        "asm",
        "asm",
        vec![fact(
            "cad",
            Value::Record(vec![(
                "open".to_owned(),
                Value::List(vec![Value::Record(vec![(
                    "exclude".to_owned(),
                    Value::List(vec![Value::Text("hex_bolt".to_owned())]),
                )])]),
            )]),
            "{}",
            "a.arcl",
            2,
        )],
        vec![bolt, shaft_ok],
    );
    let design = make_design(root, Vec::new());
    let vis = check_joint_visibility(&design);
    assert_eq!(vis.len(), 1);
    assert_eq!(vis[0].kind, ContractKind::JointVisibility);

    let hw = check_uncut_hardware(&design);
    assert_eq!(hw.len(), 1);
    assert_eq!(hw[0].part, "asm.hex_bolt");
}

#[test]
fn conservation_parses_watt_milliwatt_and_knm_separators() {
    let p_w = super::conservation::parse_power_w(&plain_num(500.0), "power_w").unwrap();
    assert!((p_w - 500.0).abs() < 1e-9, "p_w={p_w}");

    let p_mw =
        super::conservation::parse_power_w(&Value::Text("500 mW".to_owned()), "power").unwrap();
    assert!((p_mw - 0.5).abs() < 1e-9, "p_mw={p_mw}");

    let p_big_mw =
        super::conservation::parse_power_w(&Value::Text("2 MW".to_owned()), "power").unwrap();
    assert!((p_big_mw - 2e6).abs() < 1e-3, "p_big_mw={p_big_mw}");

    let t_knm =
        super::conservation::parse_torque_nm(&Value::Text("10 kN·m".to_owned()), "torque").unwrap();
    assert!((t_knm - 10_000.0).abs() < 1e-6, "t_knm={t_knm}");

    let t_knm_dash =
        super::conservation::parse_torque_nm(&Value::Text("10 kN-m".to_owned()), "torque").unwrap();
    assert!(
        (t_knm_dash - 10_000.0).abs() < 1e-6,
        "t_knm_dash={t_knm_dash}"
    );

    let s2 = node(
        "motor",
        "asm.motor",
        "motor",
        vec![
            fact(
                "power",
                Value::Text("500 mW".to_owned()),
                "\"500 mW\"",
                "a.arcl",
                1,
            ),
            fact(
                "speed",
                plain_num(60.0 / std::f64::consts::TAU * 10.0),
                "10 rad/s",
                "a.arcl",
                2,
            ),
            fact("torque", nm(0.05), "0.05 Nm", "a.arcl", 3),
        ],
        Vec::new(),
    );
    let d2 = make_design(node("asm", "asm", "asm", Vec::new(), vec![s2]), Vec::new());
    assert!(check_conservation(&d2).findings.is_empty());

    let s3 = node(
        "stage1",
        "asm.stage1",
        "stage",
        vec![
            fact("power", kw(10.0), "10 kW", "a.arcl", 1),
            fact(
                "speed",
                plain_num(60.0 / std::f64::consts::TAU),
                "1 rad/s",
                "a.arcl",
                2,
            ),
            fact(
                "torque",
                Value::Text("10 kN·m".to_owned()),
                "\"10 kN·m\"",
                "a.arcl",
                3,
            ),
        ],
        Vec::new(),
    );
    let d3 = make_design(node("asm", "asm", "asm", Vec::new(), vec![s3]), Vec::new());
    assert!(check_conservation(&d3).findings.is_empty());
}
