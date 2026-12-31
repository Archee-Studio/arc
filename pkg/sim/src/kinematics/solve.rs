use std::f64::consts::TAU;

use crate::algebraic::{LmOptions, solve_lm, solve_lm_from};
use crate::kinematics::constraints::{
    belt_geometry, crank_slider_system, four_bar_exact, four_bar_system, grashof_crank_rocker,
    radial_hub_system, stephenson_valve_x,
};
use crate::kinematics::{MechanismReport, MechanismSpec, StepState};

const BIND_LOW_DEG: f64 = 40.0;
const BIND_HIGH_DEG: f64 = 140.0;

fn kin_opts() -> LmOptions {
    LmOptions {
        tol: 1e-9,
        max_iter: 120,
        initial_lambda: 1e-4,
        fd_step: 1e-7,
        rank_tol: 1e-8,
    }
}

fn periodic_extrema(vals: &[f64], dtheta: f64) -> (f64, f64) {
    let n = vals.len();
    if n < 3 || dtheta <= 1e-12 {
        return (0.0, 0.0);
    }
    let mut vmax = 0.0_f64;
    let mut amax = 0.0_f64;
    for i in 0..n {
        let prev = vals.get((i + n - 1) % n).copied().unwrap_or(0.0);
        let cur = vals.get(i).copied().unwrap_or(0.0);
        let next = vals.get((i + 1) % n).copied().unwrap_or(0.0);
        vmax = vmax.max(((next - prev) / (2.0 * dtheta)).abs());
        amax = amax.max(((next - 2.0 * cur + prev) / (dtheta * dtheta)).abs());
    }
    (vmax, amax)
}

fn empty_report(spec: &MechanismSpec, steps_total: usize) -> MechanismReport {
    MechanismReport {
        name: spec.name().to_owned(),
        joint: spec.joint_kind(),
        passed: false,
        steps_total,
        steps_converged: 0,
        mechanism_dof: 1,
        grashof_ok: true,
        stroke_mm: 0.0,
        cylinder_strokes_mm: Vec::new(),
        max_obliquity_deg: 0.0,
        min_transmission_deg: 90.0,
        max_transmission_deg: 90.0,
        max_velocity_mm_per_rad: 0.0,
        max_accel_mm_per_rad2: 0.0,
        slot_clearance_mm: None,
        belt: None,
        states: Vec::new(),
        issues: Vec::new(),
    }
}

fn solve_crank_slider(spec: &MechanismSpec, r: f64, rod: f64, offset: f64, n_steps: usize) -> MechanismReport {
    let mut rep = empty_report(spec, n_steps);
    if rod <= 0.0 || r < 0.0 || r + offset.abs() >= rod {
        rep.issues.push("invalid crank-slider geometry (r + |offset| >= L)".to_owned());
        return rep;
    }
    let opts = kin_opts();
    let mut prev: Option<Vec<f64>> = None;
    let mut xs = Vec::with_capacity(n_steps);
    for k in 0..n_steps {
        let ku = u32::try_from(k).map_or(0.0, f64::from);
        let nu = u32::try_from(n_steps).map_or(1.0, f64::from);
        let theta = TAU * ku / nu;
        let Some((vars, cs)) = crank_slider_system(r, rod, offset, theta, prev.as_deref()) else {
            rep.issues.push(format!("crank-slider singular at {:.1} deg", theta.to_degrees()));
            continue;
        };
        let solved = match prev.as_deref() {
            Some(g) => solve_lm_from(&vars, g, &cs, &opts),
            None => solve_lm(&vars, &cs, &opts),
        };
        let Ok(sr) = solved else {
            rep.issues.push(format!("solver error at {:.1} deg", theta.to_degrees()));
            continue;
        };
        let beta = sr.values.first().copied().unwrap_or(0.0);
        let s = sr.values.get(1).copied().unwrap_or(0.0);
        if sr.converged {
            rep.steps_converged = rep.steps_converged.saturating_add(1);
            prev = Some(sr.values.clone());
        } else {
            rep.issues.push(format!("unconverged at {:.1} deg", theta.to_degrees()));
        }
        rep.max_obliquity_deg = rep.max_obliquity_deg.max(beta.abs().to_degrees());
        let mu = (std::f64::consts::FRAC_PI_2 - beta.abs()).abs();
        let md = mu.to_degrees();
        rep.min_transmission_deg = rep.min_transmission_deg.min(md);
        rep.max_transmission_deg = rep.max_transmission_deg.max(md);
        xs.push(s);
        rep.states.push(StepState {
            theta_rad: theta,
            converged: sr.converged,
            residual_inf: sr.residual_inf,
            displacement_mm: s,
            secondary_mm: 0.0,
            obliquity_rad: beta,
            transmission_rad: mu,
            values: sr.values,
        });
    }
    if let (Some(lo), Some(hi)) = (
        xs.iter().copied().reduce(f64::min),
        xs.iter().copied().reduce(f64::max),
    ) {
        rep.stroke_mm = hi - lo;
    }
    let dtheta = TAU / u32::try_from(n_steps).map_or(1.0, f64::from);
    (rep.max_velocity_mm_per_rad, rep.max_accel_mm_per_rad2) = periodic_extrema(&xs, dtheta);
    rep.passed = rep.steps_converged == n_steps && rep.issues.is_empty();
    rep
}

