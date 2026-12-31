use std::f64::consts::PI;

use arc_kernel::physics::{
    Beam1D, BeamLoad, BeamSegment, BeamSupport, PhysicsError, min_round_diameter, solve_beam,
    solve_beam_sampled,
};

fn check(cond: bool, msg: &'static str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
}

fn check_rel(actual: f64, expected: f64, tol: f64, msg: &'static str) -> Result<(), String> {
    let denom = expected.abs().max(1e-12);
    if (actual - expected).abs() / denom <= tol {
        Ok(())
    } else {
        Err(format!("{msg}: actual={actual:.6e} expected={expected:.6e}"))
    }
}

#[test]
fn textbook_cantilever_end_load() -> Result<(), String> {
    let length = 1.2;
    let e = 210e9;
    let g = 80e9;
    let width = 0.04;
    let height = 0.06;
    let load_p = 1500.0;
    let seg = BeamSegment::rectangular(0.0, length, width, height).map_err(|err| err.to_string())?;
    let i_xx = width * height.powi(3) / 12.0;

    let beam = Beam1D {
        length,
        youngs_modulus: e,
        shear_modulus: g,
        segments: vec![seg],
        supports: vec![BeamSupport::Fixed { x: 0.0 }],
        loads: vec![BeamLoad {
            x: length,
            force: [0.0, -load_p, 0.0],
            moment: [0.0, 0.0],
            torque: 0.0,
        }],
    };
    let sol = solve_beam(&beam).map_err(|err| err.to_string())?;

    let m_exact = load_p * length;
    let d_exact = load_p * length.powi(3) / (3.0 * e * i_xx);
    let theta_exact = load_p * length.powi(2) / (2.0 * e * i_xx);

    check(sol.force_residual < 1e-12, "cantilever force residual")?;
    check(sol.moment_residual < 1e-12, "cantilever moment residual")?;
    check_rel(sol.max_bending_moment, m_exact, 1e-10, "cantilever M_max")?;
    check_rel(sol.max_deflection, d_exact, 1e-10, "cantilever d_max")?;
    check_rel(sol.max_slope, theta_exact, 1e-10, "cantilever theta_max")?;

    let tip = sol.stations.last().ok_or("missing tip station")?;
    check(tip.deflection_y < 0.0, "tip deflection must point in -y")?;
    check_rel(-tip.deflection_y, d_exact, 1e-10, "cantilever tip deflection_y")?;
    check(sol.support_slopes.first().is_some_and(|s| s.theta_mag < 1e-15), "fixed end slope must be 0")?;
    Ok(())
}

#[test]
fn textbook_simply_supported_central_load_and_couple_jump() -> Result<(), String> {
    let length = 2.0;
    let e = 200e9;
    let g = 79.3e9;
    let d: f64 = 0.05;
    let load_p = 4000.0;
    let couple_mx = 350.0;
    let i = PI * d.powi(4) / 64.0;
    let seg = BeamSegment::solid_round(0.0, length, d).map_err(|err| err.to_string())?;

    let beam_load_only = Beam1D {
        length,
        youngs_modulus: e,
        shear_modulus: g,
        segments: vec![seg],
        supports: vec![BeamSupport::Pinned { x: 0.0 }, BeamSupport::Pinned { x: length }],
        loads: vec![BeamLoad {
            x: 0.5 * length,
            force: [0.0, -load_p, 0.0],
            moment: [0.0, 0.0],
            torque: 0.0,
        }],
    };
    let sol0 = solve_beam(&beam_load_only).map_err(|err| err.to_string())?;
    let d_exact = load_p * length.powi(3) / (48.0 * e * i);
    let m_exact = load_p * length / 4.0;
    check(sol0.force_residual < 1e-12, "ss force residual")?;
    check(sol0.moment_residual < 1e-12, "ss moment residual")?;
    check_rel(sol0.max_bending_moment, m_exact, 1e-10, "ss M_max")?;
    check_rel(sol0.max_deflection, d_exact, 1e-10, "ss d_max")?;

    let beam_with_couple = Beam1D {
        loads: vec![
            BeamLoad {
                x: 0.5 * length,
                force: [0.0, -load_p, 0.0],
                moment: [couple_mx, 0.0],
                torque: 0.0,
            },
        ],
        ..beam_load_only
    };
    let sol1 = solve_beam(&beam_with_couple).map_err(|err| err.to_string())?;
    check(sol1.force_residual < 1e-12, "couple force residual")?;
    check(sol1.moment_residual < 1e-12, "couple moment residual")?;

    let mid_stations: Vec<_> = sol1
        .critical_stations
        .iter()
        .filter(|s| (s.x - 0.5 * length).abs() < 1e-9)
        .collect();
    check(mid_stations.len() == 2, "expected left and right stations at couple")?;
    let (Some(left), Some(right)) = (mid_stations.first(), mid_stations.get(1)) else {
        return Err("missing mid stations".to_owned());
    };
    let jump = right.mx - left.mx;
    check_rel(jump, couple_mx, 1e-10, "bending moment jump discontinuity")?;
    let r_a = sol1.reactions.first().ok_or("missing reaction A")?;
    let r_b = sol1.reactions.get(1).ok_or("missing reaction B")?;
    check_rel(r_a.force[1], 0.5 * load_p - couple_mx / length, 1e-10, "R_Ay with couple")?;
    check_rel(r_b.force[1], 0.5 * load_p + couple_mx / length, 1e-10, "R_By with couple")?;
    Ok(())
}

