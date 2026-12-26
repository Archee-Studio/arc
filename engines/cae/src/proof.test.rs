use super::{
    GearPairSpec, Moment3, PointForce, ShaftSection, prove_equilibrium, prove_interference_fit,
    prove_mesh_pair, prove_spindle_envelope, prove_thermal_play,
};

fn pf(label: &str, position_m: [f64; 3], force_n: [f64; 3]) -> PointForce {
    PointForce {
        label: label.to_owned(),
        position_m,
        force_n,
    }
}

fn mom(label: &str, moment_nm: [f64; 3]) -> Moment3 {
    Moment3 {
        label: label.to_owned(),
        moment_nm,
    }
}

fn reducer_gear_spec() -> GearPairSpec {
    GearPairSpec {
        module_mm: 3.0,
        z1: 21,
        z2: 63,
        helix_angle_deg: 15.0,
        pressure_angle_deg: 20.0,
        profile_shift_1: 0.0,
        profile_shift_2: 0.0,
        face_width_mm: 40.0,
        center_distance_mm: 3.0 * (21.0 + 63.0) / (2.0 * 15.0_f64.to_radians().cos()),
        center_distance_tol_mm: 0.05,
        pinion_torque_nm: 150.0,
        load_factor: 1.25,
        e1_mpa: 206_000.0,
        nu1: 0.3,
        e2_mpa: 206_000.0,
        nu2: 0.3,
        allowable_contact_mpa: 1200.0,
        allowable_bending_mpa: 400.0,
        y_f_override: None,
        y_s_override: None,
    }
}

fn uniform_shaft_section(
    x_mm: f64,
    diameter_mm: f64,
    bending_moment_nm: f64,
    torque_nm: f64,
) -> ShaftSection {
    ShaftSection {
        x_mm,
        diameter_mm,
        inner_diameter_mm: 0.0,
        bending_moment_nm,
        torque_nm,
        axial_force_n: 0.0,
        kf: 1.6,
        kfs: 1.3,
        se_mpa: 240.0,
        sut_mpa: 750.0,
        sy_mpa: 520.0,
        e_gpa: 206.0,
        deflection_mm: None,
    }
}

#[test]
fn fv32_equilibrium_passes_for_helical_reducer_shaft() {
    let span = 0.20;
    let x_gear = 0.08;
    let r_pitch = 0.0326;
    let ft = 4600.0;
    let fr = 1730.0;
    let fa = 1230.0;

    let m_ax = fa * r_pitch;
    let r_by = -((span - x_gear) * fr + m_ax) / span;
    let r_cy = -(x_gear * fr - m_ax) / span;
    let r_bz = -ft * (span - x_gear) / span;
    let r_cz = -ft * x_gear / span;
    let r_bx = -fa;

    let forces = [
        pf("gear_mesh", [x_gear, r_pitch, 0.0], [fa, fr, ft]),
        pf("bearing_a", [0.0, 0.0, 0.0], [r_bx, r_by, r_bz]),
        pf("bearing_b", [span, 0.0, 0.0], [0.0, r_cy, r_cz]),
    ];
    let moments = [mom("input_torque", [-ft * r_pitch, 0.0, 0.0])];

    let report = prove_equilibrium(&forces, &moments, 1e-6, 1e-6);
    assert!(report.passed, "expected pass, got {:?}", report.reason);
    assert!(report.force_balanced);
    assert!(report.moment_balanced);
    assert!(report.force_residual_norm_n < 1e-9);
    assert!(report.moment_residual_norm_nm < 1e-9);
    assert!(report.reason.is_none());
}

#[test]
fn fv32_equilibrium_passes_with_large_opposing_reactions() {
    let forces = [
        pf("load", [0.15, 0.0, 0.0], [0.0, -50_000.0, 12_000.0]),
        pf("left_brg", [0.0, 0.0, 0.0], [0.0, 25_000.0, -6_000.0]),
        pf("right_brg", [0.30, 0.0, 0.0], [0.0, 25_000.0, -6_000.0]),
    ];
    let report = prove_equilibrium(&forces, &[], 1e-9, 1e-9);
    assert!(report.passed);
    assert_eq!(report.force_count, 3);
    assert_eq!(report.moment_count, 0);
}

