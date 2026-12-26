use std::f64::consts::{FRAC_1_SQRT_2, PI};

use super::{
    ContactConfig, ContactError, ContactPatch, ContactState, ElasticPair, FatClass, FatigueStatus,
    WeldSpec, WeldType, YieldStatus, evaluate_weld_joint, hertz_cylinder_cylinder,
    hertz_elliptical, hertz_sphere_sphere, miners_damage, solve_contact_patch,
};

type TestRes = Result<(), String>;

macro_rules! check {
    ($cond:expr, $msg:expr) => {
        match $cond {
            true => {}
            false => return Err(($msg).into()),
        }
    };
}

fn close(actual: f64, expected: f64, rel_tol: f64, label: &str) -> TestRes {
    let scale = expected.abs().max(1.0);
    let err = (actual - expected).abs();
    check!(
        err <= rel_tol * scale,
        format!("{label}: got {actual:.15e}, expected {expected:.15e}, err {err:.3e}")
    );
    Ok(())
}

fn steel_pair() -> ElasticPair {
    ElasticPair {
        e1_pa: 210.0e9,
        nu1: 0.3,
        e2_pa: 210.0e9,
        nu2: 0.3,
        yield_pa: 1.5e9,
    }
}

#[test]
fn hertz_sphere_on_flat_matches_textbook() -> TestRes {
    let pair = steel_pair();
    let r = 0.01_f64;
    let f = 1000.0_f64;
    let res = hertz_sphere_sphere(pair, r, f64::INFINITY, f).map_err(|e| e.to_string())?;
    let e_star = 210.0e9 / (2.0 * (1.0 - 0.09));
    let a_exp = (3.0 * f * r / (4.0 * e_star)).cbrt();
    let p0_exp = 3.0 * f / (2.0 * PI * a_exp * a_exp);
    let delta_exp = a_exp * a_exp / r;
    let tau_exp = 0.31 * p0_exp;
    let z_exp = 0.48 * a_exp;

    close(res.equivalent_modulus_pa, e_star, 1.0e-12, "E*")?;
    close(res.equivalent_radius_m, r, 1.0e-12, "R*")?;
    close(res.contact_radius_m, a_exp, 1.0e-12, "a")?;
    close(res.max_pressure_pa, p0_exp, 1.0e-12, "p0")?;
    close(res.approach_m, delta_exp, 1.0e-12, "delta")?;
    close(res.max_shear_pa, tau_exp, 1.0e-12, "tau_max")?;
    close(res.max_shear_depth_m, z_exp, 1.0e-12, "tau_depth")?;
    check!(
        res.yield_status == YieldStatus::Yielded,
        "expected local yield for high Hertz load"
    );
    Ok(())
}

#[test]
fn hertz_cylinder_on_flat_scales_with_sqrt_two() -> TestRes {
    let pair = steel_pair();
    let r1 = hertz_cylinder_cylinder(pair, 0.02, f64::INFINITY, 0.05, 1000.0)
        .map_err(|e| e.to_string())?;
    let r2 = hertz_cylinder_cylinder(pair, 0.02, f64::INFINITY, 0.05, 2000.0)
        .map_err(|e| e.to_string())?;
    let s2 = 2.0_f64.sqrt();

    close(r2.half_width_m / r1.half_width_m, s2, 1.0e-12, "b ratio")?;
    close(
        r2.max_pressure_pa / r1.max_pressure_pa,
        s2,
        1.0e-12,
        "p0 ratio",
    )?;
    close(
        r1.max_shear_pa,
        0.30 * r1.max_pressure_pa,
        1.0e-12,
        "tau_max",
    )?;
    close(
        r1.max_shear_depth_m,
        0.78 * r1.half_width_m,
        1.0e-12,
        "tau_depth",
    )?;
    Ok(())
}