#[test]
fn textbook_cantilever_fixed_at_far_end() -> Result<(), String> {
    let length = 1.0;
    let e = 210e9;
    let g = 80e9;
    let d: f64 = 0.04;
    let p = 1000.0;
    let i = PI * d.powi(4) / 64.0;
    let seg = BeamSegment::solid_round(0.0, length, d).map_err(|err| err.to_string())?;
    let beam = Beam1D {
        length,
        youngs_modulus: e,
        shear_modulus: g,
        segments: vec![seg],
        supports: vec![BeamSupport::Fixed { x: length }],
        loads: vec![BeamLoad {
            x: 0.0,
            force: [-p, 0.0, 0.0],
            moment: [0.0, 0.0],
            torque: 0.0,
        }],
    };
    let sol = solve_beam(&beam).map_err(|err| err.to_string())?;
    check(sol.force_residual < 1e-12, "far cantilever force residual")?;
    check(sol.moment_residual < 1e-12, "far cantilever moment residual")?;
    check_rel(sol.max_deflection, p * length.powi(3) / (3.0 * e * i), 1e-10, "far cantilever d_max")?;
    check_rel(sol.max_slope, p * length.powi(2) / (2.0 * e * i), 1e-10, "far cantilever theta_max")?;
    Ok(())
}

#[test]
fn industrial_split_gearbox_shaft_iii() -> Result<(), String> {
    let span = 0.250;
    let e = 206e9;
    let g = 79.3e9;
    let torque = 527.94;
    let ft = 5008.8;
    let fr = 1823.0;

    let segments = vec![
        BeamSegment::solid_round(0.000, 0.040, 0.045).map_err(|err| err.to_string())?,
        BeamSegment::solid_round(0.040, 0.085, 0.050).map_err(|err| err.to_string())?,
        BeamSegment::solid_round(0.085, 0.165, 0.055).map_err(|err| err.to_string())?,
        BeamSegment::solid_round(0.165, 0.210, 0.050).map_err(|err| err.to_string())?,
        BeamSegment::solid_round(0.210, 0.250, 0.045).map_err(|err| err.to_string())?,
    ];

    let beam = Beam1D {
        length: span,
        youngs_modulus: e,
        shear_modulus: g,
        segments,
        supports: vec![BeamSupport::Pinned { x: 0.0 }, BeamSupport::Pinned { x: span }],
        loads: vec![BeamLoad {
            x: 0.125,
            force: [ft, fr, 0.0],
            moment: [0.0, 0.0],
            torque,
        }],
    };
    let sol = solve_beam_sampled(&beam, 201).map_err(|err| err.to_string())?;

    check(sol.force_residual < 1e-11, "shaft III force residual")?;
    check(sol.moment_residual < 1e-11, "shaft III moment residual")?;
    check(sol.torque_residual < 1e-11, "shaft III torque residual")?;

    let ra = sol.reactions.first().ok_or("missing bearing A")?;
    let rb = sol.reactions.get(1).ok_or("missing bearing B")?;
    check_rel(ra.force[0], -0.5 * ft, 1e-12, "bearing A tangential reaction")?;
    check_rel(rb.force[0], -0.5 * ft, 1e-12, "bearing B tangential reaction")?;
    check_rel(ra.force[1], -0.5 * fr, 1e-12, "bearing A radial reaction")?;
    check_rel(rb.force[1], -0.5 * fr, 1e-12, "bearing B radial reaction")?;

    let f_res = ft.hypot(fr);
    let m_max_exact = 0.25 * f_res * span;
    let m_td_exact = (m_max_exact * m_max_exact + 0.75 * torque * torque).sqrt();
    check_rel(sol.max_bending_moment, m_max_exact, 1e-12, "shaft III M_max")?;
    check_rel(sol.max_m_td, m_td_exact, 1e-12, "shaft III M_td")?;

    let d_min = min_round_diameter(sol.max_m_td, 60e6).map_err(|err| err.to_string())?;
    check(d_min < 0.048, "shaft III d_min should stay below 48 mm")?;

    let calculix_deflection_m = 0.0197e-3;
    let err_pct = (sol.max_deflection - calculix_deflection_m).abs() / calculix_deflection_m * 100.0;
    println!(
        "Split Shaft III: d_max = {:.6} mm, CalculiX = {:.6} mm, diff = {:.2}%, M_td = {:.2} N*m, d_min = {:.2} mm, max_slope = {:.6} rad",
        sol.max_deflection * 1e3,
        calculix_deflection_m * 1e3,
        err_pct,
        sol.max_m_td,
        d_min * 1e3,
        sol.max_slope,
    );
    check(err_pct < 12.0, "shaft III deflection should track CalculiX C3D10 ~0.0197 mm")?;

    for slope in &sol.support_slopes {
        check(slope.theta_mag <= 0.001, "bearing slope exceeds 0.001 rad limit")?;
    }
    Ok(())
}

