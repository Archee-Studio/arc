use core::f64::consts::PI;

use super::{
    CupOrientation, CurvePoint, EvacuationInput, FlowRegime, GasProcess, Iso6358Input,
    LeakTestInput, STD_ATM_PA, STD_GRAVITY_M_S2, SizingStatus, SuctionCupSpec, SuctionLoad,
    VenturiSpec, evacuation_time, iso6358_flow, leak_test_check, orifice_sonic_conductance,
    size_suction_cups,
};

fn approx_eq(a: f64, b: f64, rel_tol: f64) -> bool {
    let scale = a.abs().max(b.abs()).max(1.0);
    (a - b).abs() <= rel_tol * scale
}

#[test]
fn suction_horizontal_static_analytical() {
    let spec = SuctionCupSpec {
        cup_count: 4,
        effective_diameter_m: 0.04,
        vacuum_pa: 60_000.0,
        friction_mu: 0.5,
        safety_factor: 2.0,
    };
    let load = SuctionLoad {
        mass_kg: 10.0,
        accel_x_m_s2: 0.0,
        accel_y_m_s2: 0.0,
        accel_z_m_s2: 0.0,
        gravity_m_s2: STD_GRAVITY_M_S2,
        orientation: CupOrientation::HorizontalSurface,
    };
    let res = size_suction_cups(&spec, &load);
    assert!(res.is_ok());
    if let Ok(r) = res {
        let expected_area = 4.0 * 0.25 * PI * 0.04 * 0.04;
        let expected_th = expected_area * 60_000.0;
        let expected_req = 10.0 * STD_GRAVITY_M_S2 * 2.0;
        assert!(approx_eq(r.total_area_m2, expected_area, 1e-12));
        assert!(approx_eq(r.theoretical_normal_n, expected_th, 1e-10));
        assert!(approx_eq(r.theoretical_shear_n, expected_th * 0.5, 1e-10));
        assert!(approx_eq(r.required_total_normal_n, expected_req, 1e-10));
        assert!(approx_eq(
            r.achieved_safety_factor,
            expected_th / (10.0 * STD_GRAVITY_M_S2),
            1e-10
        ));
        assert_eq!(r.status, SizingStatus::Pass);
        assert!(r.min_cup_count <= 4);
    }
}

#[test]
fn suction_horizontal_dynamic_delta_robot() {
    let spec = SuctionCupSpec {
        cup_count: 1,
        effective_diameter_m: 0.03,
        vacuum_pa: 65_000.0,
        friction_mu: 0.4,
        safety_factor: 2.0,
    };
    let load = SuctionLoad {
        mass_kg: 0.8,
        accel_x_m_s2: 15.0,
        accel_y_m_s2: 20.0,
        accel_z_m_s2: 10.0,
        gravity_m_s2: STD_GRAVITY_M_S2,
        orientation: CupOrientation::HorizontalSurface,
    };
    let res = size_suction_cups(&spec, &load);
    assert!(res.is_ok());
    if let Ok(r) = res {
        let a_xy = 25.0;
        let expected_req = 0.8 * (STD_GRAVITY_M_S2 + 10.0 + a_xy / 0.4) * 2.0;
        assert!(approx_eq(
            r.normal_demand_n,
            0.8 * (STD_GRAVITY_M_S2 + 10.0),
            1e-12
        ));
        assert!(approx_eq(r.shear_demand_n, 0.8 * a_xy, 1e-12));
        assert!(approx_eq(r.required_total_normal_n, expected_req, 1e-10));
        assert_eq!(r.status, SizingStatus::Fail);
        assert!(r.min_cup_count > 1);
    }
}

#[test]
fn suction_vertical_wall_shear_dominated() {
    let spec = SuctionCupSpec {
        cup_count: 2,
        effective_diameter_m: 0.05,
        vacuum_pa: 60_000.0,
        friction_mu: 0.5,
        safety_factor: 2.0,
    };
    let load = SuctionLoad {
        mass_kg: 5.0,
        accel_x_m_s2: 2.0,
        accel_y_m_s2: 0.0,
        accel_z_m_s2: 0.0,
        gravity_m_s2: STD_GRAVITY_M_S2,
        orientation: CupOrientation::VerticalSurface,
    };
    let res = size_suction_cups(&spec, &load);
    assert!(res.is_ok());
    if let Ok(r) = res {
        let expected_req = 5.0 * (2.0 + STD_GRAVITY_M_S2 / 0.5) * 2.0;
        assert!(approx_eq(r.normal_demand_n, 10.0, 1e-12));
        assert!(approx_eq(r.shear_demand_n, 5.0 * STD_GRAVITY_M_S2, 1e-12));
        assert!(approx_eq(r.required_total_normal_n, expected_req, 1e-10));
        assert_eq!(r.status, SizingStatus::Pass);
    }
}

