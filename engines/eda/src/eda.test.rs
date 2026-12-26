use arc_design::{Design, Node, Quantity, Value};

use super::{
    CopperPlane, ENGINE, EdaError, EnclosureSpec, InsulationClass, IsolationSpec, MaterialGroup,
    PollutionDegree, ThermalSpec, TraceLayer, TraceSpec, check_enclosure_clearance,
    check_isolation, check_thermal, check_trace, trace_min_width_mm,
};
use arc_circuit::ecad::kicad::{BoardSpec, KeepoutBox, MountHole};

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
fn trace_ipc2152_external_and_internal_capacity() {
    let ext = TraceSpec {
        id: "pwr_ext".to_owned(),
        current_a: 2.0,
        width_mm: 1.0,
        copper_mm: 0.035,
        length_mm: Some(50.0),
        max_temp_rise_c: 20.0,
        ambient_c: Some(25.0),
        layer: TraceLayer::External,
        plane: CopperPlane::Isolated,
    };
    let rep_ext = check_trace(&ext).unwrap();
    assert!(rep_ext.pass_current);
    assert!(rep_ext.pass_temp_rise);
    assert!(rep_ext.temp_rise_c < 20.0);
    assert!(rep_ext.resistance_ohm > 0.0);
    assert!(rep_ext.voltage_drop_v > 0.0);
    assert!(rep_ext.power_loss_w > 0.0);

    let int_spec = TraceSpec {
        id: "pwr_int".to_owned(),
        layer: TraceLayer::Internal,
        ..ext
    };
    let rep_int = check_trace(&int_spec).unwrap();
    assert!(rep_int.max_current_a < rep_ext.max_current_a);
    assert!(rep_int.temp_rise_c > rep_ext.temp_rise_c);

    let plane_spec = TraceSpec {
        id: "pwr_plane".to_owned(),
        plane: CopperPlane::NearPlane,
        ..int_spec
    };
    let rep_plane = check_trace(&plane_spec).unwrap();
    assert!(rep_plane.max_current_a > rep_int.max_current_a);
}

#[test]
fn trace_min_width_roundtrips_temp_rise() {
    let width = trace_min_width_mm(
        3.0,
        0.035,
        15.0,
        TraceLayer::External,
        CopperPlane::Isolated,
    )
    .unwrap();
    let rep = check_trace(&TraceSpec {
        id: "rt".to_owned(),
        current_a: 3.0,
        width_mm: width,
        copper_mm: 0.035,
        length_mm: Some(10.0),
        max_temp_rise_c: 15.0,
        ambient_c: Some(25.0),
        layer: TraceLayer::External,
        plane: CopperPlane::Isolated,
    })
    .unwrap();
    assert!((rep.temp_rise_c - 15.0).abs() < 1e-6);
    assert!((rep.max_current_a - 3.0).abs() < 1e-6);
}

#[test]
fn trace_rejects_invalid_dimensions() {
    let bad = TraceSpec {
        id: "bad".to_owned(),
        current_a: 1.0,
        width_mm: 0.0,
        copper_mm: 0.035,
        length_mm: Some(10.0),
        max_temp_rise_c: 10.0,
        ambient_c: Some(25.0),
        layer: TraceLayer::External,
        plane: CopperPlane::Isolated,
    };
    assert!(matches!(
        check_trace(&bad),
        Err(EdaError::InvalidInput(_, _))
    ));
}

