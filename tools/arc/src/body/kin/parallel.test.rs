use std::f64::consts::PI;

use super::{
    ActuatorSpec, AssemblyMode, Delta4Config, Delta4Pose, DeltaConfig, DeltaMassProps,
    DeltaSweepSpec, DynamicsModel, FiveBarConfig, FourBarConfig, GrashofClass, MultiWaypointTraj,
    ParallelMechanism, PointToPointTraj, SingularityKind, StewartConfig, TimeProfile,
    analyze_delta_jacobian, delta_inverse_dynamics, delta_joint_kinematics,
    evaluate_delta_trajectory, fk_delta3, fk_delta3_cached, fk_delta4, fk_five_bar, fk_stewart,
    ik_delta3, ik_delta3_cached, ik_delta4, ik_five_bar, ik_stewart, size_delta_actuator,
    solve_four_bar, stewart_inverse_jacobian, svd_3x3_singular_values, sweep_delta_kernel,
    sweep_delta_workspace,
};
use crate::body::kin::so3::{Mat3, Se3, norm3, sub3};

const DEG: f64 = PI / 180.0;

macro_rules! check {
    ($cond:expr, $msg:expr $(,)?) => {
        if $cond {
            Ok::<(), Box<dyn std::error::Error>>(())
        } else {
            let msg: String = $msg;
            Err(Box::<dyn std::error::Error>::from(msg))
        }
    };
}

fn small_delta() -> DeltaConfig {
    DeltaConfig::symmetric(0.347, 0.1206, 0.4075, 1.000, -45.0 * DEG, 70.0 * DEG)
}

fn small_mass() -> DeltaMassProps {
    let l1 = 0.4075_f64;
    let m_arm = 6.912_f64;
    DeltaMassProps {
        platform_mass_kg: 4.214,
        payload_mass_kg: 2.0,
        forearm_rod_mass_kg: 0.348,
        forearm_joint_mass_kg: 0.325,
        bicep_mass_kg: m_arm,
        bicep_inertia_kgm2: (1.0 / 3.0) * m_arm * l1 * l1,
        bicep_com_m: 0.5 * l1,
        gravity_mps2: 9.81,
    }
}

#[test]
fn delta_fk_ik_roundtrip_workspace_grid() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = small_delta();
    let cache = cfg.validate()?;
    let mut max_err = 0.0_f64;
    let mut tested = 0_usize;
    for iz in 0..7 {
        let z = -1.05 + f64::from(iz) * 0.04;
        for iy in -4..=4 {
            let y = f64::from(iy) * 0.08;
            for ix in -4..=4 {
                let x = f64::from(ix) * 0.08;
                let p = [x, y, z];
                if x * x + y * y > 0.38 * 0.38 {
                    continue;
                }
                let th = ik_delta3_cached(&cache, p)?;
                let p_back = fk_delta3_cached(&cache, th)?;
                let err = norm3(sub3(p, p_back));
                if err > max_err {
                    max_err = err;
                }
                tested += 1;
            }
        }
    }
    check!(
        tested >= 300,
        format!("expected >=300 grid points, got {tested}")
    )?;
    check!(
        max_err < 1e-12,
        format!("max FK(IK(p)) error {max_err:e} m")
    )?;
    let home = [0.0, 0.0, -0.925];
    let th_home = ik_delta3(&cfg, home)?;
    let p_home = fk_delta3(&cfg, th_home)?;
    check!(norm3(sub3(home, p_home)) < 1e-14, "home roundtrip".into())?;
    check!((th_home[0] - th_home[1]).abs() < 1e-14, "sym 0-1".into())?;
    check!((th_home[1] - th_home[2]).abs() < 1e-14, "sym 1-2".into())?;
    Ok(())
}

