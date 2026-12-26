use super::{
    EnclosureLoadSpec, ThermalCoupledError, size_coupled_enclosure,
    size_coupled_enclosure_with_density,
};

fn baseline_spec() -> EnclosureLoadSpec {
    EnclosureLoadSpec {
        power_w: 35.0,
        ambient_c: 25.0,
        max_internal_c: 65.0,
        clamp_load_n: 8000.0,
        inner_l_mm: 200.0,
        inner_w_mm: 150.0,
        inner_h_mm: 80.0,
        material_k_w_mk: 167.0,
        yield_mpa: 276.0,
        target_sf: 2.0,
    }
}

#[test]
fn coupled_sizer_satisfies_both_thermal_and_structural_limits() {
    let spec = baseline_spec();
    let plan = size_coupled_enclosure(&spec).unwrap();
    assert!(plan.feasible, "{:?}", plan.notes);
    assert!(plan.junction_temp_c <= spec.max_internal_c);
    assert!(plan.safety_factor >= spec.target_sf);
    assert!(plan.wall_mm >= 1.5);
    assert!(plan.mass_kg > 0.0);
}

#[test]
fn higher_power_and_load_require_more_cooling_and_wall_mass() {
    let light = EnclosureLoadSpec {
        power_w: 5.0,
        clamp_load_n: 500.0,
        ..baseline_spec()
    };
    let heavy = EnclosureLoadSpec {
        power_w: 60.0,
        clamp_load_n: 20_000.0,
        ..baseline_spec()
    };
    let p_light = size_coupled_enclosure(&light).unwrap();
    let p_heavy = size_coupled_enclosure(&heavy).unwrap();
    assert!(p_light.feasible);
    assert!(p_heavy.feasible);
    assert!(p_heavy.wall_mm >= p_light.wall_mm);
    assert!(p_heavy.mass_kg > p_light.mass_kg);
}

#[test]
fn infeasible_thermal_budget_reports_failure_with_notes() {
    let extreme = EnclosureLoadSpec {
        power_w: 5000.0,
        ambient_c: 40.0,
        max_internal_c: 45.0,
        ..baseline_spec()
    };
    let plan = size_coupled_enclosure(&extreme).unwrap();
    assert!(!plan.feasible);
    assert!(
        plan.notes
            .iter()
            .any(|n| n.contains("thermal limit missed"))
    );
}

#[test]
fn density_override_scales_mass_and_validation_rejects_bad_inputs() {
    let spec = EnclosureLoadSpec {
        power_w: 0.0,
        clamp_load_n: 0.0,
        ..baseline_spec()
    };
    let alu = size_coupled_enclosure_with_density(&spec, 2700.0).unwrap();
    let steel = size_coupled_enclosure_with_density(&spec, 7850.0).unwrap();
    assert!(alu.feasible);
    assert!((steel.mass_kg / alu.mass_kg - 7850.0 / 2700.0).abs() < 1e-6);

    let bad = EnclosureLoadSpec {
        target_sf: 0.0,
        ..baseline_spec()
    };
    assert_eq!(
        size_coupled_enclosure(&bad),
        Err(ThermalCoupledError::NotPositive {
            field: "target_sf",
            value: 0.0
        })
    );
}
