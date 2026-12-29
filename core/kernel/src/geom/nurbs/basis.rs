use crate::geom::error::GeomError;

pub(crate) const EPS: f64 = 1e-12;

pub(crate) fn validate_knots(knots: &[f64], n_ctrl: usize, degree: usize) -> Result<(), GeomError> {
    for &k in knots {
        if !k.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
    }
    for pair in knots.windows(2) {
        let a = pair.first().copied().ok_or(GeomError::IndexOverflow)?;
        let b = pair.get(1).copied().ok_or(GeomError::IndexOverflow)?;
        if a > b {
            return Err(GeomError::InvalidGeometry {
                detail: "knot vector must be non-decreasing",
            });
        }
    }
    let (u_min, u_max) = knot_domain(knots, n_ctrl, degree)?;
    if u_max <= u_min {
        return Err(GeomError::InvalidGeometry {
            detail: "knot domain must have positive width",
        });
    }
    Ok(())
}

pub(crate) fn knot_domain(
    knots: &[f64],
    n_ctrl: usize,
    degree: usize,
) -> Result<(f64, f64), GeomError> {
    let u_min = knots.get(degree).copied().ok_or(GeomError::IndexOverflow)?;
    let u_max = knots.get(n_ctrl).copied().ok_or(GeomError::IndexOverflow)?;
    Ok((u_min, u_max))
}

pub(crate) fn clamp_to_domain(
    u: f64,
    knots: &[f64],
    n_ctrl: usize,
    degree: usize,
) -> Result<f64, GeomError> {
    if !u.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    let (u_min, u_max) = knot_domain(knots, n_ctrl, degree)?;
    if u < u_min - EPS || u > u_max + EPS {
        return Err(GeomError::InvalidGeometry {
            detail: "parameter is outside knot domain",
        });
    }
    Ok(u.clamp(u_min, u_max))
}

pub(crate) fn find_span(
    n_ctrl: usize,
    degree: usize,
    knots: &[f64],
    u: f64,
) -> Result<usize, GeomError> {
    let last = n_ctrl.checked_sub(1).ok_or(GeomError::IndexOverflow)?;
    let u_max = knots.get(n_ctrl).copied().ok_or(GeomError::IndexOverflow)?;
    if u >= u_max {
        let mut s = last;
        while s > degree {
            let ks = knots.get(s).copied().ok_or(GeomError::IndexOverflow)?;
            if ks < u_max {
                break;
            }
            s -= 1;
        }
        return Ok(s);
    }
    let mut low = degree;
    let mut high = n_ctrl;
    let mut mid = (low + high) / 2;
    loop {
        let km = knots.get(mid).copied().ok_or(GeomError::IndexOverflow)?;
        let km1 = knots.get(mid + 1).copied().ok_or(GeomError::IndexOverflow)?;
        if u >= km && u < km1 {
            return Ok(mid);
        }
        if u < km {
            high = mid;
        } else {
            low = mid;
        }
        let next_mid = (low + high) / 2;
        if next_mid == mid {
            return Ok(mid.clamp(degree, last));
        }
        mid = next_mid;
    }
}

fn knot_zero_tol(knots: &[f64], span: usize) -> f64 {
    let k0 = knots.get(span).copied().unwrap_or(0.0);
    let k1 = knots.get(span + 1).copied().unwrap_or(0.0);
    let scale = k0.abs().max(k1.abs());
    scale * 1e-15
}

pub(crate) fn basis_funs(
    span: usize,
    u: f64,
    degree: usize,
    knots: &[f64],
) -> Result<Vec<f64>, GeomError> {
    let zero_tol = knot_zero_tol(knots, span);
    let mut n = vec![0.0_f64; degree + 1];
    let mut left = vec![0.0_f64; degree + 1];
    let mut right = vec![0.0_f64; degree + 1];
    if let Some(first) = n.first_mut() {
        *first = 1.0;
    }
    for j in 1..=degree {
        let kl = knots.get(span + 1 - j).copied().ok_or(GeomError::IndexOverflow)?;
        let kr = knots.get(span + j).copied().ok_or(GeomError::IndexOverflow)?;
        if let Some(lv) = left.get_mut(j) {
            *lv = u - kl;
        }
        if let Some(rv) = right.get_mut(j) {
            *rv = kr - u;
        }
        let mut saved = 0.0_f64;
        for r in 0..j {
            let rp1 = right.get(r + 1).copied().ok_or(GeomError::IndexOverflow)?;
            let ljr = left.get(j - r).copied().ok_or(GeomError::IndexOverflow)?;
            let nr = n.get(r).copied().ok_or(GeomError::IndexOverflow)?;
            let denom = rp1 + ljr;
            let (eff_r, eff_l, eff_d) = if denom.is_finite() {
                (rp1, ljr, denom)
            } else {
                let hr = 0.5 * rp1;
                let hl = 0.5 * ljr;
                (hr, hl, hr + hl)
            };
            let temp = if eff_d.abs() > zero_tol { nr / eff_d } else { 0.0 };
            if let Some(slot) = n.get_mut(r) {
                *slot = saved + eff_r * temp;
            }
            saved = eff_l * temp;
        }
        if let Some(slot) = n.get_mut(j) {
            *slot = saved;
        }
    }
    Ok(n)
}

