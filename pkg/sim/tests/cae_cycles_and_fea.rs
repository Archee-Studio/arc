use std::f64::consts::PI;

use arc_sim::c3d10::{
    C3D10DeckSpec, DeckStep, PreTensionSection, emit_c3d10_multistep_inp, tet4_to_tet10,
};
use arc_sim::cycle::{
    PneumaticMotorParams, PumpParams, SteamParams, StirlingParams, annular_fin_efficiency,
    assess_vessel_at_temp, gedeon_wood_convection_h, gedeon_wood_nusselt, iso_6358_mass_flow,
    lame_cylinder, larson_miller_param, solve_adiabatic, solve_pneumatic_motor, solve_pump,
    solve_schmidt, solve_steam_indicator, wiesner_slip_factor,
};
use arc_sim::{ElasticMaterial, FixedConstraint, NodalLoad, TetMesh3D, assess_brittle_stress};
use arc_std::norms::materials::lookup_material;

#[test]
fn stirling_schmidt_adiabatic_and_heat_transfer() {
    let params = StirlingParams {
        v_se_m3: 3.14e-5,
        v_sc_m3: 3.14e-5,
        v_dead_h_m3: 5.0e-6,
        v_dead_r_m3: 8.0e-6,
        v_dead_k_m3: 5.0e-6,
        t_e_k: 973.15,
        t_c_k: 323.15,
        phase_rad: 0.5 * PI,
        p_mean_pa: 2.0e5,
        p_buffer_pa: 1.0e5,
        bore_m: 0.0365,
        rpm: 1000.0,
        gamma: 1.4,
        cp_j_kg_k: 1005.0,
    };
    let sch = solve_schmidt(&params, 360);
    assert!(sch.is_ok(), "schmidt failed: {sch:?}");
    let Ok(sch) = sch else { return };
    assert!(sch.p_max_pa > sch.p_mean_pa && sch.p_min_pa < sch.p_mean_pa);
    assert!(sch.work_j > 0.0 && sch.power_w > 0.0);
    let tau = params.t_c_k / params.t_e_k;
    let t_r = (params.t_e_k - params.t_c_k) / (params.t_e_k / params.t_c_k).ln();
    let dead = params.v_dead_h_m3 / params.t_e_k
        + params.v_dead_r_m3 / t_r
        + params.v_dead_k_m3 / params.t_c_k;
    let s_term = 0.5 * (params.v_se_m3 / params.t_e_k + params.v_sc_m3 / params.t_c_k) + dead;
    let b_cos = 0.5 * params.v_se_m3 / params.t_e_k;
    let c_sin = 0.5 * params.v_sc_m3 / params.t_c_k;
    let b_amp = b_cos.hypot(c_sin) / s_term;
    let c_work_exact = (params.p_mean_pa * params.v_se_m3 * PI * (1.0 - tau) * b_amp
        / (1.0 + (1.0 - b_amp * b_amp).sqrt()))
        * ((0.5 * params.v_sc_m3 / params.t_c_k) / b_cos.hypot(c_sin));
    assert!(
        (sch.work_j - c_work_exact).abs() / c_work_exact < 1e-3,
        "schmidt work {} vs exact {c_work_exact}",
        sch.work_j
    );
    assert!(sch.beale_number > 0.50 && sch.beale_number < 0.62, "beale={}", sch.beale_number);
    assert!(sch.west_number > 0.90 && sch.west_number < 1.30, "west={}", sch.west_number);
    assert!(sch.peak_piston_force_n > 50.0);
    assert_eq!(sch.pressure_pa.len(), 360);

    let adi = solve_adiabatic(&params, 180);
    assert!(adi.is_ok(), "adiabatic failed: {adi:?}");
    let Ok(adi) = adi else { return };
    assert!(adi.converged, "adiabatic did not converge in {} cycles", adi.cycles);
    assert!(adi.work_j > 0.0 && adi.p_max_pa > adi.p_min_pa);
    assert!(adi.t_e_range_k.1 > adi.t_e_range_k.0);
    assert!(adi.t_c_range_k.1 > adi.t_c_range_k.0);

    let nu = gedeon_wood_nusselt(150.0, 0.71, 0.75);
    assert!(nu.is_ok());
    let Ok(nu) = nu else { return };
    assert!(nu > 5.0 && nu < 30.0);
    let h_reg = gedeon_wood_convection_h(150.0, 0.71, 0.75, 0.045, 0.0003);
    assert!(h_reg.is_ok_and(|h| h > 500.0));

    let eta_15 = annular_fin_efficiency(15.0, 16.3, 0.019, 0.0375, 0.002);
    let eta_50 = annular_fin_efficiency(50.0, 16.3, 0.019, 0.0375, 0.002);
    assert!(eta_15.is_ok_and(|e| (e - 0.896).abs() < 0.02));
    assert!(eta_50.is_ok_and(|e| (e - 0.731).abs() < 0.03));
}