#[test]
fn delta_jacobian_matches_finite_difference() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = small_delta();
    let cache = cfg.validate()?;
    let poses = [
        [0.0, 0.0, -0.925],
        [0.25, -0.15, -0.88],
        [-0.30, 0.12, -1.00],
        [0.10, 0.28, -0.82],
    ];
    let eps = 1e-7_f64;
    for p in poses {
        let th = ik_delta3_cached(&cache, p)?;
        let jac = analyze_delta_jacobian(&cache, p, th);
        check!(
            jac.singularity == SingularityKind::None,
            "non-singular".into()
        )?;
        check!(
            jac.condition_number.is_finite() && jac.condition_number >= 1.0,
            format!("bad cond {}", jac.condition_number),
        )?;
        check!(
            jac.singular_values[0] >= jac.singular_values[1],
            "sv order 0-1".into()
        )?;
        check!(
            jac.singular_values[1] >= jac.singular_values[2],
            "sv order 1-2".into()
        )?;
        for col in 0..3 {
            let mut th_p = th;
            let mut th_m = th;
            if let Some(v) = th_p.get_mut(col) {
                *v += eps;
            }
            if let Some(v) = th_m.get_mut(col) {
                *v -= eps;
            }
            let pp = fk_delta3_cached(&cache, th_p)?;
            let pm = fk_delta3_cached(&cache, th_m)?;
            let fd = [
                (pp[0] - pm[0]) / (2.0 * eps),
                (pp[1] - pm[1]) / (2.0 * eps),
                (pp[2] - pm[2]) / (2.0 * eps),
            ];
            let analytic = [
                jac.j_fwd[0].get(col).copied().unwrap_or(0.0),
                jac.j_fwd[1].get(col).copied().unwrap_or(0.0),
                jac.j_fwd[2].get(col).copied().unwrap_or(0.0),
            ];
            let diff = norm3(sub3(fd, analytic));
            check!(
                diff < 1e-7,
                format!("jacobian fd diff {diff:e} at col {col}")
            )?;
        }
    }
    let diag = svd_3x3_singular_values([[3.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 5.0]]);
    check!((diag[0] - 5.0).abs() < 1e-13, "svd s0".into())?;
    check!((diag[1] - 3.0).abs() < 1e-13, "svd s1".into())?;
    check!((diag[2] - 1.0).abs() < 1e-13, "svd s2".into())?;
    Ok(())
}

#[test]
fn delta_4dof_and_workspace_sweep() -> Result<(), Box<dyn std::error::Error>> {
    let base = small_delta();
    let d4 = Delta4Config {
        base,
        yaw_min: -PI,
        yaw_max: PI,
    };
    let mech = ParallelMechanism::Delta4(d4);
    check!(mech.dof() == 4, "delta4 dof".into())?;
    mech.validate()?;
    let pose = Delta4Pose {
        pos: [0.2, -0.15, -0.9],
        yaw: 1.1,
    };
    let joints = ik_delta4(&d4, pose)?;
    let back = fk_delta4(&d4, joints)?;
    check!(norm3(sub3(pose.pos, back.pos)) < 1e-13, "delta4 pos".into())?;
    check!((pose.yaw - back.yaw).abs() < 1e-14, "delta4 yaw".into())?;
    check!(
        ik_delta4(
            &d4,
            Delta4Pose {
                pos: [0.0, 0.0, -0.925],
                yaw: 4.0,
            },
        )
        .is_err(),
        "delta4 yaw limit".into(),
    )?;
    let cache = base.validate()?;
    let spec = DeltaSweepSpec {
        x_min: -0.4,
        x_max: 0.4,
        y_min: -0.4,
        y_max: 0.4,
        z_min: -1.05,
        z_max: -0.80,
        nx: 9,
        ny: 9,
        nz: 5,
        max_cond: 12.0,
    };
    let env = sweep_delta_workspace(&cache, &spec)?;
    let sum = sweep_delta_kernel(&cache, &spec)?;
    check!(env.total_samples == 405, "sweep total".into())?;
    check!(
        env.reachable_samples == sum.reachable_samples,
        "sweep parity".into()
    )?;
    check!(
        env.reachable_samples > 150,
        format!("reachable {}", env.reachable_samples)
    )?;
    check!(env.min_transmission_deg >= 30.0, "min transmission".into())?;
    Ok(())
}