pub(crate) fn ders_basis_funs(
    span: usize,
    u: f64,
    degree: usize,
    n_ders: usize,
    knots: &[f64],
) -> Result<Vec<Vec<f64>>, GeomError> {
    let p = degree;
    let max_d = n_ders.min(p);
    let zero_tol = knot_zero_tol(knots, span);
    let mut ndu = vec![vec![0.0_f64; p + 1]; p + 1];
    let mut left = vec![0.0_f64; p + 1];
    let mut right = vec![0.0_f64; p + 1];
    set2(&mut ndu, 0, 0, 1.0)?;

    for j in 1..=p {
        let kl = knots.get(span + 1 - j).copied().ok_or(GeomError::IndexOverflow)?;
        let kr = knots.get(span + j).copied().ok_or(GeomError::IndexOverflow)?;
        if let Some(lv) = left.get_mut(j) {
            *lv = u - kl;
        }
        if let Some(rv) = right.get_mut(j) {
            *rv = kr - u;
        }
        let mut saved = 0.0_f64;
        for r in 0..j {
            let rp1 = right.get(r + 1).copied().ok_or(GeomError::IndexOverflow)?;
            let ljr = left.get(j - r).copied().ok_or(GeomError::IndexOverflow)?;
            let denom = rp1 + ljr;
            let (eff_r, eff_l, eff_d) = if denom.is_finite() {
                (rp1, ljr, denom)
            } else {
                let hr = 0.5 * rp1;
                let hl = 0.5 * ljr;
                (hr, hl, hr + hl)
            };
            set2(&mut ndu, j, r, eff_d)?;
            let prev = get2(&ndu, r, j - 1)?;
            let temp = if eff_d.abs() > zero_tol { prev / eff_d } else { 0.0 };
            set2(&mut ndu, r, j, saved + eff_r * temp)?;
            saved = eff_l * temp;
        }
        set2(&mut ndu, j, j, saved)?;
    }

    let mut ders = vec![vec![0.0_f64; p + 1]; n_ders + 1];
    for j in 0..=p {
        let val = get2(&ndu, j, p)?;
        set2(&mut ders, 0, j, val)?;
    }

    let mut a = vec![vec![0.0_f64; p + 1]; 2];
    for r in 0..=p {
        let mut s1 = 0_usize;
        let mut s2 = 1_usize;
        set2(&mut a, 0, 0, 1.0)?;
        for k in 1..=max_d {
            let mut d = 0.0_f64;
            let pk = p - k;
            if r >= k {
                let rk = r - k;
                let denom = get2(&ndu, pk + 1, rk)?;
                let val = if denom.abs() > zero_tol { get2(&a, s1, 0)? / denom } else { 0.0 };
                set2(&mut a, s2, 0, val)?;
                d = val * get2(&ndu, rk, pk)?;
            }
            let j1 = if r >= k - 1 { 1 } else { k - r };
            let j2 = if r <= pk + 1 { k - 1 } else { p - r };
            if j1 <= j2 {
                for j in j1..=j2 {
                    let denom = get2(&ndu, pk + 1, r + j - k)?;
                    let diff = get2(&a, s1, j)? - get2(&a, s1, j - 1)?;
                    let val = if denom.abs() > zero_tol { diff / denom } else { 0.0 };
                    set2(&mut a, s2, j, val)?;
                    d += val * get2(&ndu, r + j - k, pk)?;
                }
            }
            if r <= pk {
                let denom = get2(&ndu, pk + 1, r)?;
                let val = if denom.abs() > zero_tol { -get2(&a, s1, k - 1)? / denom } else { 0.0 };
                set2(&mut a, s2, k, val)?;
                d += val * get2(&ndu, r, pk)?;
            }
            set2(&mut ders, k, r, d)?;
            std::mem::swap(&mut s1, &mut s2);
        }
    }

    let mut factor = usize_to_f64(p)?;
    for k in 1..=max_d {
        for j in 0..=p {
            let scaled = get2(&ders, k, j)? * factor;
            set2(&mut ders, k, j, scaled)?;
        }
        if k < max_d {
            factor *= usize_to_f64(p - k)?;
        }
    }
    Ok(ders)
}

fn get2(mat: &[Vec<f64>], r: usize, c: usize) -> Result<f64, GeomError> {
    mat.get(r).and_then(|row| row.get(c)).copied().ok_or(GeomError::IndexOverflow)
}

fn set2(mat: &mut [Vec<f64>], r: usize, c: usize, val: f64) -> Result<(), GeomError> {
    let slot = mat.get_mut(r).and_then(|row| row.get_mut(c)).ok_or(GeomError::IndexOverflow)?;
    *slot = val;
    Ok(())
}

pub(crate) fn usize_to_f64(val: usize) -> Result<f64, GeomError> {
    let narrow = u32::try_from(val).map_err(|_err| GeomError::IndexOverflow)?;
    Ok(f64::from(narrow))
}

pub(crate) fn usize_to_u32(val: usize) -> Result<u32, GeomError> {
    u32::try_from(val).map_err(|_err| GeomError::IndexOverflow)
}