#[test]
fn suction_downward_accel_clamps_lift_at_zero() {
    let spec = SuctionCupSpec {
        cup_count: 2,
        effective_diameter_m: 0.04,
        vacuum_pa: 50_000.0,
        friction_mu: 0.6,
        safety_factor: 1.5,
    };
    let load = SuctionLoad {
        mass_kg: 1.0,
        accel_x_m_s2: 0.0,
        accel_y_m_s2: 0.0,
        accel_z_m_s2: -20.0,
        gravity_m_s2: STD_GRAVITY_M_S2,
        orientation: CupOrientation::HorizontalSurface,
    };
    let res = size_suction_cups(&spec, &load);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert!(r.normal_demand_n.abs() <= 1e-12);
        assert!(r.achieved_safety_factor.is_infinite());
        assert_eq!(r.status, SizingStatus::Pass);
    }
}

#[test]
fn suction_rejects_invalid_inputs() {
    let bad_count = SuctionCupSpec {
        cup_count: 0,
        effective_diameter_m: 0.04,
        vacuum_pa: 60_000.0,
        friction_mu: 0.5,
        safety_factor: 2.0,
    };
    let load = SuctionLoad {
        mass_kg: 1.0,
        accel_x_m_s2: 0.0,
        accel_y_m_s2: 0.0,
        accel_z_m_s2: 0.0,
        gravity_m_s2: STD_GRAVITY_M_S2,
        orientation: CupOrientation::HorizontalSurface,
    };
    assert!(size_suction_cups(&bad_count, &load).is_err());

    let bad_mu = SuctionCupSpec {
        cup_count: 2,
        effective_diameter_m: 0.04,
        vacuum_pa: 60_000.0,
        friction_mu: 0.0,
        safety_factor: 2.0,
    };
    assert!(size_suction_cups(&bad_mu, &load).is_err());
}

#[test]
fn venturi_evacuation_isothermal_and_curve_integral() {
    let vn10 = VenturiSpec::festo_vn10_h();
    let input = EvacuationInput {
        volume_m3: 1.0e-4,
        target_vacuum_pa: 60_000.0,
        ambient_pa: STD_ATM_PA,
        effective_flow_m3_s: 3.10e-4,
        process: GasProcess::Isothermal,
        curve_steps: 512,
    };
    let res = evacuation_time(&vn10, &input);
    assert!(res.is_ok());
    if let Ok(r) = res {
        let expected = (1.0e-4 / 3.10e-4) * (STD_ATM_PA / (STD_ATM_PA - 60_000.0)).ln();
        assert!(approx_eq(r.analytical_time_s, expected, 1e-12));
        assert!(r.curve_time_s > 0.0);
        assert!(r.curve_air_m3 > 0.0);
        assert!(approx_eq(
            r.target_pressure_ratio,
            (STD_ATM_PA - 60_000.0) / STD_ATM_PA,
            1e-12
        ));
    }
}

#[test]
fn venturi_constant_flow_curve_matches_analytical_exact() {
    let flat = VenturiSpec {
        model: "FLAT".to_owned(),
        nozzle_mm: 1.0,
        supply_pressure_pa: 600_000.0,
        max_vacuum_pa: 90_000.0,
        peak_suction_m3_s: 4.0e-4,
        air_consumption_m3_s: 5.0e-4,
        curve_points: vec![
            CurvePoint {
                vacuum_pa: 0.0,
                suction_flow_m3_s: 4.0e-4,
            },
            CurvePoint {
                vacuum_pa: 85_000.0,
                suction_flow_m3_s: 4.0e-4,
            },
        ],
    };
    let input = EvacuationInput {
        volume_m3: 2.0e-4,
        target_vacuum_pa: 60_000.0,
        ambient_pa: STD_ATM_PA,
        effective_flow_m3_s: 4.0e-4,
        process: GasProcess::Polytropic { exponent: 1.2 },
        curve_steps: 512,
    };
    let res = evacuation_time(&flat, &input);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert!(approx_eq(r.curve_time_s, r.analytical_time_s, 1e-4));
        assert!(approx_eq(r.curve_air_m3, r.analytical_air_m3, 1e-4));
    }
}

#[test]
fn venturi_vn14_faster_than_vn10_and_zero_target() {
    let vn10 = VenturiSpec::festo_vn10_h();
    let vn14 = VenturiSpec::festo_vn14_h();
    let input = EvacuationInput {
        volume_m3: 5.0e-4,
        target_vacuum_pa: 65_000.0,
        ambient_pa: STD_ATM_PA,
        effective_flow_m3_s: 3.0e-4,
        process: GasProcess::Isothermal,
        curve_steps: 0,
    };
    let r10 = evacuation_time(&vn10, &input);
    let r14 = evacuation_time(&vn14, &input);
    assert!(r10.is_ok() && r14.is_ok());
    if let (Ok(a), Ok(b)) = (r10, r14) {
        assert!(b.curve_time_s < a.curve_time_s);
    }

    let zero_in = EvacuationInput {
        target_vacuum_pa: 0.0,
        ..input
    };
    let rz = evacuation_time(&vn10, &zero_in);
    assert!(rz.is_ok());
    if let Ok(z) = rz {
        assert!(z.analytical_time_s.abs() <= 1e-12);
        assert!(z.curve_time_s.abs() <= 1e-12);
    }
}