#[test]
fn stewart_6dof_fk_ik_and_jacobian() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = StewartConfig::hexapod(0.50, 0.30, 18.0, 22.0, 0.40, 1.10);
    let mech = ParallelMechanism::Stewart6(Box::new(cfg));
    check!(mech.dof() == 6, "stewart dof".into())?;
    mech.validate()?;
    let poses = [
        Se3::from_translation([0.0, 0.0, 0.65]),
        Se3::from_axis_angle([0.2, 0.9, 0.1], 0.18, [0.06, -0.05, 0.68]),
        Se3::from_axis_angle([-0.6, 0.3, 0.7], 0.22, [-0.08, 0.07, 0.60]),
    ];
    let guess = Se3::from_translation([0.0, 0.0, 0.62]);
    for target in poses {
        let legs = ik_stewart(&cfg, &target)?;
        let solved = fk_stewart(&cfg, legs, &guess, 40, 1e-12)?;
        let pos_err = norm3(sub3(target.pos, solved.pos));
        check!(pos_err < 1e-9, format!("stewart pos err {pos_err:e}"))?;
        let rot_diff = target.rot.transpose().mul(&solved.rot);
        let trace_err = (rot_diff.trace() - 3.0).abs();
        check!(
            trace_err < 1e-12,
            format!("stewart rot trace err {trace_err:e}")
        )?;
        let jac = stewart_inverse_jacobian(&cfg, &target)?;
        check!(jac.det.abs() > 1e-4, "stewart det".into())?;
        check!(jac.condition_number.is_finite(), "stewart cond".into())?;
        let eps = 1e-7_f64;
        for axis in 0..3 {
            let mut dp = [0.0; 3];
            if let Some(slot) = dp.get_mut(axis) {
                *slot = eps;
            }
            let p_plus = Se3 {
                rot: target.rot,
                pos: [
                    target.pos[0] + dp[0],
                    target.pos[1] + dp[1],
                    target.pos[2] + dp[2],
                ],
            };
            let p_minus = Se3 {
                rot: target.rot,
                pos: [
                    target.pos[0] - dp[0],
                    target.pos[1] - dp[1],
                    target.pos[2] - dp[2],
                ],
            };
            let lp = ik_stewart(&cfg, &p_plus)?;
            let lm = ik_stewart(&cfg, &p_minus)?;
            for leg in 0..6 {
                let fd = (lp.get(leg).copied().unwrap_or(0.0)
                    - lm.get(leg).copied().unwrap_or(0.0))
                    / (2.0 * eps);
                let an = jac
                    .j_inv
                    .get(leg)
                    .and_then(|r| r.get(axis))
                    .copied()
                    .unwrap_or(0.0);
                check!((fd - an).abs() < 1e-7, format!("stewart j fd {leg},{axis}"))?;
            }
        }
    }
    let bad = Se3 {
        rot: Mat3::identity(),
        pos: [0.0, 0.0, 2.0],
    };
    check!(
        ik_stewart(&cfg, &bad).is_err(),
        "unreachable stewart pose".into()
    )?;
    Ok(())
}

#[test]
fn planar_four_bar_and_five_bar_closure() -> Result<(), Box<dyn std::error::Error>> {
    let four = FourBarConfig {
        ground: 0.40,
        crank: 0.12,
        coupler: 0.36,
        rocker: 0.30,
        min_transmission_deg: 20.0,
    };
    check!(
        four.grashof() == GrashofClass::CrankRocker,
        "grashof class".into()
    )?;
    for deg in [0.0_f64, 45.0, 90.0, 150.0, 240.0, 315.0] {
        let st = solve_four_bar(&four, deg * DEG, AssemblyMode::Open)?;
        check!(st.closure_err < 1e-13, "four-bar closure".into())?;
        check!(st.transmission_deg >= 20.0, "four-bar transmission".into())?;
    }
    let five = FiveBarConfig {
        base_left: [-0.15, 0.0],
        base_right: [0.15, 0.0],
        link1_left: 0.25,
        link2_left: 0.30,
        link1_right: 0.25,
        link2_right: 0.30,
        min_transmission_deg: 15.0,
    };
    let mech = ParallelMechanism::FiveBar(five);
    check!(mech.dof() == 2, "five-bar dof".into())?;
    mech.validate()?;
    let target = [0.02, 0.36];
    let ik = ik_five_bar(&five, target, AssemblyMode::Open, AssemblyMode::Crossed)?;
    check!(ik.closure_err < 1e-13, "five-bar ik closure".into())?;
    let fk = fk_five_bar(&five, ik.theta_left, ik.theta_right, AssemblyMode::Open)?;
    let ee_err = (fk.end_effector[0] - target[0]).hypot(fk.end_effector[1] - target[1]);
    check!(ee_err < 1e-12, format!("five-bar closure err {ee_err:e}"))?;
    check!(fk.transmission_deg >= 15.0, "five-bar transmission".into())?;
    Ok(())
}