#[test]
fn steam_indicator_matches_hyperbolic_mep() {
    let params = SteamParams {
        p_admission_pa: 6.0e5,
        p_back_pa: 1.0e5,
        bore_m: 0.028,
        rod_dia_m: 0.006,
        stroke_m: 0.034,
        rod_len_m: 0.068,
        clearance_ratio: 0.0,
        cutoff_ratio: 0.5,
        polytropic_n: 1.0,
        diagram_factor: 0.72,
        double_acting: true,
        rpm: 300.0,
    };
    let res = solve_steam_indicator(&params, 360);
    assert!(res.is_ok(), "steam failed: {res:?}");
    let Ok(res) = res else { return };
    let expected_mep = 6.0e5 * 0.5 * (1.0 + 2.0_f64.ln()) - 1.0e5;
    assert!((res.mep_theo_pa - expected_mep).abs() < 1e-3);
    assert!((res.mep_actual_pa - 0.72 * expected_mep).abs() < 1e-3);
    assert!(res.peak_comp_force_n > 300.0 && res.peak_tens_force_n > 280.0);
    assert!(res.indicated_power_w > 50.0);
    assert!(res.theta_cut_rad > 1.2 && res.theta_cut_rad < 1.8);
}

#[test]
fn pump_euler_wiesner_gulich_and_skf_61900_life() {
    let sigma = wiesner_slip_factor(30.0_f64.to_radians(), 6);
    assert!(sigma.is_ok_and(|s| (s - 0.7983).abs() < 0.002));

    let shutoff = solve_pump(&PumpParams {
        d2_m: 0.066,
        b2_m: 0.010,
        d_eye_m: 0.022,
        d_shaft_m: 0.010,
        d_shroud_m: 0.028,
        z_blades: 6,
        beta2_rad: 30.0_f64.to_radians(),
        rpm: 3000.0,
        flow_m3_s: 0.0,
        flow_bep_m3_s: 0.0012,
        density_kg_m3: 998.0,
        hydraulic_eff: 0.80,
        blockage_psi2: 0.90,
        belt_tension_n: 80.0,
        bearing_span_m: 0.030,
        overhang_m: 0.015,
    });
    assert!(shutoff.is_ok(), "pump failed: {shutoff:?}");
    let Ok(shutoff) = shutoff else { return };
    assert!((shutoff.u2_m_s - 10.367).abs() < 0.05);
    assert!((shutoff.h_th_m - 8.75).abs() < 0.2);
    assert!(shutoff.radial_thrust_n > 15.0 && shutoff.radial_thrust_n < 25.0);
    assert!(shutoff.skf_bearing_radial_n > shutoff.radial_thrust_n);
    assert!(shutoff.l10_hours > 1000.0);

    let bep = solve_pump(&PumpParams {
        d2_m: 0.066,
        b2_m: 0.010,
        d_eye_m: 0.022,
        d_shaft_m: 0.010,
        d_shroud_m: 0.028,
        z_blades: 6,
        beta2_rad: 30.0_f64.to_radians(),
        rpm: 3000.0,
        flow_m3_s: 0.0012,
        flow_bep_m3_s: 0.0012,
        density_kg_m3: 998.0,
        hydraulic_eff: 0.80,
        blockage_psi2: 0.90,
        belt_tension_n: 80.0,
        bearing_span_m: 0.030,
        overhang_m: 0.015,
    });
    assert!(bep.is_ok_and(|r| r.radial_thrust_n.abs() < 1e-6 && r.specific_speed_nq > 10.0));
}

#[test]
fn pneumatic_iso6358_and_radial6_torque_ripple() {
    let choked = iso_6358_mass_flow(6.0e5, 1.0e5, 293.15, 1.5e-8, 0.35);
    let subsonic = iso_6358_mass_flow(6.0e5, 4.5e5, 293.15, 1.5e-8, 0.35);
    assert!(choked.is_ok() && subsonic.is_ok());
    let (Ok(md_c), Ok(md_s)) = (choked, subsonic) else { return };
    assert!(md_c > md_s && md_s > 0.0);

    let motor = solve_pneumatic_motor(
        &PneumaticMotorParams {
            cylinders: 6,
            bore_m: 0.032,
            crank_r_m: 0.018,
            rod_len_m: 0.060,
            p_supply_pa: 6.0e5,
            p_atm_pa: 1.0e5,
            t_supply_k: 293.15,
            cutoff_rad: (120.0_f64).to_radians(),
            polytropic_n: 1.2,
            conductance_c: 1.5e-8,
            critical_b: 0.35,
            rpm: 600.0,
            double_acting: false,
        },
        360,
    );
    assert!(motor.is_ok(), "pneumatic motor failed: {motor:?}");
    let Ok(motor) = motor else { return };
    assert!(motor.mean_torque_nm > 10.0 && motor.mean_torque_nm < 18.0);
    assert!(motor.torque_ripple_ratio > 0.05 && motor.torque_ripple_ratio < 0.20);
    assert!(motor.harmonic_6_nm > motor.harmonic_12_nm);
    assert!(motor.power_w > 500.0);
}