#[test]
fn leak_test_pass_fail_and_zero_drop() {
    let pass_in = LeakTestInput {
        initial_vacuum_pa: 70_000.0,
        final_vacuum_pa: 68_500.0,
        hold_time_s: 5.0,
        max_allowed_drop_pa: 2_000.0,
        system_volume_m3: 2.0e-4,
        ambient_pa: STD_ATM_PA,
    };
    let res = leak_test_check(&pass_in);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert_eq!(r.status, SizingStatus::Pass);
        assert!(approx_eq(r.pressure_drop_pa, 1_500.0, 1e-12));
        assert!(approx_eq(r.decay_rate_pa_s, 300.0, 1e-12));
        assert!(approx_eq(
            r.equiv_leak_flow_m3_s,
            2.0e-4 * 300.0 / STD_ATM_PA,
            1e-12
        ));
        assert!(approx_eq(r.time_to_half_vacuum_s, 35_000.0 / 300.0, 1e-12));
    }

    let fail_in = LeakTestInput {
        max_allowed_drop_pa: 1_000.0,
        ..pass_in
    };
    let rf = leak_test_check(&fail_in);
    assert!(rf.is_ok());
    if let Ok(r) = rf {
        assert_eq!(r.status, SizingStatus::Fail);
        assert!(approx_eq(r.margin_pa, -500.0, 1e-12));
    }

    let sealed_in = LeakTestInput {
        final_vacuum_pa: 70_000.0,
        ..pass_in
    };
    let rs = leak_test_check(&sealed_in);
    assert!(rs.is_ok());
    if let Ok(r) = rs {
        assert!(r.time_to_half_vacuum_s.is_infinite());
        assert_eq!(r.status, SizingStatus::Pass);
    }
}

#[test]
fn iso6358_choked_subsonic_and_zero_regimes() {
    let choked = Iso6358Input {
        sonic_conductance_m3_s_pa: 2.0e-8,
        critical_ratio_b: 0.35,
        upstream_pa: 600_000.0,
        downstream_pa: 100_000.0,
        upstream_temp_k: 293.15,
    };
    let rc = iso6358_flow(&choked);
    assert!(rc.is_ok());
    if let Ok(r) = rc {
        assert_eq!(r.regime, FlowRegime::Choked);
        assert!(approx_eq(
            r.standard_vol_flow_m3_s,
            2.0e-8 * 600_000.0,
            1e-12
        ));
        assert!(approx_eq(
            r.mass_flow_kg_s,
            r.standard_vol_flow_m3_s * 1.185,
            1e-12
        ));
    }

    let sub = Iso6358Input {
        downstream_pa: 405_000.0,
        ..choked
    };
    let rs = iso6358_flow(&sub);
    assert!(rs.is_ok());
    if let Ok(r) = rs {
        assert_eq!(r.regime, FlowRegime::Subsonic);
        let ratio: f64 = 405_000.0 / 600_000.0;
        let norm: f64 = (ratio - 0.35) / 0.65;
        let expected_q = 2.0e-8 * 600_000.0 * (1.0 - norm * norm).sqrt();
        assert!(approx_eq(r.standard_vol_flow_m3_s, expected_q, 1e-12));
    }

    let zero = Iso6358Input {
        downstream_pa: 600_000.0,
        ..choked
    };
    let rz = iso6358_flow(&zero);
    assert!(rz.is_ok());
    if let Ok(r) = rz {
        assert_eq!(r.regime, FlowRegime::Zero);
        assert!(r.mass_flow_kg_s.abs() <= 1e-12);
    }
}

#[test]
fn iso6358_boundary_continuity_and_orifice_conductance() {
    let base = Iso6358Input {
        sonic_conductance_m3_s_pa: 1.5e-8,
        critical_ratio_b: 0.4,
        upstream_pa: 500_000.0,
        downstream_pa: 200_000.0,
        upstream_temp_k: 293.15,
    };
    let just_above = Iso6358Input {
        downstream_pa: 200_050.0,
        ..base
    };
    let r1 = iso6358_flow(&base);
    let r2 = iso6358_flow(&just_above);
    assert!(r1.is_ok() && r2.is_ok());
    if let (Ok(a), Ok(b)) = (r1, r2) {
        assert_eq!(a.regime, FlowRegime::Choked);
        assert_eq!(b.regime, FlowRegime::Subsonic);
        assert!(approx_eq(a.mass_flow_kg_s, b.mass_flow_kg_s, 1e-5));
    }

    let c = orifice_sonic_conductance(0.002, 0.85);
    assert!(c.is_ok());
    if let Ok(val) = c {
        assert!(val > 4.0e-9 && val < 6.0e-9);
    }
}