#[test]
fn quintic_and_septic_endpoint_clamping() -> Result<(), Box<dyn std::error::Error>> {
    let q = PointToPointTraj {
        start: [0.3, 0.0, -1.0],
        goal: [-0.3, 0.1, -0.82],
        duration: 0.6,
        profile: TimeProfile::QuinticMinJerk,
    };
    let before = q.sample(-0.25)?;
    check!(
        norm3(sub3(before.pos, q.start)) < 1e-15,
        "q before pos".into()
    )?;
    check!(norm3(before.vel) < 1e-15, "q before vel".into())?;
    check!(norm3(before.acc) < 1e-15, "q before acc".into())?;
    let after = q.sample(1.25)?;
    check!(norm3(sub3(after.pos, q.goal)) < 1e-15, "q after pos".into())?;
    check!(norm3(after.vel) < 1e-15, "q after vel".into())?;
    check!(norm3(after.acc) < 1e-15, "q after acc".into())?;
    let end_eps = q.sample(q.duration - 1e-9)?;
    check!(norm3(end_eps.vel) < 1e-12, "q end vel".into())?;
    check!(norm3(end_eps.acc) < 1e-6, "q end acc".into())?;

    let s = PointToPointTraj {
        profile: TimeProfile::SepticMinSnap,
        ..q
    };
    let s_start = s.sample(1e-9)?;
    let s_end = s.sample(s.duration - 1e-9)?;
    check!(norm3(s_start.vel) < 1e-12, "s start vel".into())?;
    check!(norm3(s_start.acc) < 1e-10, "s start acc".into())?;
    check!(norm3(s_start.jerk) < 1e-5, "s start jerk".into())?;
    check!(norm3(s_end.vel) < 1e-12, "s end vel".into())?;
    check!(norm3(s_end.acc) < 1e-10, "s end acc".into())?;
    check!(norm3(s_end.jerk) < 1e-5, "s end jerk".into())?;
    let s_after = s.sample(s.duration + 0.5)?;
    check!(
        norm3(sub3(s_after.pos, s.goal)) < 1e-15,
        "s after pos".into()
    )?;
    check!(norm3(s_after.snap) < 1e-15, "s after snap".into())?;

    let mw = MultiWaypointTraj {
        waypoints: vec![
            [0.3, 0.0, -1.0],
            [0.3, 0.0, -0.82],
            [-0.3, 0.0, -0.82],
            [-0.3, 0.0, -1.0],
        ],
        segment_durations: vec![0.30, 0.60, 0.30],
        profile: TimeProfile::QuinticMinJerk,
    };
    let clamped = mw.sample(99.0)?;
    check!((clamped.t - 1.2).abs() < 1e-15, "mw clamp t".into())?;
    check!(
        norm3(sub3(clamped.pos, [-0.3, 0.0, -1.0])) < 1e-15,
        "mw clamp pos".into()
    )?;
    Ok(())
}

