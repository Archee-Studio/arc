use arc_cae::control::{
    BangBang, CascadedLoop, ImpedanceConfig, InputShaper, Kalman, Kalman1d, LqrProblem,
    MotionProfile, MpcProblem, PidController, PurePursuit, ShaperKind, check_force_control,
    solve_lqr, solve_mpc,
};
use arc_cae::modal::solve_generalized_eigen;

#[test]
fn bang_bang_hysteresis_and_limit_cycle() {
    let mut ctrl = BangBang::new(50.0, 2.0, 100.0, 0.0).unwrap();
    assert_eq!(ctrl.step(48.5), 100.0);
    assert_eq!(ctrl.step(50.0), 100.0);
    assert_eq!(ctrl.step(51.5), 0.0);
    assert_eq!(ctrl.step(50.0), 0.0);

    let ok = ctrl.check_limit_cycle(1.0, 0.5, 2.5, 0.5).unwrap();
    assert!(ok.passes);
    assert!((ok.period_s - 6.0).abs() < 1e-12);
    assert!((ok.switching_hz - 1.0 / 6.0).abs() < 1e-12);

    let fail = ctrl.check_limit_cycle(10.0, 10.0, 1.5, 1.0).unwrap();
    assert!(!fail.passes_ripple);
    assert!(!fail.passes_rate);
    assert!(!fail.passes);
}

#[test]
fn pid_feedforward_gravity_and_second_order_checks() {
    let mut pid =
        PidController::new(10.0, 5.0, 2.0, 1.0, 0.02, (-1.0, 1.0), (-20.0, 20.0)).unwrap();
    let out = pid.step(2.0, 0.0, 0.01, 3.0, 5.0).unwrap();
    assert!(out.saturated);
    assert!((out.total - 20.0).abs() < 1e-12);
    assert!((out.gravity - 5.0).abs() < 1e-12);
    assert!((out.ff - 3.0).abs() < 1e-12);
    assert_eq!(pid.integral_state(), 0.0);

    let m = PidController::analyze_second_order(0.5, 1.0, 50.0, 9.0).unwrap();
    assert!(m.stable);
    assert!((m.omega_n_rad_s - 10.0).abs() < 1e-12);
    assert!((m.damping_ratio - 1.0).abs() < 1e-12);
    assert_eq!(m.overshoot_pct, 0.0);

    let droop_p = PidController::steady_state_error_step(20.0, 0.0, 4.0).unwrap();
    let droop_pid = PidController::steady_state_error_step(20.0, 5.0, 4.0).unwrap();
    assert!((droop_p - 0.2).abs() < 1e-12);
    assert_eq!(droop_pid, 0.0);

    let torque_ok = PidController::check_peak_torque(4.0, 3.0, 8.0, 20.0).unwrap();
    assert!(torque_ok.passes);
    let torque_bad = PidController::check_peak_torque(10.0, 6.0, 8.0, 20.0).unwrap();
    assert!(!torque_bad.passes);
}

#[test]
fn cascaded_loop_bandwidth_and_poles() {
    let good = CascadedLoop {
        current_bw_hz: 1000.0,
        velocity_bw_hz: 150.0,
        position_bw_hz: 20.0,
        resistance_ohm: 1.5,
        inductance_h: 0.002,
        viscous_damping: 0.01,
        inertia_kg_m2: 0.005,
    }
    .verify()
    .unwrap();
    assert!(good.passes());
    assert!(good.current_to_vel_ratio >= 5.0);
    assert!(good.vel_to_pos_ratio >= 5.0);
    assert!(good.electrical_pole_hz > good.mechanical_pole_hz);

    let bad = CascadedLoop {
        current_bw_hz: 200.0,
        velocity_bw_hz: 100.0,
        position_bw_hz: 40.0,
        resistance_ohm: 1.5,
        inductance_h: 0.002,
        viscous_damping: 0.01,
        inertia_kg_m2: 0.005,
    }
    .verify()
    .unwrap();
    assert!(!bad.passes_current_vel);
    assert!(!bad.passes_vel_pos);
    assert!(!bad.passes());
}