fn solve_scotch_yoke(
    spec: &MechanismSpec,
    r: f64,
    phase: f64,
    slide_thick: f64,
    slot_width: f64,
    n_steps: usize,
) -> MechanismReport {
    let mut rep = empty_report(spec, n_steps);
    let clearance = slot_width - slide_thick;
    rep.slot_clearance_mm = Some(clearance);
    if r <= 0.0 {
        rep.issues.push("scotch yoke crank radius must be > 0".to_owned());
        return rep;
    }
    if clearance <= 0.0 {
        rep.issues.push(format!("scotch yoke slot interference: {clearance:.3} mm"));
    }
    let mut xs = Vec::with_capacity(n_steps);
    for k in 0..n_steps {
        let theta = TAU * u32::try_from(k).map_or(0.0, f64::from) / u32::try_from(n_steps).map_or(1.0, f64::from);
        let xp = r * theta.cos();
        let xd = r * (theta + phase).cos();
        let ys = r * theta.sin();
        xs.push(xp);
        rep.steps_converged = rep.steps_converged.saturating_add(1);
        rep.states.push(StepState {
            theta_rad: theta,
            converged: true,
            residual_inf: 0.0,
            displacement_mm: xp,
            secondary_mm: xd,
            obliquity_rad: 0.0,
            transmission_rad: std::f64::consts::FRAC_PI_2,
            values: vec![xp, xd, ys],
        });
    }
    rep.stroke_mm = 2.0 * r;
    let dtheta = TAU / u32::try_from(n_steps).map_or(1.0, f64::from);
    (rep.max_velocity_mm_per_rad, rep.max_accel_mm_per_rad2) = periodic_extrema(&xs, dtheta);
    rep.passed = rep.issues.is_empty() && clearance > 0.0;
    rep
}

fn solve_four_bar(
    spec: &MechanismSpec,
    l1: f64,
    l2: f64,
    l3: f64,
    l4: f64,
    elbow_up: bool,
    n_steps: usize,
) -> MechanismReport {
    let mut rep = empty_report(spec, n_steps);
    rep.grashof_ok = grashof_crank_rocker(l1, l2, l3, l4);
    rep.min_transmission_deg = 180.0;
    rep.max_transmission_deg = 0.0;
    let opts = kin_opts();
    let mut prev: Option<Vec<f64>> = None;
    let mut xs = Vec::with_capacity(n_steps);
    for k in 0..n_steps {
        let theta = TAU * u32::try_from(k).map_or(0.0, f64::from) / u32::try_from(n_steps).map_or(1.0, f64::from);
        let Some((_, _, mu)) = four_bar_exact(l1, l2, l3, l4, theta, elbow_up) else {
            rep.issues.push(format!("4-bar lock/toggle at {:.1} deg", theta.to_degrees()));
            continue;
        };
        let Some((vars, cs)) = four_bar_system(l1, l2, l3, l4, theta, elbow_up, prev.as_deref()) else {
            continue;
        };
        let Ok(sr) = (match prev.as_deref() {
            Some(g) => solve_lm_from(&vars, g, &cs, &opts),
            None => solve_lm(&vars, &cs, &opts),
        }) else {
            continue;
        };
        let t4 = sr.values.get(1).copied().unwrap_or(0.0);
        let mu_deg = mu.to_degrees();
        rep.min_transmission_deg = rep.min_transmission_deg.min(mu_deg);
        rep.max_transmission_deg = rep.max_transmission_deg.max(mu_deg);
        if sr.converged {
            rep.steps_converged = rep.steps_converged.saturating_add(1);
            prev = Some(sr.values.clone());
        } else {
            rep.issues.push(format!("4-bar unconverged at {:.1} deg", theta.to_degrees()));
        }
        let arc_mm = l4 * t4;
        xs.push(arc_mm);
        rep.states.push(StepState {
            theta_rad: theta,
            converged: sr.converged,
            residual_inf: sr.residual_inf,
            displacement_mm: arc_mm,
            secondary_mm: t4.to_degrees(),
            obliquity_rad: sr.values.first().copied().unwrap_or(0.0),
            transmission_rad: mu,
            values: sr.values,
        });
    }
    if let (Some(lo), Some(hi)) = (
        xs.iter().copied().reduce(f64::min),
        xs.iter().copied().reduce(f64::max),
    ) {
        rep.stroke_mm = hi - lo;
    }
    if rep.min_transmission_deg < BIND_LOW_DEG || rep.max_transmission_deg > BIND_HIGH_DEG {
        rep.issues.push(format!(
            "transmission angle out of [40,140] deg: {:.1}..{:.1}",
            rep.min_transmission_deg, rep.max_transmission_deg
        ));
    }
    let dtheta = TAU / u32::try_from(n_steps).map_or(1.0, f64::from);
    (rep.max_velocity_mm_per_rad, rep.max_accel_mm_per_rad2) = periodic_extrema(&xs, dtheta);
    rep.passed = rep.grashof_ok && rep.steps_converged == n_steps && rep.issues.is_empty();
    rep
}

