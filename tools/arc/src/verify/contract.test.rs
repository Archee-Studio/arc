use super::{
    BoltCircle, Contract, CostDelta, EcoClassification, EnvelopeMm, InterfaceContract,
    InterfaceViolation, MassBudgetKg, evaluate_eco_contract,
};

fn base_interface() -> InterfaceContract {
    InterfaceContract {
        revision: Some("A".to_owned()),
        bbox_mm: Some(EnvelopeMm {
            min: [0.0, 0.0, 0.0],
            max: [120.0, 80.0, 45.0],
        }),
        mounting: vec![BoltCircle {
            name: "base_flange".to_owned(),
            center_mm: [60.0, 40.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            pcd_mm: 70.0,
            hole_count: 4,
            hole_diameter_mm: 9.0,
            phase_deg: 0.0,
            fixtures: vec!["skid_plate".to_owned(), "jig_01".to_owned()],
        }],
        mass: Some(MassBudgetKg {
            mass_kg: 4.2,
            max_kg: Some(4.5),
            min_kg: Some(3.5),
        }),
        cost: Some(CostDelta {
            unit_cost_usd: Some(120.0),
            tooling_cost_usd: Some(500.0),
        }),
        internal_hash: Some("aaa111".to_owned()),
    }
}

#[test]
fn g97_internal_only_change_is_interchangeable() {
    let prev = base_interface();
    let mut next = prev.clone();
    next.revision = Some("B".to_owned());
    next.internal_hash = Some("bbb222".to_owned());
    next.bbox_mm = Some(EnvelopeMm {
        min: [0.0, 0.0, 0.0],
        max: [118.0, 80.0, 45.0],
    });
    next.mass = Some(MassBudgetKg {
        mass_kg: 4.0,
        max_kg: Some(4.5),
        min_kg: Some(3.5),
    });
    next.cost = Some(CostDelta {
        unit_cost_usd: Some(112.0),
        tooling_cost_usd: Some(500.0),
    });

    let eval = evaluate_eco_contract(&prev, &next, 0.05);
    assert_eq!(eval.classification, EcoClassification::Interchangeable);
    assert!(eval.form_fit_function);
    assert!(eval.internal_changed);
    assert!(eval.revision_bumped);
    assert_eq!(eval.prev_revision.as_deref(), Some("A"));
    assert_eq!(eval.next_revision.as_deref(), Some("B"));
    assert!(eval.violations.is_empty());
    assert!(eval.affected_fixtures.is_empty());
    let Some(mass_delta) = eval.mass_delta_kg else {
        unreachable!("expected mass delta");
    };
    assert!((mass_delta + 0.2).abs() < 1e-9);
    let Some(unit_delta) = eval.unit_cost_delta_usd else {
        unreachable!("expected unit cost delta");
    };
    assert!((unit_delta + 8.0).abs() < 1e-9);
    let Some(tooling_delta) = eval.tooling_cost_delta_usd else {
        unreachable!("expected tooling cost delta");
    };
    assert!(tooling_delta.abs() < 1e-9);
}

#[test]
fn g97_half_mm_mounting_hole_shift_is_breaking_with_exact_delta() {
    let prev = base_interface();
    let mut next = prev.clone();
    next.revision = Some("B".to_owned());
    let Some(bc) = next.mounting.first_mut() else {
        unreachable!("missing bolt circle");
    };
    let [cx, cy, cz] = bc.center_mm;
    bc.center_mm = [cx + 0.5, cy, cz];

    let eval = evaluate_eco_contract(&prev, &next, 0.05);
    assert_eq!(eval.classification, EcoClassification::Breaking);
    assert!(!eval.form_fit_function);
    assert_eq!(eval.affected_fixtures, vec!["jig_01", "skid_plate"]);
    assert_eq!(eval.violations.len(), 1);
    assert!(matches!(
        eval.violations.first(),
        Some(InterfaceViolation::MountingShifted {
            name,
            axis,
            prev_mm,
            next_mm,
            delta_mm,
            tolerance_mm,
            fixtures,
        }) if name == "base_flange"
            && axis == "x"
            && (*prev_mm - 60.0).abs() < 1e-9
            && (*next_mm - 60.5).abs() < 1e-9
            && (*delta_mm - 0.5).abs() < 1e-9
            && (*tolerance_mm - 0.05).abs() < 1e-9
            && fixtures == &vec!["skid_plate".to_owned(), "jig_01".to_owned()]
    ));
}

#[test]
fn g97_envelope_breach_is_breaking_with_exact_delta() {
    let prev = base_interface();
    let mut next = prev.clone();
    next.bbox_mm = Some(EnvelopeMm {
        min: [-0.4, 0.0, 0.0],
        max: [120.0, 80.5, 45.0],
    });

    let eval = evaluate_eco_contract(&prev, &next, 0.05);
    assert_eq!(eval.classification, EcoClassification::Breaking);
    assert!(!eval.form_fit_function);
    assert_eq!(eval.violations.len(), 2);
    assert!(eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::EnvelopeExceeded { axis, side, delta_mm, .. }
            if axis == "x" && side == "min" && (*delta_mm + 0.4).abs() < 1e-9
    )));
    assert!(eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::EnvelopeExceeded { axis, side, delta_mm, .. }
            if axis == "y" && side == "max" && (*delta_mm - 0.5).abs() < 1e-9
    )));
}

