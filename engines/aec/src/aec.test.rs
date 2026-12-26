use arc_design::{Design, Node, Quantity, Value};

use super::{
    DatumPoint, DeflectionCheckInput, DriftCheckInput, ENGINE, EgressInput, LateralLoadKind,
    LoadDemand, LoadStandard, MemberService, check_deflection, check_egress, check_site_datums,
    check_story_drift, evaluate_load_combinations,
};

fn num(base: f64) -> Value {
    Value::Number(Quantity {
        base,
        dims: [0; 5],
        unit: None,
        fit: None,
        worked: false,
    })
}

fn design_with(root: Node) -> Design {
    Design {
        arc: "0.1.0".to_owned(),
        file: "test.arc".to_owned(),
        root,
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    }
}

fn rec(fields: Vec<(&str, Value)>) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn approx(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "expected {a} within {tol} of {b}");
}

#[test]
fn load_combinations_asce7_governing_and_uplift() {
    let demand = LoadDemand {
        dead_kn: 100.0,
        live_kn: 80.0,
        wind_kn: 60.0,
        seismic_kn: 40.0,
    };
    let env = evaluate_load_combinations(&demand, LoadStandard::Asce7Lrfd).ok();
    assert!(env.is_some());
    if let Some(env) = env {
        assert_eq!(env.combos.len(), 5);
        assert_eq!(env.governing_label, "1.2D + 1.0L + 1.0W");
        approx(env.governing_kn, 260.0, 1e-9);
        assert_eq!(env.uplift_label, "1.4D");
        approx(env.uplift_kn, 140.0, 1e-9);
    }

    let wind_uplift = LoadDemand {
        dead_kn: 50.0,
        live_kn: 10.0,
        wind_kn: -120.0,
        seismic_kn: 0.0,
    };
    let env = evaluate_load_combinations(&wind_uplift, LoadStandard::Asce7Lrfd).ok();
    assert!(env.is_some());
    if let Some(env) = env {
        assert_eq!(env.uplift_label, "0.9D + 1.0W");
        approx(env.uplift_kn, -75.0, 1e-9);
    }
}

#[test]
fn load_combinations_eurocode0_and_non_finite() {
    let demand = LoadDemand {
        dead_kn: 100.0,
        live_kn: 100.0,
        wind_kn: 10.0,
        seismic_kn: 20.0,
    };
    let env = evaluate_load_combinations(&demand, LoadStandard::Eurocode0).ok();
    assert!(env.is_some());
    if let Some(env) = env {
        assert_eq!(env.governing_label, "1.35D + 1.5L");
        approx(env.governing_kn, 285.0, 1e-9);
    }

    let bad = LoadDemand {
        dead_kn: f64::NAN,
        live_kn: 10.0,
        wind_kn: 0.0,
        seismic_kn: 0.0,
    };
    assert!(evaluate_load_combinations(&bad, LoadStandard::Asce7Lrfd).is_err());
}

#[test]
fn load_combinations_dead_and_seismic_cases() {
    let dead_only = LoadDemand {
        dead_kn: 200.0,
        live_kn: 0.0,
        wind_kn: 0.0,
        seismic_kn: 0.0,
    };
    let env = evaluate_load_combinations(&dead_only, LoadStandard::Asce7Lrfd).ok();
    assert!(env.is_some());
    if let Some(env) = env {
        assert_eq!(env.governing_label, "1.4D");
        approx(env.governing_kn, 280.0, 1e-9);
    }

    let seismic = LoadDemand {
        dead_kn: 100.0,
        live_kn: 50.0,
        wind_kn: 20.0,
        seismic_kn: 150.0,
    };
    let env = evaluate_load_combinations(&seismic, LoadStandard::Asce7Lrfd).ok();
    assert!(env.is_some());
    if let Some(env) = env {
        assert_eq!(env.governing_label, "1.2D + 1.0L + 1.0E");
        approx(env.governing_kn, 320.0, 1e-9);
    }
}

#[test]
fn deflection_serviceability_limits() {
    let live = check_deflection(&DeflectionCheckInput {
        span_mm: 7200.0,
        deflection_mm: 18.0,
        service: MemberService::LiveFloor,
    })
    .ok();
    assert!(live.is_some());
    if let Some(res) = live {
        approx(res.limit_mm, 20.0, 1e-9);
        approx(res.actual_span_ratio, 400.0, 1e-9);
        assert!(res.pass);
    }

    let total_fail = check_deflection(&DeflectionCheckInput {
        span_mm: 4800.0,
        deflection_mm: 21.0,
        service: MemberService::TotalFloor,
    })
    .ok();
    assert!(total_fail.is_some());
    if let Some(res) = total_fail {
        approx(res.limit_mm, 20.0, 1e-9);
        assert!(!res.pass);
    }

    let roof = check_deflection(&DeflectionCheckInput {
        span_mm: 5400.0,
        deflection_mm: 30.0,
        service: MemberService::Roof,
    })
    .ok();
    assert!(roof.is_some());
    if let Some(res) = roof {
        approx(res.limit_mm, 30.0, 1e-9);
        assert!(res.pass);
    }

    assert!(
        check_deflection(&DeflectionCheckInput {
            span_mm: 0.0,
            deflection_mm: 1.0,
            service: MemberService::Roof,
        })
        .is_err()
    );
}