#[test]
fn isolation_iec60664_creepage_clearance_and_altitude() {
    let spec = IsolationSpec {
        id: "mains".to_owned(),
        working_vrms: 250.0,
        peak_v: Some(2500.0),
        pollution: PollutionDegree::Pd2,
        material_group: MaterialGroup::IIIA,
        insulation: InsulationClass::Basic,
        creepage_mm: 3.0,
        creepage_need_mm: None,
        clearance_mm: 2.0,
        altitude_m: 0.0,
    };
    let rep = check_isolation(&spec).unwrap();
    assert!((rep.required_creepage_mm - 2.776).abs() < 1e-3);
    assert!((rep.required_clearance_mm - 1.5).abs() < 1e-9);
    assert!((rep.altitude_factor - 1.0).abs() < 1e-9);
    assert!(rep.pass_creepage);
    assert!(rep.pass_clearance);

    let reinforced = IsolationSpec {
        insulation: InsulationClass::Reinforced,
        altitude_m: 3000.0,
        ..spec
    };
    let rep_r = check_isolation(&reinforced).unwrap();
    assert!(rep_r.altitude_factor > 1.1);
    assert!(rep_r.required_creepage_mm >= 5.0);
    assert!(!rep_r.pass_creepage);
    assert!(!rep_r.pass_clearance);
}

#[test]
fn isolation_pd1_vs_pd3_material_groups() {
    let pd1 = check_isolation(&IsolationSpec {
        id: "p1".to_owned(),
        working_vrms: 250.0,
        peak_v: None,
        pollution: PollutionDegree::Pd1,
        material_group: MaterialGroup::I,
        insulation: InsulationClass::Functional,
        creepage_mm: 1.0,
        creepage_need_mm: None,
        clearance_mm: 1.0,
        altitude_m: 0.0,
    })
    .unwrap();
    let pd3 = check_isolation(&IsolationSpec {
        id: "p3".to_owned(),
        working_vrms: 250.0,
        peak_v: None,
        pollution: PollutionDegree::Pd3,
        material_group: MaterialGroup::IIIB,
        insulation: InsulationClass::Functional,
        creepage_mm: 1.0,
        creepage_need_mm: Some(4.0),
        clearance_mm: 1.0,
        altitude_m: 0.0,
    })
    .unwrap();
    assert!(pd1.pass_creepage);
    assert!(!pd3.pass_creepage);
    assert!(pd3.required_creepage_mm > pd1.required_creepage_mm);
}

#[test]
fn isolation_past_the_table_asks_for_the_value() {
    let spec = IsolationSpec {
        id: "far".to_owned(),
        working_vrms: 230.0,
        peak_v: None,
        pollution: PollutionDegree::Pd3,
        material_group: MaterialGroup::I,
        insulation: InsulationClass::Basic,
        creepage_mm: 8.0,
        creepage_need_mm: None,
        clearance_mm: 8.0,
        altitude_m: 0.0,
    };
    let said = |spec: &IsolationSpec| check_isolation(spec).unwrap_err().to_string();
    assert!(said(&spec).contains("creepage_need_mm"));
    let clean = IsolationSpec {
        pollution: PollutionDegree::Pd2,
        ..spec
    };
    let volts = IsolationSpec {
        working_vrms: 1500.0,
        ..clean.clone()
    };
    assert!(said(&volts).contains("creepage_need_mm"));
    let high = IsolationSpec {
        altitude_m: 6000.0,
        ..clean
    };
    assert!(said(&high).contains("altitude_m"));
}

#[test]
fn thermal_dissipation_budget_passes_and_fails() {
    let ok = ThermalSpec {
        id: "ctrl".to_owned(),
        board_width_mm: 100.0,
        board_height_mm: 100.0,
        power_w: 2.0,
        copper_layers: Some(4),
        copper_mm: Some(0.035),
        ambient_c: Some(25.0),
        max_board_c: 60.0,
        convection_w_m2k: Some(10.0),
        max_flux_w_cm2: 0.05,
    };
    let rep_ok = check_thermal(&ok).unwrap();
    assert!((rep_ok.board_area_cm2 - 100.0).abs() < 1e-9);
    assert!((rep_ok.flux_w_cm2 - 0.02).abs() < 1e-9);
    assert!(rep_ok.pass_flux);
    assert!(rep_ok.pass_temp);

    let hot = ThermalSpec {
        power_w: 15.0,
        ..ok
    };
    let rep_hot = check_thermal(&hot).unwrap();
    assert!(!rep_hot.pass_flux);
    assert!(!rep_hot.pass_temp);
}

