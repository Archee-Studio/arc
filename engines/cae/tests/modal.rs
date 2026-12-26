use arc_cae::modal::{
    ModalError, cantilever_beam_frequency_hz, check_resonance, sdof_frequency_hz,
    simply_supported_beam_frequency_hz, solve_generalized_eigen, two_dof_frequencies_hz,
    verify_modal_solution, whirl_speed_hz, whirl_speed_rpm,
};

#[test]
fn sdof_matches_exact_analytical() {
    let k = 4000.0;
    let m = 2.5;
    let exact = sdof_frequency_hz(k, m).unwrap();
    let res = solve_generalized_eigen(1, &[k], &[m]).unwrap();
    assert!((res.frequencies_hz[0] - exact).abs() < 1e-12);
    let check = verify_modal_solution(1, &[k], &[m], &res, 1e-10).unwrap();
    assert!(check.passes);
    assert!(check.max_rayleigh_rel_err < 1e-12);
    assert!(check.max_normalization_err < 1e-12);
}

#[test]
fn two_dof_coupled_mass_spring_exact() {
    let k1 = 1200.0;
    let k2 = 800.0;
    let m1 = 2.0;
    let m2 = 1.5;
    let stiffness = [k1 + k2, -k2, -k2, k2];
    let mass = [m1, 0.0, 0.0, m2];

    let exact = two_dof_frequencies_hz(k1, k2, m1, m2).unwrap();
    let res = solve_generalized_eigen(2, &stiffness, &mass).unwrap();

    assert!((res.frequencies_hz[0] - exact[0]).abs() < 1e-11);
    assert!((res.frequencies_hz[1] - exact[1]).abs() < 1e-11);

    let check = verify_modal_solution(2, &stiffness, &mass, &res, 1e-10).unwrap();
    assert!(check.passes);
    assert!(check.max_rayleigh_rel_err < 1e-10);
    assert!(check.max_orthogonality_err < 1e-10);
    assert!(check.max_normalization_err < 1e-10);
}

#[test]
fn four_dof_nondiagonal_mass_rayleigh_and_orthogonality() {
    let n = 4;
    let stiffness = [
        200.0, -80.0, 15.0, 0.0, -80.0, 220.0, -90.0, 10.0, 15.0, -90.0, 210.0, -75.0, 0.0, 10.0,
        -75.0, 160.0,
    ];
    let mass = [
        4.0, 0.5, 0.1, 0.0, 0.5, 3.2, 0.4, 0.05, 0.1, 0.4, 2.8, 0.3, 0.0, 0.05, 0.3, 2.0,
    ];
    let res = solve_generalized_eigen(n, &stiffness, &mass).unwrap();
    assert_eq!(res.frequencies_hz.len(), n);
    for pair in res.frequencies_hz.windows(2) {
        assert!(pair[0] <= pair[1]);
    }
    let check = verify_modal_solution(n, &stiffness, &mass, &res, 1e-10).unwrap();
    assert!(check.passes);
    assert!(check.max_rayleigh_rel_err < 1e-10);
    assert!(check.max_orthogonality_err < 1e-10);
    assert!(check.max_normalization_err < 1e-10);
}