#[test]
fn story_drift_seismic_and_wind() {
    let seismic = check_story_drift(&DriftCheckInput {
        story: "L2".to_owned(),
        drift_mm: 60.0,
        story_height_mm: 3500.0,
        load_kind: LateralLoadKind::Seismic,
    })
    .ok();
    assert!(seismic.is_some());
    if let Some(res) = seismic {
        approx(res.limit_ratio, 0.020, 1e-9);
        assert!(res.pass);
    }

    let wind_fail = check_story_drift(&DriftCheckInput {
        story: "L8".to_owned(),
        drift_mm: 10.0,
        story_height_mm: 3500.0,
        load_kind: LateralLoadKind::Wind,
    })
    .ok();
    assert!(wind_fail.is_some());
    if let Some(res) = wind_fail {
        approx(res.limit_ratio, 0.0025, 1e-9);
        assert!(!res.pass);
    }
}

#[test]
fn occupancy_and_egress_thresholds() {
    let small = check_egress(&EgressInput {
        space: "office_a".to_owned(),
        area_m2: 490.0,
        load_factor_m2: 10.0,
        provided_exit_width_mm: 900.0,
        provided_exits: 1,
        width_per_person_mm: None,
    })
    .ok();
    assert!(small.is_some());
    if let Some(res) = small {
        assert_eq!(res.occupant_load, 49);
        assert_eq!(res.required_exits, 1);
        approx(res.required_exit_width_mm, 245.0, 1e-9);
        assert!(res.pass);
    }

    let assembly = check_egress(&EgressInput {
        space: "hall".to_owned(),
        area_m2: 100.0,
        load_factor_m2: 2.0,
        provided_exit_width_mm: 1000.0,
        provided_exits: 1,
        width_per_person_mm: None,
    })
    .ok();
    assert!(assembly.is_some());
    if let Some(res) = assembly {
        assert_eq!(res.occupant_load, 50);
        assert_eq!(res.required_exits, 2);
        assert!(res.width_pass);
        assert!(!res.exits_pass);
        assert!(!res.pass);
    }

    let hall_round = check_egress(&EgressInput {
        space: "atrium".to_owned(),
        area_m2: 101.0,
        load_factor_m2: 2.0,
        provided_exit_width_mm: 250.0,
        provided_exits: 2,
        width_per_person_mm: Some(5.0),
    })
    .ok();
    assert!(hall_round.is_some());
    if let Some(res) = hall_round {
        assert_eq!(res.occupant_load, 51);
        assert!(!res.width_pass);
        assert!(res.exits_pass);
    }
}

#[test]
fn site_datum_consistency_detects_mismatches() {
    let points = vec![
        DatumPoint {
            name: "L0".to_owned(),
            declared_elevation_m: 0.0,
            datum_offset_m: 100.0,
            surveyed_elevation_m: Some(0.002),
        },
        DatumPoint {
            name: "L1".to_owned(),
            declared_elevation_m: 4.0,
            datum_offset_m: 100.05,
            surveyed_elevation_m: Some(4.0),
        },
    ];
    let audit = check_site_datums(100.0, 0.01, &points).ok();
    assert!(audit.is_some());
    if let Some(res) = audit {
        assert!(!res.pass);
        assert_eq!(res.mismatches.len(), 2);
        approx(res.max_deviation_m, 0.05, 1e-9);
    }
}

#[test]
fn engine_checks_design_node_facts() {
    let aec_fact = rec(vec![
        (
            "loads",
            rec(vec![
                ("dead_kn", num(100.0)),
                ("live_kn", num(100.0)),
                ("wind_kn", num(0.0)),
                ("seismic_kn", num(0.0)),
                ("capacity_kn", num(250.0)),
            ]),
        ),
        (
            "deflections",
            Value::List(vec![rec(vec![
                ("id", Value::Text("b1".to_owned())),
                ("span_m", num(7.2)),
                ("deflection_m", num(0.015)),
                ("service", Value::Text("live_floor".to_owned())),
            ])]),
        ),
        (
            "drifts",
            Value::List(vec![rec(vec![
                ("story", Value::Text("L1".to_owned())),
                ("drift_m", num(0.04)),
                ("story_height_m", num(3.5)),
                ("load_kind", Value::Text("seismic".to_owned())),
            ])]),
        ),
        (
            "egress",
            Value::List(vec![rec(vec![
                ("space", Value::Text("lobby".to_owned())),
                ("area_m2", num(200.0)),
                ("load_factor_m2", num(2.0)),
                ("provided_exit_width_m", num(1.8)),
                ("provided_exits", num(2.0)),
            ])]),
        ),
        (
            "datums",
            rec(vec![
                ("reference_datum_m", num(50.0)),
                ("tolerance_m", num(0.005)),
                (
                    "points",
                    Value::List(vec![rec(vec![
                        ("name", Value::Text("bm1".to_owned())),
                        ("declared_elevation_m", num(0.0)),
                        ("datum_offset_m", num(50.001)),
                        ("surveyed_elevation_m", num(0.002)),
                    ])]),
                ),
            ]),
        ),
    ]);
    let root = Node::told("building", "tower".to_owned(), vec![("aec", aec_fact)]);
    let design = design_with(root);
    assert_eq!(ENGINE.hint, "aec");
    assert!(ENGINE.asked(&design));
    let answer = (ENGINE.check)(&design).ok();
    assert!(answer.is_some());
    if let Some(ans) = answer {
        assert_eq!(ans.findings.len(), 6);
        assert!(!ans.pass());
        let failed: Vec<&str> = ans
            .findings
            .iter()
            .filter(|f| !f.pass)
            .map(|f| f.check.as_str())
            .collect();
        assert_eq!(failed, vec!["load_envelope"]);
    }
}