#[test]
fn fv32_equilibrium_catches_force_and_moment_imbalance() {
    let force_bad = [
        pf("load", [0.1, 0.0, 0.0], [0.0, -1000.0, 0.0]),
        pf("brg_a", [0.0, 0.0, 0.0], [0.0, 490.0, 0.0]),
        pf("brg_b", [0.2, 0.0, 0.0], [0.0, 500.0, 0.0]),
    ];
    let r_f = prove_equilibrium(&force_bad, &[], 1e-3, 1e-3);
    assert!(!r_f.passed);
    assert!(!r_f.force_balanced);
    assert!(r_f.moment_balanced);
    assert!((r_f.force_residual_n[1] + 10.0).abs() < 1e-9);
    assert!(r_f.moment_residual_norm_nm < 1e-9);

    let both_bad = [
        pf("load", [0.1, 0.0, 0.0], [0.0, -1000.0, 0.0]),
        pf("brg_a", [0.0, 0.0, 0.0], [0.0, 500.0, 0.0]),
        pf("brg_b", [0.2, 0.0, 0.0], [0.0, 490.0, 0.0]),
    ];
    let r_b = prove_equilibrium(&both_bad, &[], 1e-3, 1e-3);
    assert!(!r_b.passed);
    assert!(!r_b.force_balanced);
    assert!(!r_b.moment_balanced);
    assert!((r_b.force_residual_n[1] + 10.0).abs() < 1e-9);
    assert!((r_b.moment_residual_nm[2] + 2.0).abs() < 1e-9);

    let couple_bad = [
        pf("f1", [0.0, 0.0, 0.0], [0.0, 100.0, 0.0]),
        pf("f2", [0.5, 0.0, 0.0], [0.0, -100.0, 0.0]),
    ];
    let r_m = prove_equilibrium(&couple_bad, &[], 1e-6, 1e-6);
    assert!(!r_m.passed);
    assert!(r_m.force_balanced);
    assert!(!r_m.moment_balanced);
    assert!((r_m.moment_residual_nm[2] + 50.0).abs() < 1e-9);
}

#[test]
fn fv32_equilibrium_rejects_empty_and_non_finite_inputs() {
    assert!(!prove_equilibrium(&[], &[], 1e-3, 1e-3).passed);
    assert!(!prove_equilibrium(&[pf("a", [0.0; 3], [f64::NAN, 0.0, 0.0])], &[], 1e-3, 1e-3).passed);
    assert!(!prove_equilibrium(&[pf("a", [0.0; 3], [0.0; 3])], &[], -1.0, 1e-3).passed);
}

#[test]
fn fv33_shaft_envelope_matches_exact_euler_bernoulli_deflection() {
    let length_mm = 400.0_f64;
    let load_n = 2000.0_f64;
    let d_mm = 30.0_f64;
    let e_mpa = 206_000.0;
    let inertia = std::f64::consts::PI * d_mm.powi(4) / 64.0;
    let exact_defl = load_n * length_mm.powi(3) / (48.0 * e_mpa * inertia);
    let mid_moment_nm = (load_n * length_mm / 4.0) * 1e-3;

    let sections = [
        uniform_shaft_section(0.0, d_mm, 0.0, 40.0),
        uniform_shaft_section(200.0, d_mm, mid_moment_nm, 40.0),
        uniform_shaft_section(400.0, d_mm, 0.0, 40.0),
    ];

    let report = prove_spindle_envelope(&sections, 1.5, 0.5);
    assert!(report.passed, "expected pass, got {:?}", report.reason);
    assert!(report.fatigue_passed);
    assert!(report.deflection_passed);
    assert!((report.max_deflection_mm - exact_defl).abs() < 1e-12);
    assert!((report.critical_deflection_x_mm - 200.0).abs() < 1e-9);
    assert!((report.critical_fatigue_x_mm - 200.0).abs() < 1e-9);
    assert!(report.min_asme_elliptic_sf >= report.min_goodman_sf);
}

