use arc_kernel::physics::{
    BarElement, ConservationNetwork, CsrMatrix, DirichletNode, FlowSource, NetworkBranch,
    PhysicsError, PortPair, TrussModel, colebrook_friction_factor, mach_from_area_ratio,
    pcg_solve, solve_dense, solve_modes, solve_network, solve_truss_static,
};

fn check(cond: bool, msg: &'static str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
}

#[test]
fn is_symmetric_detects_small_scale_asymmetry() -> Result<(), String> {
    let mat = CsrMatrix::from_triplets(
        2,
        2,
        &[(0, 0, 1e-10), (0, 1, 2e-10), (1, 0, 1e-10), (1, 1, 1e-10)],
    )
    .map_err(|err| err.to_string())?;
    let sym = mat.is_symmetric(1e-9).map_err(|err| err.to_string())?;
    check(!sym, "asymmetric small-scale matrix reported symmetric")?;
    Ok(())
}

#[test]
fn pcg_solves_identity_with_tiny_rhs() -> Result<(), String> {
    let n = 4usize;
    let triplets: Vec<(usize, usize, f64)> = (0..n).map(|i| (i, i, 1.0)).collect();
    let mat = CsrMatrix::from_triplets(n, n, &triplets).map_err(|err| err.to_string())?;
    let b = vec![1e-16; n];
    let rep = pcg_solve(&mat, &b, 1e-12, 50).map_err(|err| err.to_string())?;
    check(rep.relative_residual <= 1e-12, "pcg residual too large")?;
    for &x in &rep.solution {
        check((x - 1e-16).abs() < 1e-27, "pcg solution mismatch on tiny rhs")?;
    }
    Ok(())
}

#[test]
fn solve_dense_handles_small_scale_matrix() -> Result<(), String> {
    let rep = solve_dense(1, &[1e-14], &[1e-14], 1e-13).map_err(|err| err.to_string())?;
    let x0 = rep.solution.first().copied().unwrap_or(0.0);
    check((x0 - 1.0).abs() < 1e-12, "solve_dense small-scale solution mismatch")?;
    Ok(())
}

#[test]
fn solve_modes_handles_small_stiffness_matrix() -> Result<(), String> {
    let k = CsrMatrix::from_triplets(
        2,
        2,
        &[
            (0, 0, 2e-14),
            (0, 1, -1e-14),
            (1, 0, -1e-14),
            (1, 1, 2e-14),
        ],
    )
    .map_err(|err| err.to_string())?;
    let m = [1e-14, 1e-14];
    let res = solve_modes(&k, &m, &[], 2, 1e-10, 200).map_err(|err| err.to_string())?;
    let (Some(m0), Some(m1)) = (res.modes.first(), res.modes.get(1)) else {
        return Err("missing modes".to_owned());
    };
    check((m0.eigenvalue - 1.0).abs() < 1e-8, "mode 0 eigenvalue mismatch")?;
    check((m1.eigenvalue - 3.0).abs() < 1e-8, "mode 1 eigenvalue mismatch")?;
    check(m0.rayleigh_residual <= 1e-10, "mode 0 residual too high")?;
    check(m1.rayleigh_residual <= 1e-10, "mode 1 residual too high")?;
    Ok(())
}

#[test]
fn thermal_port_pair_is_power_conjugate_and_solves() -> Result<(), String> {
    let pair = PortPair::thermal();
    check(pair.is_power_conjugate(), "thermal port pair not conjugate")?;
    let net = ConservationNetwork {
        n_nodes: 2,
        port_pair: pair,
        branches: vec![NetworkBranch {
            n0: 0,
            n1: 1,
            conductance: 2.0,
        }],
        fixed_nodes: vec![DirichletNode {
            node: 0,
            effort: 400.0,
        }],
        flow_sources: vec![FlowSource {
            node: 1,
            flow: -10.0,
        }],
    };
    let sol = solve_network(&net, 1e-12, 100).map_err(|err| err.to_string())?;
    let t1 = sol.efforts.get(1).copied().unwrap_or(0.0);
    check((t1 - 395.0).abs() < 1e-10, "thermal network effort mismatch")?;
    Ok(())
}

#[test]
fn colebrook_handles_extreme_reynolds_and_roughness() -> Result<(), String> {
    let re_high = 1e16;
    let f_smooth =
        colebrook_friction_factor(re_high, 0.0, 1e-10, 64).map_err(|err| err.to_string())?;
    let inv_s = 1.0 / f_smooth.sqrt();
    let res_s = (inv_s + 2.0 * (2.51 * inv_s / re_high).log10()).abs();
    check(res_s < 1e-9, "colebrook smooth high-Re residual too high")?;

    let re_rough = 1e5;
    let eps_rough = 2.0;
    let f_rough =
        colebrook_friction_factor(re_rough, eps_rough, 1e-10, 64).map_err(|err| err.to_string())?;
    let inv_r = 1.0 / f_rough.sqrt();
    let res_r = (inv_r + 2.0 * (eps_rough / 3.7 + 2.51 * inv_r / re_rough).log10()).abs();
    check(res_r < 1e-9, "colebrook high-roughness residual too high")?;
    Ok(())
}

#[test]
fn mach_from_area_ratio_validates_tol_and_max_iter_at_unity() {
    let bad_tol = mach_from_area_ratio(1.0, 1.4, true, 0.0, 64);
    assert!(matches!(bad_tol, Err(PhysicsError::InvalidParameter { .. })));
    let bad_iter = mach_from_area_ratio(1.0, 1.4, true, 1e-9, 0);
    assert!(matches!(bad_iter, Err(PhysicsError::InvalidParameter { .. })));
}

#[test]
fn colebrook_and_truss_validate_tol_and_max_iter_on_fast_paths() {
    let bad_tol = colebrook_friction_factor(1000.0, 0.0, 0.0, 64);
    assert!(matches!(bad_tol, Err(PhysicsError::InvalidParameter { .. })));
    let bad_iter = colebrook_friction_factor(1000.0, 0.0, 1e-9, 0);
    assert!(matches!(bad_iter, Err(PhysicsError::InvalidParameter { .. })));

    let model = TrussModel {
        nodes: vec![arc_kernel::geom::Vec3::ZERO, arc_kernel::geom::Vec3::UNIT_X],
        elements: vec![BarElement {
            n0: 0,
            n1: 1,
            youngs_modulus_pa: 200e9,
            area_m2: 1e-4,
            density_kg_m3: 7850.0,
            yield_stress_pa: 250e6,
        }],
        constraints: vec![],
        loads: vec![],
    };
    let truss_bad = solve_truss_static(&model, 1e-9, 0);
    assert!(matches!(truss_bad, Err(PhysicsError::InvalidParameter { .. })));
}
