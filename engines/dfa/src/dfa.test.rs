use arc_design::{Design, Node, Quantity, Value};

use super::{
    AssemblyOperation, AssemblySpec, DfaError, ENGINE, InsertionAxis, KeyingState, PartRole,
    PartSymmetry, ToolAccessSpec, audit_poka_yoke, check_tool_access, evaluate_assembly,
};

fn num(v: f64) -> Value {
    Value::Number(Quantity::plain(v))
}

fn txt(s: &str) -> Value {
    Value::Text(s.to_owned())
}

fn rec(fields: Vec<(&str, Value)>) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

#[test]
fn boothroyd_dewhurst_efficiency_with_penalties() {
    let spec = AssemblySpec {
        min_essential_parts: 2,
        min_efficiency: 0.15,
        max_unique_tools: 2,
        max_flips: 1,
        max_fasteners: Some(4),
        tool_change_penalty_s: 2.5,
        reorient_penalty_s: 3.0,
        flip_penalty_s: 5.0,
        operations: vec![
            AssemblyOperation {
                id: "base".to_owned(),
                role: PartRole::Essential,
                count: 1,
                handling_time_s: 2.0,
                insertion_time_s: 1.5,
                symmetry: PartSymmetry::Asymmetric,
                tool: None,
                insertion_axis: InsertionAxis::PosZ,
                keying: KeyingState::Keyed,
            },
            AssemblyOperation {
                id: "cover".to_owned(),
                role: PartRole::Essential,
                count: 1,
                handling_time_s: 2.0,
                insertion_time_s: 2.5,
                symmetry: PartSymmetry::Symmetric180,
                tool: None,
                insertion_axis: InsertionAxis::PosX,
                keying: KeyingState::SymmetricOk,
            },
            AssemblyOperation {
                id: "screws".to_owned(),
                role: PartRole::Fastener,
                count: 4,
                handling_time_s: 1.5,
                insertion_time_s: 3.5,
                symmetry: PartSymmetry::Axisymmetric,
                tool: Some("hex_m4".to_owned()),
                insertion_axis: InsertionAxis::NegX,
                keying: KeyingState::SymmetricOk,
            },
        ],
    };
    let rep = evaluate_assembly(&spec).unwrap();
    assert_eq!(rep.total_parts, 6);
    assert_eq!(rep.fastener_count, 4);
    assert_eq!(rep.unique_tool_count, 1);
    assert_eq!(rep.reorientation_count, 1);
    assert_eq!(rep.flip_count, 1);
    assert!((rep.base_time_s - 28.0).abs() < 1e-9);
    assert!((rep.tool_penalty_s - 0.0).abs() < 1e-9);
    assert!((rep.orientation_penalty_s - 8.0).abs() < 1e-9);
    assert!((rep.total_assembly_time_s - 36.0).abs() < 1e-9);
    let expected_eff = 6.0 / 36.0;
    assert!((rep.efficiency - expected_eff).abs() < 1e-9);
    assert!(rep.efficiency_status.is_pass());
    assert!(rep.unique_tools_status.is_pass());
    assert!(rep.flips_status.is_pass());
    assert!(rep.fasteners_status.is_pass());
    assert!(rep.poka_yoke.pass);
}

#[test]
fn unique_tool_penalty_and_poka_yoke_audit() {
    let ops = vec![
        AssemblyOperation {
            id: "plate".to_owned(),
            role: PartRole::Essential,
            count: 1,
            handling_time_s: 2.0,
            insertion_time_s: 2.0,
            symmetry: PartSymmetry::Asymmetric,
            tool: Some("driver_a".to_owned()),
            insertion_axis: InsertionAxis::PosZ,
            keying: KeyingState::UnkeyedAsymmetric,
        },
        AssemblyOperation {
            id: "clip".to_owned(),
            role: PartRole::Fastener,
            count: 2,
            handling_time_s: 1.5,
            insertion_time_s: 2.0,
            symmetry: PartSymmetry::Asymmetric,
            tool: Some("driver_b".to_owned()),
            insertion_axis: InsertionAxis::PosZ,
            keying: KeyingState::Keyed,
        },
    ];
    let audit = audit_poka_yoke(&ops);
    assert!(!audit.pass);
    assert_eq!(audit.unkeyed_parts, vec!["plate".to_owned()]);

    let rep = evaluate_assembly(&AssemblySpec {
        min_essential_parts: 1,
        min_efficiency: 0.2,
        max_unique_tools: 1,
        max_flips: 0,
        max_fasteners: Some(1),
        tool_change_penalty_s: 2.5,
        reorient_penalty_s: 3.0,
        flip_penalty_s: 5.0,
        operations: ops,
    })
    .unwrap();
    assert_eq!(rep.unique_tool_count, 2);
    assert!((rep.tool_penalty_s - 2.5).abs() < 1e-9);
    assert!(!rep.unique_tools_status.is_pass());
    assert!(!rep.fasteners_status.is_pass());
}