fn solve_radial_hub(
    spec: &MechanismSpec,
    crank_r: f64,
    hub_r: f64,
    rod_l: f64,
    angles: &[f64],
    master_keyed: bool,
    n_steps: usize,
) -> MechanismReport {
    let mut rep = empty_report(spec, n_steps);
    let opts = kin_opts();
    let n_cyl = angles.len();
    let mut mins = vec![f64::INFINITY; n_cyl];
    let mut maxs = vec![f64::NEG_INFINITY; n_cyl];
    let mut prev: Option<Vec<f64>> = None;
    let mut max_dof = 1_usize;
    let mut xs0 = Vec::with_capacity(n_steps);
    for k in 0..n_steps {
        let theta = TAU * u32::try_from(k).map_or(0.0, f64::from) / u32::try_from(n_steps).map_or(1.0, f64::from);
        let Some((vars, cs)) = radial_hub_system(crank_r, hub_r, rod_l, angles, master_keyed, theta, prev.as_deref()) else {
            rep.issues.push("invalid radial hub parameters".to_owned());
            return rep;
        };
        let Ok(sr) = (match prev.as_deref() {
            Some(g) => solve_lm_from(&vars, g, &cs, &opts),
            None => solve_lm(&vars, &cs, &opts),
        }) else {
            rep.issues.push(format!("radial solver error at {:.1} deg", theta.to_degrees()));
            continue;
        };
        max_dof = max_dof.max(1 + sr.dof);
        if sr.converged {
            rep.steps_converged = rep.steps_converged.saturating_add(1);
            prev = Some(sr.values.clone());
        } else {
            rep.issues.push(format!("radial unconverged at {:.1} deg", theta.to_degrees()));
        }
        for c in 0..n_cyl {
            let sc = sr.values.get(2 + 2 * c).copied().unwrap_or(0.0);
            if let Some(m) = mins.get_mut(c) { *m = m.min(sc); }
            if let Some(m) = maxs.get_mut(c) { *m = m.max(sc); }
            let bc = sr.values.get(1 + 2 * c).copied().unwrap_or(0.0) - angles.get(c).copied().unwrap_or(0.0);
            rep.max_obliquity_deg = rep.max_obliquity_deg.max(bc.abs().to_degrees());
        }
        let s0 = sr.values.get(2).copied().unwrap_or(0.0);
        xs0.push(s0);
        rep.states.push(StepState {
            theta_rad: theta,
            converged: sr.converged,
            residual_inf: sr.residual_inf,
            displacement_mm: s0,
            secondary_mm: sr.values.first().copied().unwrap_or(0.0).to_degrees(),
            obliquity_rad: sr.values.get(1).copied().unwrap_or(0.0),
            transmission_rad: std::f64::consts::FRAC_PI_2,
            values: sr.values,
        });
    }
    rep.mechanism_dof = max_dof;
    if max_dof > 1 {
        rep.issues.push(format!("under-constrained radial hub (dof={max_dof}; add master-rod key constraint)"));
    }
    rep.cylinder_strokes_mm = mins.iter().zip(&maxs).map(|(a, b)| b - a).collect();
    rep.stroke_mm = rep.cylinder_strokes_mm.first().copied().unwrap_or(0.0);
    let dtheta = TAU / u32::try_from(n_steps).map_or(1.0, f64::from);
    (rep.max_velocity_mm_per_rad, rep.max_accel_mm_per_rad2) = periodic_extrema(&xs0, dtheta);
    rep.passed = rep.steps_converged == n_steps && max_dof == 1;
    rep
}

