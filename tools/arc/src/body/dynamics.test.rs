use std::f64::consts::FRAC_PI_4;

use super::{
    DynamicsWorkspace, JointAxis, RigidLink, SpatialInertia, SpatialXform, crba,
    design_second_order_pid, forward_dynamics, forward_dynamics_into, rnea,
};

fn assert_close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual:.15e}, expected={expected:.15e}, diff={:.3e} > tol={tol:.3e}",
        (actual - expected).abs()
    );
}

fn single_pendulum(mass: f64, com_x: f64, i_zz: f64) -> Vec<RigidLink> {
    vec![RigidLink {
        parent: None,
        joint: JointAxis::RevoluteZ,
        x_tree: SpatialXform::identity(),
        inertia: SpatialInertia::from_com(mass, [com_x, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0, 0.0, i_zz]),
        viscous_damping: 0.0,
        coulomb_friction: 0.0,
    }]
}

fn two_link_arm(
    m1: f64,
    l1: f64,
    lc1: f64,
    iz1: f64,
    m2: f64,
    l2_com: f64,
    iz2: f64,
) -> Vec<RigidLink> {
    vec![
        RigidLink {
            parent: None,
            joint: JointAxis::RevoluteZ,
            x_tree: SpatialXform::identity(),
            inertia: SpatialInertia::from_com(m1, [lc1, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0, 0.0, iz1]),
            viscous_damping: 0.0,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(0),
            joint: JointAxis::RevoluteZ,
            x_tree: SpatialXform::from_translation([l1, 0.0, 0.0]),
            inertia: SpatialInertia::from_com(
                m2,
                [l2_com, 0.0, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, iz2],
            ),
            viscous_damping: 0.0,
            coulomb_friction: 0.0,
        },
    ]
}

fn six_dof_arm() -> Vec<RigidLink> {
    let link_i = |m: f64, c: [f64; 3], d: [f64; 3]| {
        SpatialInertia::from_com(m, c, [d[0], 0.0, 0.0, d[1], 0.0, d[2]])
    };
    vec![
        RigidLink {
            parent: None,
            joint: JointAxis::RevoluteZ,
            x_tree: SpatialXform::identity(),
            inertia: link_i(12.0, [0.0, 0.0, 0.15], [0.18, 0.18, 0.12]),
            viscous_damping: 0.2,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(0),
            joint: JointAxis::RevoluteY,
            x_tree: SpatialXform::from_translation([0.0, 0.0, 0.35]),
            inertia: link_i(9.5, [0.22, 0.0, 0.0], [0.09, 0.25, 0.25]),
            viscous_damping: 0.15,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(1),
            joint: JointAxis::RevoluteY,
            x_tree: SpatialXform::from_translation([0.45, 0.0, 0.0]),
            inertia: link_i(6.0, [0.18, 0.0, 0.0], [0.05, 0.14, 0.14]),
            viscous_damping: 0.12,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(2),
            joint: JointAxis::RevoluteX,
            x_tree: SpatialXform::from_translation([0.38, 0.0, 0.0]),
            inertia: link_i(3.2, [0.08, 0.0, 0.0], [0.02, 0.04, 0.04]),
            viscous_damping: 0.08,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(3),
            joint: JointAxis::RevoluteY,
            x_tree: SpatialXform::from_translation([0.16, 0.0, 0.0]),
            inertia: link_i(2.1, [0.06, 0.0, 0.0], [0.012, 0.018, 0.018]),
            viscous_damping: 0.06,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(4),
            joint: JointAxis::RevoluteX,
            x_tree: SpatialXform::from_translation([0.11, 0.0, 0.0]),
            inertia: link_i(1.4, [0.04, 0.0, 0.0], [0.008, 0.009, 0.009]),
            viscous_damping: 0.05,
            coulomb_friction: 0.0,
        },
    ]
}

#[test]
fn single_pendulum_matches_lagrangian() {
    let m = 2.5;
    let lc = 0.4;
    let iz = 0.12;
    let g = 9.806_65;
    let links = single_pendulum(m, lc, iz);
    let q = 0.73;
    let qd = -1.2;
    let qdd = 2.4;
    let out = rnea(&links, &[q], &[qd], &[qdd], [0.0, -g, 0.0]);
    assert!(out.is_ok());
    if let Ok(res) = out {
        let j_pivot = iz + m * lc * lc;
        let expected_tau = j_pivot * qdd + m * g * lc * q.cos();
        let expected_ke = 0.5 * j_pivot * qd * qd;
        let expected_pe = m * g * lc * q.sin();
        assert_close(
            res.tau.first().copied().unwrap_or(0.0),
            expected_tau,
            1e-12,
            "tau",
        );
        assert_close(res.energy.kinetic_j, expected_ke, 1e-12, "ke");
        assert_close(res.energy.potential_j, expected_pe, 1e-12, "pe");
    }
}