#[test]
fn hertz_elliptical_reduces_to_sphere_and_stretches_when_anisotropic() -> TestRes {
    let pair = steel_pair();
    let r = 0.015_f64;
    let f = 500.0_f64;
    let sph = hertz_sphere_sphere(pair, r, f64::INFINITY, f).map_err(|e| e.to_string())?;
    let ell = hertz_elliptical(pair, r, r, f).map_err(|e| e.to_string())?;
    close(ell.semi_major_m, sph.contact_radius_m, 1.0e-12, "a")?;
    close(ell.semi_minor_m, sph.contact_radius_m, 1.0e-12, "b")?;
    close(ell.max_pressure_pa, sph.max_pressure_pa, 1.0e-12, "p0")?;
    close(ell.approach_m, sph.approach_m, 1.0e-12, "delta")?;

    let aniso = hertz_elliptical(pair, 0.04, 0.01, f).map_err(|e| e.to_string())?;
    check!(
        aniso.semi_major_m > aniso.semi_minor_m,
        "expected elongated ellipse"
    );
    check!(aniso.aspect_ratio_b_over_a < 1.0, "expected b/a < 1");
    let force_check =
        (2.0 / 3.0) * PI * aniso.semi_major_m * aniso.semi_minor_m * aniso.max_pressure_pa;
    close(force_check, f, 1.0e-12, "elliptical force integral")?;
    Ok(())
}

#[test]
fn contact_patch_satisfies_kkt_and_coulomb_stick_slip() -> TestRes {
    let patch = ContactPatch {
        gap_0: vec![0.001, -0.0005, -0.0005],
        normal: vec![[0.0, 0.0, 1.0]; 3],
        t1: vec![[1.0, 0.0, 0.0]; 3],
        t2: vec![[0.0, 1.0, 0.0]; 3],
        area_weight: vec![0.01, 0.01, 0.01],
        normal_stiffness: vec![1.0e8; 3],
        tangential_stiffness: vec![4.0e7; 3],
        mu_coulomb: vec![0.3; 3],
        trial_disp: vec![
            [0.001, 0.0, -0.0002],
            [0.0001, 0.0, 0.0],
            [0.002, 0.0015, 0.0],
        ],
    };
    let cfg = ContactConfig {
        max_iterations: 64,
        gap_tol: 1.0e-15,
        traction_tol: 1.0e-15,
        penalty_scale: 0.9,
    };
    let sol = solve_contact_patch(&patch, cfg).map_err(|e| e.to_string())?;
    check!(sol.converged, "contact patch should converge");
    check!(sol.open_count == 1, "expected 1 open node");
    check!(sol.stick_count == 1, "expected 1 stick node");
    check!(sol.slip_count == 1, "expected 1 slip node");
    check!(
        sol.max_kkt_residual <= 1.0e-12,
        format!("kkt residual {}", sol.max_kkt_residual)
    );
    check!(
        sol.max_penetration_m <= 1.0e-10,
        format!("penetration {}", sol.max_penetration_m)
    );

    let s0 = sol.states.first().copied();
    let s1 = sol.states.get(1).copied();
    let s2 = sol.states.get(2).copied();
    check!(s0 == Some(ContactState::Open), "node 0 must be Open");
    check!(s1 == Some(ContactState::Stick), "node 1 must be Stick");
    check!(s2 == Some(ContactState::Slip), "node 2 must be Slip");

    let p0 = sol.normal_pressure_pa.first().copied().unwrap_or(1.0);
    close(p0, 0.0, 1.0e-14, "open pressure")?;

    let p1 = sol.normal_pressure_pa.get(1).copied().unwrap_or(0.0);
    let t1 = sol
        .tangential_traction
        .get(1)
        .copied()
        .unwrap_or([0.0, 0.0]);
    close(p1, 50_000.0, 1.0e-11, "stick pressure")?;
    close(t1[0], 4_000.0, 1.0e-11, "stick traction")?;

    let p2 = sol.normal_pressure_pa.get(2).copied().unwrap_or(0.0);
    let t2 = sol
        .tangential_traction
        .get(2)
        .copied()
        .unwrap_or([0.0, 0.0]);
    let t2_norm = t2[0].hypot(t2[1]);
    close(t2_norm, 0.3 * p2, 1.0e-11, "slip cone equality")?;
    Ok(())
}