#[test]
fn g97_diagonal_shift_and_bolt_pattern_changes_and_symmetry() {
    let prev = base_interface();

    let mut symmetric = prev.clone();
    if let Some(bc) = symmetric.mounting.first_mut() {
        bc.phase_deg = 90.0;
    }
    let sym_eval = evaluate_eco_contract(&prev, &symmetric, 0.05);
    assert_eq!(sym_eval.classification, EcoClassification::Interchangeable);

    let mut diag = prev.clone();
    if let Some(bc) = diag.mounting.first_mut() {
        let [cx, cy, cz] = bc.center_mm;
        bc.center_mm = [cx + 0.35, cy + 0.35, cz];
    }
    let diag_eval = evaluate_eco_contract(&prev, &diag, 0.4);
    assert_eq!(diag_eval.classification, EcoClassification::Breaking);
    assert!(matches!(
        diag_eval.violations.first(),
        Some(InterfaceViolation::MountingShifted { axis, delta_mm, .. })
            if axis == "xyz" && (*delta_mm - (0.35_f64.hypot(0.35))).abs() < 1e-9
    ));

    let mut mutated = prev.clone();
    if let Some(bc) = mutated.mounting.first_mut() {
        bc.pcd_mm = 72.0;
        bc.hole_count = 6;
        bc.hole_diameter_mm = 10.5;
        bc.axis = [0.1, 0.0, 1.0];
    }
    mutated.mass = Some(MassBudgetKg {
        mass_kg: 5.0,
        max_kg: Some(6.0),
        min_kg: Some(3.5),
    });
    let mut_eval = evaluate_eco_contract(&prev, &mutated, 0.05);
    assert_eq!(mut_eval.classification, EcoClassification::Breaking);
    assert!(mut_eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::MountingPcdChanged { delta_mm, .. } if (*delta_mm - 2.0).abs() < 1e-9
    )));
    assert!(mut_eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::MountingHoleCountChanged {
            prev: 4,
            next: 6,
            ..
        }
    )));
    assert!(mut_eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::MountingHoleDiameterChanged { delta_mm, .. }
            if (*delta_mm - 1.5).abs() < 1e-9
    )));
    assert!(mut_eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::MountingAxisChanged { angle_deg, .. } if *angle_deg > 5.0
    )));
    assert!(mut_eval.violations.iter().any(|v| matches!(
        v,
        InterfaceViolation::MassBudgetExceeded { next_kg, limit_kg, .. }
            if (*next_kg - 5.0).abs() < 1e-9 && (*limit_kg - 4.5).abs() < 1e-9
    )));
}

#[test]
fn g97_contract_json_accepts_legacy_and_interface_schemas() {
    let legacy = r#"{"version":1,"datums":[{"name":"A","part":"p"}]}"#;
    let parsed_legacy: Result<Contract, _> = serde_json::from_str(legacy);
    assert!(parsed_legacy.is_ok());

    let modern = r#"{
        "version": 1,
        "revision": "B",
        "interface": {
            "revision": "B",
            "bbox_mm": { "min": [0, 0, 0], "max": [100, 80, 40] },
            "mounting": [{
                "name": "foot",
                "center_mm": [50, 40, 0],
                "pcd_mm": 60,
                "hole_count": 4,
                "hole_diameter_mm": 8.5,
                "fixtures": ["base_rail"]
            }],
            "mass": { "mass_kg": 2.0, "max_kg": 2.5 },
            "cost": { "unit_cost_usd": 45.0, "tooling_cost_usd": 200.0 },
            "internal_hash": "deadbeef"
        }
    }"#;
    let parsed_modern: Result<Contract, _> = serde_json::from_str(modern);
    let Ok(contract) = parsed_modern else {
        unreachable!("modern contract should parse");
    };
    assert_eq!(contract.revision.as_deref(), Some("B"));
    let Some(iface) = contract.interface.as_ref() else {
        unreachable!("expected interface contract");
    };
    let mut problems = Vec::new();
    super::eco::validate_interface("contract.json", iface, &mut problems);
    assert!(problems.is_empty(), "unexpected problems: {problems:?}");

    let bad = evaluate_eco_contract(iface, iface, -0.1);
    assert_eq!(bad.classification, EcoClassification::Breaking);
    assert!(matches!(
        bad.violations.first(),
        Some(InterfaceViolation::InvalidInput { field, .. }) if field == "tolerance_mm"
    ));
}