#[test]
fn evaluate_rejects_excess_essential_parts() {
    let spec = AssemblySpec {
        min_essential_parts: 5,
        min_efficiency: 0.2,
        max_unique_tools: 2,
        max_flips: 1,
        max_fasteners: None,
        tool_change_penalty_s: 2.5,
        reorient_penalty_s: 3.0,
        flip_penalty_s: 5.0,
        operations: vec![AssemblyOperation {
            id: "one".to_owned(),
            role: PartRole::Essential,
            count: 1,
            handling_time_s: 2.0,
            insertion_time_s: 1.0,
            symmetry: PartSymmetry::Axisymmetric,
            tool: None,
            insertion_axis: InsertionAxis::PosZ,
            keying: KeyingState::SymmetricOk,
        }],
    };
    assert!(matches!(
        evaluate_assembly(&spec),
        Err(DfaError::InvalidInput(_, _))
    ));
}

#[test]
fn tool_access_clearance_cone_check() {
    let flat = check_tool_access(&ToolAccessSpec {
        id: "m4_socket".to_owned(),
        tool_dia_mm: 10.0,
        access_dia_mm: 14.0,
        radial_margin_mm: 2.0,
        tool_length_mm: Some(40.0),
        reach_depth_mm: 25.0,
        cone_half_angle_deg: 0.0,
    })
    .unwrap();
    assert!((flat.required_dia_mm - 14.0).abs() < 1e-9);
    assert!((flat.cone_entry_dia_mm - 14.0).abs() < 1e-9);
    assert!(flat.pass_clearance);
    assert!(flat.pass_reach);

    let angled = check_tool_access(&ToolAccessSpec {
        id: "deep_cone".to_owned(),
        tool_dia_mm: 10.0,
        access_dia_mm: 16.0,
        radial_margin_mm: 2.0,
        tool_length_mm: Some(20.0),
        reach_depth_mm: 30.0,
        cone_half_angle_deg: 10.0,
    })
    .unwrap();
    assert!(angled.cone_entry_dia_mm > 24.0);
    assert!(!angled.pass_clearance);
    assert!(!angled.pass_reach);
}

#[test]
fn engine_emits_dfa_findings() {
    let dfa_fact = rec(vec![
        ("min_essential_parts", num(1.0)),
        ("min_efficiency", num(0.25)),
        ("max_unique_tools", num(1.0)),
        ("max_flips", num(0.0)),
        (
            "operations",
            Value::List(vec![
                rec(vec![
                    ("id", txt("frame")),
                    ("role", txt("essential")),
                    ("count", num(1.0)),
                    ("handling_time_s", num(1.5)),
                    ("insertion_time_s", num(1.5)),
                    ("symmetry", txt("asymmetric")),
                    ("keying", txt("keyed")),
                    ("insertion_axis", txt("pos_z")),
                ]),
                rec(vec![
                    ("id", txt("fastener_a")),
                    ("role", txt("fastener")),
                    ("count", num(2.0)),
                    ("handling_time_s", num(1.0)),
                    ("insertion_time_s", num(2.0)),
                    ("symmetry", txt("axisymmetric")),
                    ("tool", txt("t1")),
                    ("insertion_axis", txt("neg_z")),
                ]),
            ]),
        ),
        (
            "tool_access",
            Value::List(vec![rec(vec![
                ("id", txt("port")),
                ("tool_dia_mm", num(8.0)),
                ("access_dia_mm", num(12.0)),
                ("radial_margin_mm", num(1.5)),
            ])]),
        ),
    ]);
    let root = Node::told("asm", "unit".to_owned(), vec![("dfa", dfa_fact)]);
    let design = Design {
        arc: "0.1.0".to_owned(),
        file: "test.arcl".to_owned(),
        root,
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    };
    assert_eq!(ENGINE.hint, "dfa");
    let answer = (ENGINE.check)(&design).unwrap();
    assert_eq!(answer.findings.len(), 5);
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "dfa.flips" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "dfa.poka_yoke" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "tool_access.port.clearance" && f.pass)
    );
}
