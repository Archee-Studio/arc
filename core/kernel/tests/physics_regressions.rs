use arc_kernel::physics::{CsrMatrix, pcg_solve, solve_dense, solve_modes};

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