#[test]
fn enclosure_clearance_bridge_with_kicad_board_spec() {
    let board = BoardSpec {
        width_mm: 80.0,
        height_mm: 50.0,
        thickness_mm: 1.6,
        origin_mm: [0.0, 0.0],
        mount_holes: vec![MountHole {
            x_mm: 5.0,
            y_mm: 5.0,
            drill_mm: 3.2,
        }],
        keepouts: vec![KeepoutBox {
            name: "cap".to_owned(),
            min_mm: [10.0, 10.0, 1.6],
            max_mm: [20.0, 20.0, 12.0],
        }],
    };
    let enc_ok = EnclosureSpec {
        inner_min_mm: [-2.0, -2.0, -2.0],
        inner_max_mm: [82.0, 52.0, 16.0],
        min_clearance_mm: 1.5,
        keepout_clearance_mm: 1.0,
        obstacles: vec![KeepoutBox {
            name: "rib".to_owned(),
            min_mm: [25.0, 10.0, 1.6],
            max_mm: [30.0, 20.0, 10.0],
        }],
    };
    let rep_ok = check_enclosure_clearance(&board, &enc_ok).unwrap();
    assert!(rep_ok.pass_board_clearance);
    assert!(rep_ok.pass_keepout_clearance);
    assert!(rep_ok.pass_hole_edges);
    assert!((rep_ok.min_keepout_clearance_mm - 5.0).abs() < 1e-9);

    let enc_clash = EnclosureSpec {
        obstacles: vec![KeepoutBox {
            name: "rib".to_owned(),
            min_mm: [18.0, 12.0, 5.0],
            max_mm: [24.0, 18.0, 10.0],
        }],
        ..enc_ok
    };
    let rep_clash = check_enclosure_clearance(&board, &enc_clash).unwrap();
    assert!(!rep_clash.pass_keepout_clearance);
    assert!(rep_clash.min_keepout_clearance_mm < 0.0);
}

#[test]
fn engine_emits_eda_findings_from_design_node() {
    let eda_fact = rec(vec![
        (
            "traces",
            Value::List(vec![rec(vec![
                ("id", txt("vbus")),
                ("current_a", num(5.0)),
                ("width_mm", num(0.5)),
                ("copper_mm", num(0.035)),
                ("max_temp_rise_c", num(10.0)),
                ("layer", txt("external")),
            ])]),
        ),
        (
            "isolation",
            Value::List(vec![rec(vec![
                ("id", txt("hv")),
                ("working_vrms", num(250.0)),
                ("pollution", txt("pd2")),
                ("material_group", txt("iiia")),
                ("creepage_mm", num(4.0)),
                ("clearance_mm", num(2.0)),
            ])]),
        ),
        (
            "thermal",
            rec(vec![
                ("id", txt("main")),
                ("board_width_mm", num(80.0)),
                ("board_height_mm", num(60.0)),
                ("power_w", num(1.5)),
                ("max_board_c", num(70.0)),
                ("max_flux_w_cm2", num(0.1)),
            ]),
        ),
        (
            "board",
            rec(vec![
                ("width_mm", num(80.0)),
                ("height_mm", num(60.0)),
                ("thickness_mm", num(1.6)),
            ]),
        ),
        (
            "enclosure",
            rec(vec![
                (
                    "inner_min_mm",
                    Value::List(vec![num(-3.0), num(-3.0), num(-3.0)]),
                ),
                (
                    "inner_max_mm",
                    Value::List(vec![num(83.0), num(63.0), num(12.0)]),
                ),
                ("min_clearance_mm", num(2.0)),
            ]),
        ),
    ]);
    let root = Node::told("pcb", "board".to_owned(), vec![("eda", eda_fact)]);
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
    assert_eq!(ENGINE.hint, "eda");
    assert!(ENGINE.asked(&design));
    let answer = (ENGINE.check)(&design).unwrap();
    assert_eq!(answer.findings.len(), 8);
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "trace.vbus.temp_rise" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "isolation.hv.creepage" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "thermal.main.flux" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "enclosure.clearance" && f.pass)
    );
}