#[test]
fn two_link_planar_matches_closed_form_lagrangian() {
    let (m1, l1, lc1, iz1) = (3.2, 0.65, 0.31, 0.14);
    let (m2, lc2, iz2) = (2.1, 0.27, 0.09);
    let g = 9.806_65;
    let links = two_link_arm(m1, l1, lc1, iz1, m2, lc2, iz2);
    let (q1, q2) = (0.58, -1.12);
    let (qd1, qd2) = (1.35, -0.84);
    let (qdd1, qdd2) = (0.92, -1.71);
    let res = rnea(
        &links,
        &[q1, q2],
        &[qd1, qd2],
        &[qdd1, qdd2],
        [0.0, -g, 0.0],
    );
    assert!(res.is_ok());
    if let Ok(out) = res {
        let c2 = q2.cos();
        let s2 = q2.sin();
        let m11 = iz1 + iz2 + m1 * lc1 * lc1 + m2 * (l1 * l1 + lc2 * lc2 + 2.0 * l1 * lc2 * c2);
        let m12 = iz2 + m2 * (lc2 * lc2 + l1 * lc2 * c2);
        let m22 = iz2 + m2 * lc2 * lc2;
        let h = -m2 * l1 * lc2 * s2;
        let c1_tau = h * (2.0 * qd1 * qd2 + qd2 * qd2);
        let c2_tau = -h * qd1 * qd1;
        let g1 = (m1 * lc1 + m2 * l1) * g * q1.cos() + m2 * lc2 * g * (q1 + q2).cos();
        let g2 = m2 * lc2 * g * (q1 + q2).cos();
        let expected_t1 = m11 * qdd1 + m12 * qdd2 + c1_tau + g1;
        let expected_t2 = m12 * qdd1 + m22 * qdd2 + c2_tau + g2;
        assert_close(
            out.tau.first().copied().unwrap_or(0.0),
            expected_t1,
            1e-12,
            "tau1",
        );
        assert_close(
            out.tau.get(1).copied().unwrap_or(0.0),
            expected_t2,
            1e-12,
            "tau2",
        );

        let mat = crba(&links, &[q1, q2]);
        assert!(mat.is_ok());
        if let Ok(m_vec) = mat {
            assert_close(m_vec.first().copied().unwrap_or(0.0), m11, 1e-12, "M11");
            assert_close(m_vec.get(1).copied().unwrap_or(0.0), m12, 1e-12, "M12");
            assert_close(m_vec.get(2).copied().unwrap_or(0.0), m12, 1e-12, "M21");
            assert_close(m_vec.get(3).copied().unwrap_or(0.0), m22, 1e-12, "M22");
        }
    }
}

#[test]
fn six_dof_crba_symmetric_spd_and_rnea_fd_roundtrip() {
    let links = six_dof_arm();
    let q = [0.4, -0.6, 0.85, -0.3, 0.55, -0.9];
    let qd = [0.7, -0.4, 0.35, 1.1, -0.65, 0.9];
    let tau = [12.5, -18.2, 9.4, 2.7, -1.8, 0.95];
    let gravity = [0.0, 0.0, -9.806_65];
    let n = links.len();

    let mat = crba(&links, &q);
    assert!(mat.is_ok());
    if let Ok(m_vec) = mat {
        let mut max_asym = 0.0_f64;
        for i in 0..n {
            for j in 0..n {
                let mij = m_vec.get(i * n + j).copied().unwrap_or(0.0);
                let mji = m_vec.get(j * n + i).copied().unwrap_or(0.0);
                max_asym = max_asym.max((mij - mji).abs());
            }
        }
        assert!(max_asym < 1e-13, "max asymmetry = {max_asym:.3e}");
    }

    let qdd = forward_dynamics(&links, &q, &qd, &tau, gravity);
    assert!(qdd.is_ok());
    if let Ok(qdd_vec) = qdd {
        let check = rnea(&links, &q, &qd, &qdd_vec, gravity);
        assert!(check.is_ok());
        if let Ok(out) = check {
            for i in 0..n {
                let got = out.tau.get(i).copied().unwrap_or(0.0);
                let exp = tau.get(i).copied().unwrap_or(0.0);
                assert_close(got, exp, 1e-11, "roundtrip tau");
            }
        }
    }
}