#[test]
fn fv33_shaft_envelope_flags_undersized_shoulder_and_deflection() {
    let sections = [
        uniform_shaft_section(0.0, 40.0, 0.0, 220.0),
        uniform_shaft_section(120.0, 40.0, 320.0, 220.0),
        uniform_shaft_section(120.0, 24.0, 320.0, 220.0),
        uniform_shaft_section(300.0, 40.0, 0.0, 220.0),
    ];
    let report = prove_spindle_envelope(&sections, 2.0, 0.15);
    assert!(!report.passed);
    assert!(!report.fatigue_passed);
    assert!((report.critical_fatigue_x_mm - 120.0).abs() < 1e-9);
    assert!(report.min_sf < 2.0);
    assert!(report.reason.is_some());

    let stiff_but_tight = [
        uniform_shaft_section(0.0, 30.0, 0.0, 10.0),
        uniform_shaft_section(250.0, 30.0, 100.0, 10.0),
        uniform_shaft_section(500.0, 30.0, 0.0, 10.0),
    ];
    let d_fail = prove_spindle_envelope(&stiff_but_tight, 1.0, 0.01);
    assert!(!d_fail.passed);
    assert!(d_fail.fatigue_passed);
    assert!(!d_fail.deflection_passed);
}

#[test]
fn fv33_shaft_envelope_handles_unsorted_hollow_and_invalid() {
    let mut s0 = uniform_shaft_section(300.0, 50.0, 0.0, 120.0);
    s0.inner_diameter_mm = 25.0;
    let mut s1 = uniform_shaft_section(0.0, 50.0, 0.0, 120.0);
    s1.inner_diameter_mm = 25.0;
    let mut s2 = uniform_shaft_section(150.0, 50.0, 180.0, 120.0);
    s2.inner_diameter_mm = 25.0;
    s2.deflection_mm = Some(0.04);

    let report = prove_spindle_envelope(&[s0, s1, s2], 1.5, 0.1);
    assert!(report.passed);
    assert!((report.max_deflection_mm - 0.04).abs() < 1e-12);
    assert!(!prove_spindle_envelope(&[], 1.5, 0.1).passed);

    let mut bad = uniform_shaft_section(0.0, 20.0, 10.0, 10.0);
    bad.inner_diameter_mm = 25.0;
    assert!(!prove_spindle_envelope(&[bad], 1.5, 0.1).passed);
}

#[test]
fn fv34_gear_pair_passes_helical_reducer_iso6336() {
    let spec = reducer_gear_spec();
    let report = prove_mesh_pair(&spec);
    assert!(report.passed, "expected pass, got {:?}", report.reason);
    assert!(report.center_distance.passed);
    assert!(report.undercut.passed);
    assert!(report.contact.passed);
    assert!(report.bending.passed);
    assert!(report.contact.z_e > 185.0 && report.contact.z_e < 195.0);
    assert!(report.contact.z_h > 2.3 && report.contact.z_h < 2.6);
    assert!(report.bending.y_beta < 1.0 && report.bending.y_beta >= 0.75);
}

#[test]
fn fv34_gear_pair_spur_z17_passes_and_z16_undercuts_unless_shifted() {
    let mut spur17 = reducer_gear_spec();
    spur17.helix_angle_deg = 0.0;
    spur17.z1 = 17;
    spur17.z2 = 51;
    spur17.center_distance_mm = 3.0 * (17.0 + 51.0) / 2.0;
    let r17 = prove_mesh_pair(&spur17);
    assert!(r17.undercut.passed);
    assert!(r17.passed, "expected z1=17 pass, got {:?}", r17.reason);
    assert!((r17.contact.z_h - 2.494_5).abs() < 0.01);

    let mut spur16 = spur17;
    spur16.z1 = 16;
    spur16.z2 = 52;
    let r16 = prove_mesh_pair(&spur16);
    assert!(!r16.passed);
    assert!(!r16.undercut.passed);

    let mut shifted16 = spur16;
    shifted16.profile_shift_1 = 0.3;
    let r16_shifted = prove_mesh_pair(&shifted16);
    assert!(r16_shifted.undercut.passed);
}

