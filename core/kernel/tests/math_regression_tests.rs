use arc_kernel::math::{
    Affine, Dual, IncidenceGraph, Interval, MathError, SparseDual, Tape, newton_solve_1d,
    shrink_interval_counterexample,
};

#[test]
fn interval_midpoint_and_radius_handle_extreme_finite_bounds() -> Result<(), String> {
    let iv = Interval::new(-1.0e308, 1.0e308).map_err(|e| e.to_string())?;
    let mid = iv.midpoint();
    if !mid.is_finite() || !iv.contains(mid) || mid != 0.0 {
        return Err(format!("unexpected midpoint {mid}"));
    }
    let rad = iv.radius();
    if !rad.is_finite() || rad < 1.0e308 {
        return Err(format!("unexpected radius {rad}"));
    }
    Ok(())
}

#[test]
fn interval_odd_power_straddling_zero_is_tight_and_sound() -> Result<(), String> {
    let iv = Interval::new(-2.0, 1.0).map_err(|e| e.to_string())?;
    let cubed = iv.pow_int(3).map_err(|e| e.to_string())?;
    if !cubed.contains(-8.0) || !cubed.contains(1.0) {
        return Err(format!("cubed interval lost endpoints: [{}, {}]", cubed.lo(), cubed.hi()));
    }
    if cubed.hi() > 1.0001 || cubed.lo() < -8.0001 {
        return Err(format!("cubed interval too loose: [{}, {}]", cubed.lo(), cubed.hi()));
    }

    let neg = Interval::new(-3.0, -2.0).map_err(|e| e.to_string())?;
    let neg_cubed = neg.pow_int(3).map_err(|e| e.to_string())?;
    if !neg_cubed.contains(-27.0) || !neg_cubed.contains(-8.0) {
        return Err(format!("neg cubed lost endpoints: [{}, {}]", neg_cubed.lo(), neg_cubed.hi()));
    }
    Ok(())
}

#[test]
fn affine_scale_rejects_overflow_instead_of_returning_inf() -> Result<(), String> {
    let a = Affine::symbol(1.0e308, 1.0, 1).map_err(|e| e.to_string())?;
    if a.scale(10.0) != Err(MathError::NonFinite) {
        return Err("expected NonFinite from Affine::scale overflow".to_owned());
    }
    let c = Affine::constant(1.0e308).map_err(|e| e.to_string())?;
    if c.scale(2.0) != Err(MathError::NonFinite) {
        return Err("expected NonFinite from constant Affine::scale overflow".to_owned());
    }
    Ok(())
}

#[test]
fn dual_and_sparse_dual_reject_nan_and_fix_i32_min_pow_sign() -> Result<(), String> {
    if Dual::var(f64::NAN).sqrt() != Err(MathError::DomainError { op: "sqrt" }) {
        return Err("expected DomainError for Dual::sqrt(NaN)".to_owned());
    }
    if Dual::var(f64::NAN).ln() != Err(MathError::DomainError { op: "ln" }) {
        return Err("expected DomainError for Dual::ln(NaN)".to_owned());
    }
    if SparseDual::var(0, f64::NAN).sqrt() != Err(MathError::DomainError { op: "sqrt" }) {
        return Err("expected DomainError for SparseDual::sqrt(NaN)".to_owned());
    }
    if SparseDual::var(0, f64::NAN).ln() != Err(MathError::DomainError { op: "ln" }) {
        return Err("expected DomainError for SparseDual::ln(NaN)".to_owned());
    }

    let d = Dual::var(-1.0).pow_int(i32::MIN).map_err(|e| e.to_string())?;
    if d.val != 1.0 || d.der != 2_147_483_648.0 {
        return Err(format!("unexpected Dual::pow_int(i32::MIN): val={} der={}", d.val, d.der));
    }

    let sd = SparseDual::var(0, -1.0)
        .pow_int(i32::MIN)
        .map_err(|e| e.to_string())?;
    if sd.val != 1.0 || sd.partial(0) != 2_147_483_648.0 {
        return Err(format!(
            "unexpected SparseDual::pow_int(i32::MIN): val={} der={}",
            sd.val,
            sd.partial(0)
        ));
    }
    Ok(())
}

#[test]
fn newton_and_tape_handle_extreme_finite_intervals() -> Result<(), String> {
    let sol = newton_solve_1d(|x| x, -1.0e308, 1.0e308, 1e-6, 16).map_err(|e| e.to_string())?;
    if sol.root != 0.0 {
        return Err(format!("expected root 0.0, got {}", sol.root));
    }

    let wide = Interval::new(-1.0e308, 1.0e308).map_err(|e| e.to_string())?;
    let mut tape = Tape::new(0x1234_5678);
    for _ in 0..16 {
        let v = tape.next_in_interval(wide);
        if !v.is_finite() || !wide.contains(v) {
            return Err(format!("tape draw outside wide interval: {v}"));
        }
    }

    let shrunk = shrink_interval_counterexample(&[1.0e308], &[wide], 64, |xs| {
        xs.first().copied().unwrap_or(0.0) >= 0.0
    })
    .map_err(|e| e.to_string())?;
    if shrunk.first().copied() != Some(0.0) {
        return Err(format!("expected shrunk point 0.0, got {shrunk:?}"));
    }
    Ok(())
}

#[test]
fn blt_from_csr_normalizes_duplicate_and_unsorted_cols() -> Result<(), String> {
    let g = IncidenceGraph::from_csr(2, 3, vec![0, 3, 5], vec![2, 0, 2, 1, 1])
        .map_err(|e| e.to_string())?;
    if g.eq_vars(0) != [0, 2] {
        return Err(format!("expected [0, 2], got {:?}", g.eq_vars(0)));
    }
    if g.eq_vars(1) != [1] {
        return Err(format!("expected [1], got {:?}", g.eq_vars(1)));
    }
    Ok(())
}

#[test]
fn affine_overflow_to_interval_is_sound_unbounded() -> Result<(), String> {
    let a = Affine::constant(1.0e308).map_err(|e| e.to_string())?;
    let b = a.add(&a);
    let iv = b.to_interval();
    if iv.lo() != f64::NEG_INFINITY || iv.hi() != f64::INFINITY {
        return Err(format!("expected unbounded interval, got [{}, {}]", iv.lo(), iv.hi()));
    }
    Ok(())
}