#[test]
fn iiw_weld_fatigue_and_thickness_penalty_and_miners_sum() -> TestRes {
    let gamma_m = 1.25_f64;
    let base = WeldSpec {
        weld_type: WeldType::FilletTransverse,
        fat_override: None,
        leg_mm: 10.0,
        length_mm: 100.0,
        plate_thickness_mm: 20.0,
        normal_force_n: 50_000.0,
        shear_parallel_n: 30_000.0,
        shear_perp_n: 0.0,
        stress_range_mpa: 80.0 / gamma_m,
        gamma_m,
        scf: 1.0,
        thickness_exponent: None,
    };
    let ev = evaluate_weld_joint(base).map_err(|e| e.to_string())?;
    check!(
        ev.fat_class == FatClass::Fat80,
        "transverse fillet defaults to FAT 80"
    );
    close(ev.throat_mm, 10.0 * FRAC_1_SQRT_2, 1.0e-12, "throat")?;
    close(
        ev.fatigue_life_cycles,
        2_000_000.0,
        1.0e-9,
        "exact 2e6 life",
    )?;

    let thick = WeldSpec {
        plate_thickness_mm: 50.0,
        ..base
    };
    let ev_thick = evaluate_weld_joint(thick).map_err(|e| e.to_string())?;
    check!(
        ev_thick.thickness_factor < 1.0,
        "50 mm plate must penalize thickness factor"
    );
    check!(
        ev_thick.fatigue_life_cycles < ev.fatigue_life_cycles,
        "50 mm plate must reduce fatigue life"
    );

    let low_stress = WeldSpec {
        stress_range_mpa: 30.0,
        ..base
    };
    let ev_low = evaluate_weld_joint(low_stress).map_err(|e| e.to_string())?;
    check!(
        ev_low.fatigue_life_cycles > 1.0e7,
        "below-knee stress should exceed 1e7 cycles"
    );

    let m = miners_damage(&[(200_000.0, 1_000_000.0), (500_000.0, 2_000_000.0)])
        .map_err(|e| e.to_string())?;
    close(m.cumulative_damage, 0.45, 1.0e-12, "miner sum")?;
    close(
        m.remaining_life_factor,
        1.0 / 0.45,
        1.0e-12,
        "remaining life factor",
    )?;
    check!(m.status == FatigueStatus::Pass, "damage < 1 should pass");

    let fail = miners_damage(&[(800_000.0, 1_000_000.0), (500_000.0, 1_000_000.0)])
        .map_err(|e| e.to_string())?;
    check!(fail.status == FatigueStatus::Fail, "damage > 1 should fail");
    Ok(())
}

#[test]
fn contact_validation_rejects_invalid_inputs() -> TestRes {
    let bad = ElasticPair {
        e1_pa: -1.0,
        ..steel_pair()
    };
    check!(
        matches!(
            hertz_sphere_sphere(bad, 0.01, f64::INFINITY, 100.0),
            Err(ContactError::InvalidMaterial(_))
        ),
        "negative modulus must error"
    );
    let empty = ContactPatch {
        gap_0: Vec::new(),
        normal: Vec::new(),
        t1: Vec::new(),
        t2: Vec::new(),
        area_weight: Vec::new(),
        normal_stiffness: Vec::new(),
        tangential_stiffness: Vec::new(),
        mu_coulomb: Vec::new(),
        trial_disp: Vec::new(),
    };
    check!(
        matches!(
            solve_contact_patch(&empty, ContactConfig::default()),
            Err(ContactError::EmptyPatch)
        ),
        "empty patch must error"
    );
    Ok(())
}