#[test]
fn delta_codourey_static_gravity_and_sizing() -> Result<(), Box<dyn std::error::Error>> {
    let cfg = small_delta();
    let cache = cfg.validate()?;
    let mass = small_mass();
    let actuator = ActuatorSpec {
        ratio: 55.0,
        motor_inertia_kgm2: 2.18e-4,
        peak_torque_nm: 230.0,
        continuous_torque_nm: 110.0,
        max_output_rpm: 88.0,
        safety_factor: 1.5,
    };
    let p0 = [0.12, -0.08, -0.92];
    let static_sample = PointToPointTraj {
        start: p0,
        goal: p0,
        duration: 1.0,
        profile: TimeProfile::QuinticMinJerk,
    }
    .sample(0.0)?;
    let dyn_stat = delta_inverse_dynamics(
        &cache,
        &mass,
        actuator.reflected_inertia_kgm2(),
        DynamicsModel::PlatformLumped,
        &static_sample,
    )?;
    let mut net_z = 0.0_f64;
    for (f_val, &th) in dyn_stat
        .forearm_pair_forces_n
        .iter()
        .zip(dyn_stat.theta.iter())
    {
        let st = th.sin();
        let lz = (p0[2] - (-cfg.bicep_len * st)) / cfg.forearm_len;
        net_z += f_val * lz;
    }
    let expected_z = mass.effective_tcp_mass_kg() * mass.gravity_mps2;
    check!(
        (net_z - expected_z).abs() < 1e-11,
        format!("net_z {net_z} vs {expected_z}")
    )?;

    let eps = 1e-7_f64;
    let m_ee = mass.effective_tcp_mass_kg();
    for j in 0..3 {
        let mut tp = dyn_stat.theta;
        let mut tm = dyn_stat.theta;
        if let Some(v) = tp.get_mut(j) {
            *v += eps;
        }
        if let Some(v) = tm.get_mut(j) {
            *v -= eps;
        }
        let zp = fk_delta3_cached(&cache, tp)?[2];
        let zm = fk_delta3_cached(&cache, tm)?[2];
        let du_ee = m_ee * mass.gravity_mps2 * (zp - zm) / (2.0 * eps);
        let th_j = dyn_stat.theta.get(j).copied().unwrap_or(0.0);
        let du_arm = -mass.bicep_mass_kg * mass.gravity_mps2 * mass.bicep_com_m * th_j.cos();
        let t_ee = dyn_stat.torque_static_ee_nm.get(j).copied().unwrap_or(0.0);
        let t_arm = dyn_stat.torque_static_arm_nm.get(j).copied().unwrap_or(0.0);
        check!(
            (t_ee - du_ee).abs() < 1e-6,
            format!("t_ee {t_ee} vs {du_ee}")
        )?;
        check!(
            (t_arm - du_arm).abs() < 1e-12,
            format!("t_arm {t_arm} vs {du_arm}")
        )?;
    }

    let mw = MultiWaypointTraj {
        waypoints: vec![
            [0.3, 0.0, -1.0],
            [0.3, 0.0, -0.82],
            [-0.3, 0.0, -0.82],
            [-0.3, 0.0, -1.0],
        ],
        segment_durations: vec![0.30, 0.60, 0.30],
        profile: TimeProfile::QuinticMinJerk,
    };
    let samples = mw.sample_uniform(0.002)?;
    let trace = evaluate_delta_trajectory(
        &cache,
        &mass,
        actuator.reflected_inertia_kgm2(),
        DynamicsModel::PlatformLumped,
        &samples,
    )?;
    let sizing = size_delta_actuator(&trace, &actuator)?;
    check!(
        sizing.passes,
        format!("TPMA010S-055T should pass: {sizing:?}")
    )?;
    check!(
        sizing.peak_forearm_pair_force_n > 50.0,
        "forearm force".into()
    )?;
    check!(
        sizing.rms_torque_nm < actuator.continuous_torque_nm,
        "rms torque".into()
    )?;

    let full_sample = mw.sample(0.15)?;
    let js = delta_joint_kinematics(&cache, &full_sample)?;
    let dt = 1e-6_f64;
    let js_p = delta_joint_kinematics(&cache, &mw.sample(0.15 + dt)?)?;
    let js_m = delta_joint_kinematics(&cache, &mw.sample(0.15 - dt)?)?;
    for j in 0..3 {
        let fd_acc = (js_p.theta_dot.get(j).copied().unwrap_or(0.0)
            - js_m.theta_dot.get(j).copied().unwrap_or(0.0))
            / (2.0 * dt);
        let an_acc = js.theta_dd.get(j).copied().unwrap_or(0.0);
        check!(
            (fd_acc - an_acc).abs() < 1e-4,
            format!("acc {fd_acc} vs {an_acc}")
        )?;
        check!(
            js.theta_dot.get(j).copied().unwrap_or(0.0).is_finite(),
            "thd finite".into()
        )?;
    }
    Ok(())
}