#[test]
fn motion_profile_all_regimes_and_torque() {
    let cases = [
        (5.0, 1.5, 2.0, 10.0),
        (1.0, 2.0, 2.0, 10.0),
        (0.05, 2.0, 2.0, 10.0),
        (3.0, 0.3, 2.0, 5.0),
        (0.0, 1.0, 2.0, 5.0),
    ];
    for (d, v_max, a_max, j_max) in cases {
        let p = MotionProfile::plan(d, v_max, a_max, j_max).unwrap();
        let start = p.sample(0.0);
        let end = p.sample(p.total_time_s);
        assert!(start.position.abs() < 1e-12);
        assert!(start.velocity.abs() < 1e-12);
        assert!(
            (end.position - d).abs() < 1e-10,
            "d={d} got {}",
            end.position
        );
        assert!(end.velocity.abs() < 1e-10);
        assert!(end.acceleration.abs() < 1e-10);
        assert!(p.peak_velocity <= v_max + 1e-12);
        assert!(p.peak_acceleration <= a_max + 1e-12);
    }

    let p = MotionProfile::plan(2.0, 1.0, 4.0, 20.0).unwrap();
    assert!(p.check_torque(0.5, 1.0, 4.0).unwrap().passes);
    assert!(!p.check_torque(1.0, 1.5, 4.0).unwrap().passes);
}

#[test]
fn input_shaper_coupled_to_modal_zero_residual_vibration() {
    let modal = solve_generalized_eigen(2, &[2000.0, -800.0, -800.0, 800.0], &[2.0, 0.0, 0.0, 1.5])
        .unwrap();
    let f1 = modal.frequencies_hz[0];
    let zeta = 0.05;

    let zv = InputShaper::from_modal_hz(ShaperKind::Zv, f1, zeta).unwrap();
    let zvd = InputShaper::from_modal_hz(ShaperKind::Zvd, f1, zeta).unwrap();

    assert!((zv.amplitude_sum() - 1.0).abs() < 1e-14);
    assert!((zvd.amplitude_sum() - 1.0).abs() < 1e-14);

    let omega = modal.omega_rad_s[0];
    assert!(zv.residual_vibration(omega, zeta).unwrap() < 1e-12);
    assert!(zvd.residual_vibration(omega, zeta).unwrap() < 1e-12);

    let v_zv_off = zv.residual_vibration(omega * 1.1, zeta).unwrap();
    let v_zvd_off = zvd.residual_vibration(omega * 1.1, zeta).unwrap();
    assert!(v_zvd_off < v_zv_off);

    let step = vec![1.0; 200];
    let shaped = zvd.convolve(&step, 0.002).unwrap();
    assert!((shaped[shaped.len() - 1] - 1.0).abs() < 1e-12);
}

#[test]
fn pure_pursuit_curvature_steering_and_grip() {
    let pp = PurePursuit {
        lookahead_m: 4.0,
        wheelbase_m: 2.5,
        max_steering_rad: 0.6,
        friction_mu: 0.8,
    };
    let ok = pp.compute(3.8, 1.0, 4.0).unwrap();
    assert!((ok.curvature_inv_m - 0.125).abs() < 1e-12);
    assert!(ok.passes);

    let slip = pp.compute(3.8, 1.0, 10.0).unwrap();
    assert!(slip.passes_steering);
    assert!(!slip.passes_grip);
    assert!(!slip.passes);

    let sharp = pp.compute(1.0, 4.0, 1.0).unwrap();
    assert!(!sharp.passes_steering);
    assert!(!sharp.passes);
}