fn solve_belt(spec: &MechanismSpec, n_steps: usize) -> MechanismReport {
    let mut rep = empty_report(spec, n_steps);
    let MechanismSpec::VBeltDrive {
        driver_d_mm,
        driven_d_mm,
        dx_mm,
        dz_mm,
        groove_angle_deg,
        friction_mu,
        slip,
        ..
    } = spec
    else {
        return rep;
    };
    let Some(bg) = belt_geometry(
        *driver_d_mm,
        *driven_d_mm,
        *dx_mm,
        *dz_mm,
        *groove_angle_deg,
        *friction_mu,
        *slip,
    ) else {
        rep.issues.push("invalid ISO 4184 V-belt geometry".to_owned());
        return rep;
    };
    if !bg.wrap_ok {
        rep.issues.push(format!("small pulley wrap angle {:.1} deg < 120 deg", bg.wrap_small_deg));
    }
    rep.min_transmission_deg = bg.wrap_small_deg;
    rep.max_transmission_deg = bg.wrap_large_rad.to_degrees();
    rep.steps_converged = n_steps;
    rep.belt = Some(bg);
    rep.passed = rep.issues.is_empty();
    rep
}

fn solve_stephenson(spec: &MechanismSpec, n_steps: usize) -> MechanismReport {
    let mut rep = empty_report(spec, n_steps);
    let MechanismSpec::StephensonLink {
        eccentric_r_mm,
        advance_rad,
        ecc_rod_mm,
        link_chord_mm,
        link_arc_r_mm,
        notch,
        ..
    } = spec
    else {
        return rep;
    };
    let mut xs = Vec::with_capacity(n_steps);
    for k in 0..n_steps {
        let theta = TAU * u32::try_from(k).map_or(0.0, f64::from) / u32::try_from(n_steps).map_or(1.0, f64::from);
        let Some((xv, slip)) = stephenson_valve_x(
            *eccentric_r_mm,
            *advance_rad,
            *ecc_rod_mm,
            *link_chord_mm,
            *link_arc_r_mm,
            *notch,
            theta,
        ) else {
            rep.issues.push("invalid Stephenson link geometry".to_owned());
            return rep;
        };
        xs.push(xv);
        rep.steps_converged = rep.steps_converged.saturating_add(1);
        rep.states.push(StepState {
            theta_rad: theta,
            converged: true,
            residual_inf: 0.0,
            displacement_mm: xv,
            secondary_mm: slip,
            obliquity_rad: 0.0,
            transmission_rad: std::f64::consts::FRAC_PI_2,
            values: vec![xv, slip],
        });
    }
    if let (Some(lo), Some(hi)) = (
        xs.iter().copied().reduce(f64::min),
        xs.iter().copied().reduce(f64::max),
    ) {
        rep.stroke_mm = hi - lo;
    }
    let dtheta = TAU / u32::try_from(n_steps).map_or(1.0, f64::from);
    (rep.max_velocity_mm_per_rad, rep.max_accel_mm_per_rad2) = periodic_extrema(&xs, dtheta);
    rep.passed = rep.steps_converged == n_steps && rep.issues.is_empty();
    rep
}

#[must_use]
pub fn solve_mechanism(spec: &MechanismSpec, n_steps: usize) -> MechanismReport {
    let steps = n_steps.max(12);
    match spec {
        MechanismSpec::CrankSlider { crank_r_mm, rod_len_mm, offset_mm, .. } => {
            solve_crank_slider(spec, *crank_r_mm, *rod_len_mm, *offset_mm, steps)
        }
        MechanismSpec::ScotchYoke { crank_r_mm, phase_offset_rad, slide_thick_mm, slot_width_mm, .. } => {
            solve_scotch_yoke(spec, *crank_r_mm, *phase_offset_rad, *slide_thick_mm, *slot_width_mm, steps)
        }
        MechanismSpec::FourBar { ground_mm, crank_mm, coupler_mm, rocker_mm, elbow_up, .. } => {
            solve_four_bar(spec, *ground_mm, *crank_mm, *coupler_mm, *rocker_mm, *elbow_up, steps)
        }
        MechanismSpec::RadialHub { crank_throw_mm, hub_radius_mm, rod_len_mm, cyl_angles_rad, master_keyed, .. } => {
            solve_radial_hub(spec, *crank_throw_mm, *hub_radius_mm, *rod_len_mm, cyl_angles_rad, *master_keyed, steps)
        }
        MechanismSpec::VBeltDrive { .. } => solve_belt(spec, steps),
        MechanismSpec::StephensonLink { .. } => solve_stephenson(spec, steps),
    }
}

#[must_use]
pub fn solve_all(specs: &[MechanismSpec], n_steps: usize) -> Vec<MechanismReport> {
    specs.iter().map(|s| solve_mechanism(s, n_steps)).collect()
}