#[test]
fn stirling_hot_end_vessel_flags_700c_asme_iid_limit() {
    let lame = lame_cylinder(1.0, 18.25, 18.75, true);
    assert!(lame.is_ok());
    let Ok(lame) = lame else { return };
    assert!(lame.is_thin_wall);
    assert!((lame.sigma_hoop_inner_mpa - 37.0068).abs() < 0.05);
    assert!((lame.barlow_hoop_mpa - 37.5).abs() < 1e-6);

    let ambient = assess_vessel_at_temp(1.0, 18.25, 18.75, 20.0, 10_000.0, "304SS");
    let hot_700 = assess_vessel_at_temp(1.0, 18.25, 18.75, 700.0, 10_000.0, "304SS");
    assert!(ambient.is_ok() && hot_700.is_ok());
    let (Ok(amb), Ok(hot)) = (ambient, hot_700) else { return };
    assert!(amb.passed && amb.safety_factor > 3.5);
    assert!(!hot.passed && hot.allowable_mpa <= 30.0 && hot.safety_factor < 1.0);
    let lmp = larson_miller_param(700.0, 10_000.0, 20.0);
    assert!(lmp.is_ok_and(|v| (v - 23_355.6).abs() < 1.0));
}

#[test]
fn brittle_cast_iron_modified_mohr_and_c3d10_multistep_deck() {
    let ci = lookup_material("EN-GJL-200");
    assert!(ci.is_some());
    let Some(ci) = ci else { return };
    assert!(ci.is_brittle);
    let comp = assess_brittle_stress([0.0, 0.0, -180.0, 0.0, 0.0, 0.0], ci.s_ut_mpa, ci.s_uc_mpa);
    assert!(comp.is_ok());
    let Ok(comp) = comp else { return };
    assert!(comp.passed && (comp.safety_factor - 800.0 / 180.0).abs() < 1e-9);

    let lin = TetMesh3D::make_box_tet_mesh(0.05, 0.02, 0.02, 2, 1, 1);
    assert!(lin.is_ok());
    let Ok(lin) = lin else { return };
    let mesh10 = tet4_to_tet10(&lin.nodes, &lin.tets);
    assert!(mesh10.is_ok());
    let Ok(mesh10) = mesh10 else { return };
    let spec = C3D10DeckSpec {
        name: "r32_multistep_bolt_buckle_modal".to_owned(),
        mesh: mesh10,
        material: ElasticMaterial {
            name: "C45_Steel".to_owned(),
            youngs_modulus_pa: 205e9,
            poisson_ratio: 0.29,
            yield_strength_pa: 360e6,
            density_kg_m3: 7850.0,
        },
        fixed: vec![FixedConstraint { node_index: 0, fix_x: true, fix_y: true, fix_z: true }],
        steps: vec![
            DeckStep::PreTension {
                section: PreTensionSection {
                    name: "BOLT_M6".to_owned(),
                    node_indices: vec![1, 2],
                    axis: [1.0, 0.0, 0.0],
                    preload_n: 5000.0,
                    lock_after_step: true,
                },
            },
            DeckStep::Static {
                loads: vec![NodalLoad { node_index: 3, force_n: [0.0, 0.0, -250.0] }],
                nlgeom: false,
                include_rf: true,
            },
            DeckStep::Buckle {
                modes: 5,
                loads: vec![NodalLoad { node_index: 3, force_n: [-1.0, 0.0, 0.0] }],
            },
            DeckStep::Frequency { modes: 6, storage: true },
        ],
    };
    let inp = emit_c3d10_multistep_inp(&spec);
    assert!(inp.is_ok(), "deck emit failed: {inp:?}");
    let Ok(inp) = inp else { return };
    assert!(inp.contains("*ELEMENT, TYPE=C3D10, ELSET=EALL"));
    assert!(inp.contains("*PRE-TENSION SECTION, SURFACE=BOLT_M6_S, NODE="));
    assert!(inp.contains("*BOUNDARY, FIXED"));
    assert!(inp.contains("*STATIC"));
    assert!(inp.contains("*BUCKLE\n5"));
    assert!(inp.contains("*FREQUENCY, STORAGE=YES\n6"));
}