#[test]
fn fv34_gear_pair_catches_center_distance_contact_and_bending_violations() {
    let mut bad_cd = reducer_gear_spec();
    bad_cd.center_distance_mm += 0.5;
    let r_cd = prove_mesh_pair(&bad_cd);
    assert!(!r_cd.passed);
    assert!(!r_cd.center_distance.passed);

    let mut overload = reducer_gear_spec();
    overload.pinion_torque_nm = 2500.0;
    let r_ol = prove_mesh_pair(&overload);
    assert!(!r_ol.passed);
    assert!(!r_ol.contact.passed);
    assert!(!r_ol.bending.passed);

    let mut zero_z = reducer_gear_spec();
    zero_z.z1 = 0;
    assert!(!prove_mesh_pair(&zero_z).passed);
}

#[test]
fn fv38_interference_fit_lame_torque_pass_and_slip() {
    let pass = prove_interference_fit(40.0, 50.0, 25.0, 0.12, 206_000.0, 80.0, 500.0);
    assert!(pass.passed, "expected pass, got {:?}", pass.reason);
    assert!((pass.contact_pressure_mpa - 48.281_25).abs() < 1e-4);
    assert!(pass.torque_capacity_nm > 700.0 && pass.torque_capacity_nm < 750.0);
    assert!(pass.hub_hoop_stress_mpa > pass.contact_pressure_mpa);
    assert!(pass.margin_nm > 200.0);
    assert!(pass.safety_factor > 1.4);

    let slip = prove_interference_fit(40.0, 50.0, 10.0, 0.10, 206_000.0, 80.0, 500.0);
    assert!(!slip.passed);
    assert!(slip.margin_nm < 0.0);
    assert!(slip.safety_factor < 1.0);
    assert!(slip.reason.is_some());

    let bad_hub = prove_interference_fit(40.0, 50.0, 25.0, 0.12, 206_000.0, 40.0, 100.0);
    assert!(!bad_hub.passed);
}

#[test]
fn fv39_thermal_play_pass_boundary_and_bind() {
    let pass = prove_thermal_play(400.0, 11.5e-6, 60.0, 0.50);
    assert!(pass.passed);
    assert!((pass.thermal_expansion_mm - 0.276).abs() < 1e-9);
    assert!((pass.margin_mm - 0.224).abs() < 1e-9);
    assert!(pass.reason.is_none());

    let exact_edge = prove_thermal_play(400.0, 11.5e-6, 60.0, 0.276);
    assert!(!exact_edge.passed);

    let bind = prove_thermal_play(400.0, 11.5e-6, 60.0, 0.20);
    assert!(!bind.passed);
    assert!(bind.margin_mm < 0.0);
    assert!(bind.reason.is_some());

    let bad = prove_thermal_play(0.0, 11.5e-6, 60.0, 0.50);
    assert!(!bad.passed);
}

#[test]
fn fv34_rejects_degenerate_negative_contact_ratio() {
    let mut spec = reducer_gear_spec();
    spec.profile_shift_1 = -2.0;
    spec.profile_shift_2 = -2.0;
    let report = prove_mesh_pair(&spec);
    assert!(!report.passed);
    assert!(
        report
            .reason
            .as_deref()
            .unwrap_or("")
            .contains("contact ratio")
    );
}

#[test]
fn fv38_thin_hub_hoop_stress_stays_finite() {
    let report = prove_interference_fit(10.0, 20.0, 5.0, 0.12, 206_000.0, 10.0 + 1e-15, 0.0);
    assert!(report.hub_hoop_stress_mpa.is_finite());
    assert!(report.hub_hoop_stress_mpa > 0.0);
}