#[test]
fn lqr_dare_riccati_residual_spectral_and_lyapunov_proof() {
    let dt = 0.05;
    let problem = LqrProblem {
        n: 4,
        m: 2,
        a: vec![
            1.0,
            0.0,
            dt,
            0.0,
            0.0,
            1.0,
            0.0,
            dt,
            -2.0 * dt,
            1.0 * dt,
            1.0 - 0.2 * dt,
            0.0,
            1.0 * dt,
            -2.0 * dt,
            0.0,
            1.0 - 0.2 * dt,
        ],
        b: vec![0.0, 0.0, 0.0, 0.0, dt, 0.0, 0.0, dt],
        q: vec![
            10.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        r: vec![0.5, 0.0, 0.0, 0.5],
    };
    let sol = solve_lqr(&problem).unwrap();
    assert!(sol.passes_stability);
    assert!(sol.spectral_radius < 1.0);
    assert!(sol.lyapunov_min_eig > 0.0);

    let n = problem.n;
    let m = problem.m;
    let mut btpb_r = problem.r.clone();
    for i in 0..m {
        for j in 0..m {
            let mut sum = 0.0;
            for r in 0..n {
                for c in 0..n {
                    sum += problem.b[r * m + i] * sol.riccati_p[r * n + c] * problem.b[c * m + j];
                }
            }
            btpb_r[i * m + j] += sum;
        }
    }
    let mut rhs = vec![0.0; m * n];
    for i in 0..m {
        for j in 0..n {
            let mut sum = 0.0;
            for r in 0..n {
                for c in 0..n {
                    sum += problem.b[r * m + i] * sol.riccati_p[r * n + c] * problem.a[c * n + j];
                }
            }
            rhs[i * n + j] = sum;
        }
    }
    let mut max_bellman_err = 0.0_f64;
    for i in 0..m {
        for j in 0..n {
            let mut lhs = 0.0;
            for k in 0..m {
                lhs += btpb_r[i * m + k] * sol.gain_k[k * n + j];
            }
            max_bellman_err = max_bellman_err.max((lhs - rhs[i * n + j]).abs());
        }
    }
    assert!(
        max_bellman_err < 1e-10,
        "DARE optimality err {max_bellman_err}"
    );
}

#[test]
fn mpc_respects_box_constraints_and_reduces_cost() {
    let dt = 0.1;
    let problem = MpcProblem {
        n: 2,
        m: 1,
        horizon: 12,
        a: vec![1.0, dt, 0.0, 1.0],
        b: vec![0.5 * dt * dt, dt],
        q: vec![10.0, 0.0, 0.0, 1.0],
        r: vec![0.2],
        q_terminal: vec![20.0, 0.0, 0.0, 2.0],
        u_max: vec![1.5],
    };
    let sol = solve_mpc(&problem, &[2.0, 0.0], 200).unwrap();
    assert!(sol.constraints_satisfied);
    assert!(sol.cost_decreased);
    assert!(sol.final_cost < sol.initial_cost);
    assert!(sol.u_seq.iter().all(|u| u.abs() <= 1.5 + 1e-12));
}

#[test]
fn impedance_and_force_control_checks() {
    let imp_ok = ImpedanceConfig {
        virtual_stiffness_n_m: 120.0,
        virtual_damping_ns_m: 18.0,
        motor_inertia_kg_m2: 1e-4,
        ratio: 10.0,
        load_inertia_kg_m2: 0.2,
        max_reflected_inertia_kg_m2: 0.05,
    }
    .verify()
    .unwrap();
    assert!(imp_ok.passes);
    assert!((imp_ok.reflected_inertia_kg_m2 - 0.01).abs() < 1e-12);

    let imp_heavy = ImpedanceConfig {
        virtual_stiffness_n_m: 120.0,
        virtual_damping_ns_m: 18.0,
        motor_inertia_kg_m2: 1e-4,
        ratio: 50.0,
        load_inertia_kg_m2: 0.2,
        max_reflected_inertia_kg_m2: 0.05,
    }
    .verify()
    .unwrap();
    assert!(imp_heavy.passes_stability);
    assert!(!imp_heavy.passes_backdrivability);
    assert!(!imp_heavy.passes);

    assert!(check_force_control(50.0, 48.5, 2.0, 100.0).unwrap().passes);
    assert!(
        !check_force_control(50.0, 105.0, 60.0, 100.0)
            .unwrap()
            .passes_limit
    );
}

#[test]
fn kalman_1d_and_multivariate_covariance_invariants() {
    let mut kf1 = Kalman1d::new(0.0, 4.0).unwrap();
    kf1.predict(1.0, 1.0, 0.2).unwrap();
    let u1 = kf1.update(1.2, 1.0, 0.5).unwrap();
    assert!(u1.variance_reduced);
    assert!(u1.posterior_variance > 0.0);
    assert!(u1.posterior_variance < u1.prior_variance);

    let dt = 0.05;
    let mut kf = Kalman::new(
        4,
        vec![0.0, 0.0, 1.0, 0.5],
        vec![
            2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    )
    .unwrap();
    let a = [
        1.0, 0.0, dt, 0.0, 0.0, 1.0, 0.0, dt, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];
    let q = [
        1e-3, 0.0, 0.0, 0.0, 0.0, 1e-3, 0.0, 0.0, 0.0, 0.0, 1e-2, 0.0, 0.0, 0.0, 0.0, 1e-2,
    ];
    let c = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let r = [0.1, 0.0, 0.0, 0.1];

    for step in 1..=20 {
        kf.predict(&a, &[], &[], &q).unwrap();
        let t = f64::from(step) * dt;
        let upd = kf.update(&c, &r, &[t, 0.5 * t]).unwrap();
        assert!(upd.is_symmetric);
        assert!(upd.is_positive_definite);
        assert!(upd.variance_reduced);
    }
}