#[test]
fn cantilever_beam_fe_matches_euler_bernoulli() {
    let e = 200e9;
    let rho = 7850.0;
    let width = 0.04;
    let height = 0.01_f64;
    let area = width * height;
    let inertia = width * height.powi(3) / 12.0;
    let total_len = 0.8;
    let elems = 6usize;
    let le = total_len / f64::from(u32::try_from(elems).unwrap());
    let total_dof = 2 * (elems + 1);

    let mut k_full = vec![0.0; total_dof * total_dof];
    let mut m_full = vec![0.0; total_dof * total_dof];

    let k_coeff = e * inertia / le.powi(3);
    let ke = [
        [12.0, 6.0 * le, -12.0, 6.0 * le],
        [6.0 * le, 4.0 * le * le, -6.0 * le, 2.0 * le * le],
        [-12.0, -6.0 * le, 12.0, -6.0 * le],
        [6.0 * le, 2.0 * le * le, -6.0 * le, 4.0 * le * le],
    ];
    let m_coeff = rho * area * le / 420.0;
    let me = [
        [156.0, 22.0 * le, 54.0, -13.0 * le],
        [22.0 * le, 4.0 * le * le, 13.0 * le, -3.0 * le * le],
        [54.0, 13.0 * le, 156.0, -22.0 * le],
        [-13.0 * le, -3.0 * le * le, -22.0 * le, 4.0 * le * le],
    ];

    for el in 0..elems {
        let base = 2 * el;
        for r in 0..4 {
            for c in 0..4 {
                k_full[(base + r) * total_dof + (base + c)] += k_coeff * ke[r][c];
                m_full[(base + r) * total_dof + (base + c)] += m_coeff * me[r][c];
            }
        }
    }

    let n = total_dof - 2;
    let mut k_red = vec![0.0; n * n];
    let mut m_red = vec![0.0; n * n];
    for r in 0..n {
        for c in 0..n {
            k_red[r * n + c] = k_full[(r + 2) * total_dof + (c + 2)];
            m_red[r * n + c] = m_full[(r + 2) * total_dof + (c + 2)];
        }
    }

    let res = solve_generalized_eigen(n, &k_red, &m_red).unwrap();
    let f1_exact = cantilever_beam_frequency_hz(1, e, inertia, rho, area, total_len).unwrap();
    let f2_exact = cantilever_beam_frequency_hz(2, e, inertia, rho, area, total_len).unwrap();

    let err1 = (res.frequencies_hz[0] - f1_exact).abs() / f1_exact;
    let err2 = (res.frequencies_hz[1] - f2_exact).abs() / f2_exact;
    assert!(err1 < 1e-4, "mode 1 rel err {err1}");
    assert!(err2 < 1e-3, "mode 2 rel err {err2}");

    let verify = verify_modal_solution(n, &k_red, &m_red, &res, 1e-10).unwrap();
    assert!(verify.passes);
}

#[test]
fn whirl_speed_and_resonance_margin() {
    let e = 207e9;
    let rho = 7850.0;
    let d_out = 0.05_f64;
    let l = 1.2;
    let f_hz = whirl_speed_hz(1, e, d_out, 0.0, rho, l).unwrap();
    let rpm = whirl_speed_rpm(1, e, d_out, 0.0, rho, l).unwrap();
    assert!((rpm - f_hz * 60.0).abs() < 1e-10);

    let area = std::f64::consts::PI * d_out * d_out / 4.0;
    let inertia = std::f64::consts::PI * d_out.powi(4) / 64.0;
    let beam_hz = simply_supported_beam_frequency_hz(1, e, inertia, rho, area, l).unwrap();
    assert!((f_hz - beam_hz).abs() < 1e-12);

    let safe = check_resonance(&[f_hz, 4.0 * f_hz], 0.5 * f_hz, 20.0).unwrap();
    assert!(safe.passes);
    assert_eq!(safe.closest_mode_index, 0);

    let danger = check_resonance(&[f_hz, 4.0 * f_hz], 0.92 * f_hz, 20.0).unwrap();
    assert!(!danger.passes);
    assert!(danger.margin_pct < 20.0);
}

#[test]
fn rejects_invalid_modal_inputs() {
    assert_eq!(
        solve_generalized_eigen(0, &[], &[]),
        Err(ModalError::EmptySystem)
    );
    assert!(matches!(
        solve_generalized_eigen(2, &[1.0, 2.0, 0.0, 1.0], &[1.0, 0.0, 0.0, 1.0]),
        Err(ModalError::NotSymmetric { .. })
    ));
    assert!(matches!(
        solve_generalized_eigen(2, &[1.0, 0.0, 0.0, 1.0], &[1.0, 0.0, 0.0, -1.0]),
        Err(ModalError::NotPositiveDefinite { .. })
    ));
    assert!(matches!(
        cantilever_beam_frequency_hz(0, 200e9, 1e-6, 7850.0, 1e-3, 1.0),
        Err(ModalError::InvalidParameter(_))
    ));
}