#[test]
fn industrial_helical_opposite_hand_thrust_cancellation() -> Result<(), String> {
    let length = 0.300;
    let e = 206e9;
    let g = 79.3e9;
    let f_axial = 963.0;
    let pitch_d = 0.140;
    let couple_m = f_axial * 0.5 * pitch_d;
    let x1 = 0.080;
    let x2 = 0.220;

    let seg = BeamSegment::solid_round(0.0, length, 0.045).map_err(|err| err.to_string())?;
    let beam = Beam1D {
        length,
        youngs_modulus: e,
        shear_modulus: g,
        segments: vec![seg],
        supports: vec![BeamSupport::Pinned { x: 0.0 }, BeamSupport::Pinned { x: length }],
        loads: vec![
            BeamLoad {
                x: x1,
                force: [2000.0, -750.0, f_axial],
                moment: [couple_m, 0.0],
                torque: 140.0,
            },
            BeamLoad {
                x: x2,
                force: [2000.0, -750.0, -f_axial],
                moment: [-couple_m, 0.0],
                torque: -140.0,
            },
        ],
    };

    let sol = solve_beam(&beam).map_err(|err| err.to_string())?;
    check(sol.force_residual < 1e-11, "helical force residual")?;
    check(sol.moment_residual < 1e-11, "helical moment residual")?;
    check(sol.torque_residual < 1e-11, "helical torque residual")?;

    let ra = sol.reactions.first().ok_or("missing bearing A")?;
    let rb = sol.reactions.get(1).ok_or("missing bearing B")?;
    check(ra.force[2].abs() < 1e-12, "net axial bearing thrust must cancel to zero")?;
    check(rb.force[2].abs() < 1e-12, "non-locating bearing axial thrust must be zero")?;
    check(ra.torque.abs() < 1e-12, "balanced torque reaction must be zero")?;

    let at_x1: Vec<_> = sol
        .critical_stations
        .iter()
        .filter(|s| (s.x - x1).abs() < 1e-9)
        .collect();
    check(at_x1.len() == 2, "expected moment jump at helical gear 1")?;
    if let (Some(l), Some(r)) = (at_x1.first(), at_x1.get(1)) {
        check_rel(r.mx - l.mx, couple_m, 1e-10, "gear 1 axial thrust couple jump")?;
        check_rel(r.axial - l.axial, -f_axial, 1e-10, "gear 1 axial force jump")?;
    }

    let at_x2: Vec<_> = sol
        .critical_stations
        .iter()
        .filter(|s| (s.x - x2).abs() < 1e-9)
        .collect();
    check(at_x2.len() == 2, "expected moment jump at helical gear 2")?;
    if let (Some(l), Some(r)) = (at_x2.first(), at_x2.get(1)) {
        check_rel(r.mx - l.mx, -couple_m, 1e-10, "gear 2 axial thrust couple jump")?;
        check_rel(r.axial - l.axial, f_axial, 1e-10, "gear 2 axial force cancellation")?;
    }

    let far_right = sol.critical_stations.last().ok_or("missing end station")?;
    check(far_right.axial.abs() < 1e-12, "axial force must return to zero past gear 2")?;
    check(far_right.torque.abs() < 1e-12, "torque must return to zero past gear 2")?;
    Ok(())
}

#[test]
fn rejects_invalid_beam_models() {
    let seg = BeamSegment::solid_round(0.0, 0.5, 0.04);
    assert!(seg.is_ok());
    let Ok(valid_seg) = seg else {
        return;
    };

    let gap_beam = Beam1D {
        length: 1.0,
        youngs_modulus: 200e9,
        shear_modulus: 80e9,
        segments: vec![valid_seg],
        supports: vec![BeamSupport::Fixed { x: 0.0 }],
        loads: vec![],
    };
    assert!(matches!(solve_beam(&gap_beam), Err(PhysicsError::InvalidParameter { .. })));

    let no_support = Beam1D {
        length: 0.5,
        youngs_modulus: 200e9,
        shear_modulus: 80e9,
        segments: vec![valid_seg],
        supports: vec![],
        loads: vec![],
    };
    assert!(matches!(solve_beam(&no_support), Err(PhysicsError::InvalidParameter { .. })));
}