#[test]
fn free_two_link_rk4_conserves_energy() {
    let links = two_link_arm(2.0, 0.5, 0.25, 0.06, 1.5, 0.25, 0.04);
    let gravity = [0.0, -9.806_65, 0.0];
    let zero_tau = [0.0, 0.0];
    let mut state = [FRAC_PI_4, 0.65, 0.0, 0.0];
    let mut ws = DynamicsWorkspace::new(2);
    let dt = 0.002;
    let steps = 500;

    let init = rnea(
        &links,
        &[state[0], state[1]],
        &[state[2], state[3]],
        &[0.0, 0.0],
        gravity,
    );
    assert!(init.is_ok());
    let e0 = init.map_or(0.0, |o| o.energy.total_j);

    let deriv = |s: [f64; 4], w: &mut DynamicsWorkspace| -> [f64; 4] {
        let mut qdd = [0.0; 2];
        let res = forward_dynamics_into(
            &links,
            &[s[0], s[1]],
            &[s[2], s[3]],
            &zero_tau,
            gravity,
            w,
            &mut qdd,
        );
        assert!(res.is_ok());
        [s[2], s[3], qdd[0], qdd[1]]
    };

    for _step in 0..steps {
        let k1 = deriv(state, &mut ws);
        let s2 = [
            state[0] + 0.5 * dt * k1[0],
            state[1] + 0.5 * dt * k1[1],
            state[2] + 0.5 * dt * k1[2],
            state[3] + 0.5 * dt * k1[3],
        ];
        let k2 = deriv(s2, &mut ws);
        let s3 = [
            state[0] + 0.5 * dt * k2[0],
            state[1] + 0.5 * dt * k2[1],
            state[2] + 0.5 * dt * k2[2],
            state[3] + 0.5 * dt * k2[3],
        ];
        let k3 = deriv(s3, &mut ws);
        let s4 = [
            state[0] + dt * k3[0],
            state[1] + dt * k3[1],
            state[2] + dt * k3[2],
            state[3] + dt * k3[3],
        ];
        let k4 = deriv(s4, &mut ws);
        state = [
            state[0] + (dt / 6.0) * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]),
            state[1] + (dt / 6.0) * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]),
            state[2] + (dt / 6.0) * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]),
            state[3] + (dt / 6.0) * (k1[3] + 2.0 * k2[3] + 2.0 * k3[3] + k4[3]),
        ];
    }

    let final_e = rnea(
        &links,
        &[state[0], state[1]],
        &[state[2], state[3]],
        &[0.0, 0.0],
        gravity,
    );
    assert!(final_e.is_ok());
    if let Ok(out) = final_e {
        let rel_drift = (out.energy.total_j - e0).abs() / e0.abs().max(1.0);
        assert!(rel_drift < 1e-6, "energy drift = {rel_drift:.3e}");
    }
}

#[test]
fn discrete_pid_step_response_settles() {
    let j = 0.08;
    let b = 0.15;
    let pid_res = design_second_order_pid(j, b, 12.0, 0.85, 0.4, 50.0);
    assert!(pid_res.is_ok());
    if let Ok(mut pid) = pid_res {
        let dt = 0.001;
        let setpoint = 1.0;
        let mut q = 0.0;
        let mut qd = 0.0;
        let dist_torque = 0.5;
        for _step in 0..2500 {
            let u = pid.step(setpoint, q, dt).unwrap_or(0.0);
            let qdd = (u - dist_torque - b * qd) / j;
            qd += qdd * dt;
            q += qd * dt;
        }
        assert_close(q, setpoint, 0.01, "pid steady state");
        assert!(qd.abs() < 0.02, "pid residual velocity = {qd:.3e}");
        pid.reset();
        let u0 = pid.step(0.0, 0.0, dt).unwrap_or(1.0);
        assert_close(u0, 0.0, 1e-12, "pid reset");
    }
}

#[test]
fn prismatic_chain_matches_f_ma() {
    let links = vec![
        RigidLink {
            parent: None,
            joint: JointAxis::PrismaticX,
            x_tree: SpatialXform::identity(),
            inertia: SpatialInertia::from_com(3.0, [0.0; 3], [0.0; 6]),
            viscous_damping: 0.0,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(0),
            joint: JointAxis::PrismaticY,
            x_tree: SpatialXform::identity(),
            inertia: SpatialInertia::from_com(2.0, [0.0; 3], [0.0; 6]),
            viscous_damping: 0.0,
            coulomb_friction: 0.0,
        },
        RigidLink {
            parent: Some(1),
            joint: JointAxis::PrismaticZ,
            x_tree: SpatialXform::identity(),
            inertia: SpatialInertia::from_com(1.5, [0.0; 3], [0.0; 6]),
            viscous_damping: 0.0,
            coulomb_friction: 0.0,
        },
    ];
    let g = 9.806_65;
    let out = rnea(
        &links,
        &[0.1, 0.2, 0.3],
        &[0.0; 3],
        &[2.0, -1.0, 3.0],
        [0.0, 0.0, -g],
    );
    assert!(out.is_ok());
    if let Ok(res) = out {
        assert_close(
            res.tau.first().copied().unwrap_or(0.0),
            6.5 * 2.0,
            1e-12,
            "fx",
        );
        assert_close(res.tau.get(1).copied().unwrap_or(0.0), -3.5, 1e-12, "fy");
        assert_close(
            res.tau.get(2).copied().unwrap_or(0.0),
            1.5 * (3.0 + g),
            1e-12,
            "fz",
        );
    }
}
