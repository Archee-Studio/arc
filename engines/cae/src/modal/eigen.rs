use super::ModalError;

const TQLI_EPS: f64 = 2.220_446_049_250_313e-16;
const MAX_TQLI_ITERS: usize = 60;

pub(super) fn sget(data: &[f64], idx: usize) -> f64 {
    data.get(idx).copied().unwrap_or(0.0)
}

pub(super) fn sset(data: &mut [f64], idx: usize, value: f64) {
    if let Some(slot) = data.get_mut(idx) {
        *slot = value;
    }
}

pub(super) fn at(data: &[f64], n: usize, row: usize, col: usize) -> f64 {
    sget(data, row.saturating_mul(n).saturating_add(col))
}

fn set_at(data: &mut [f64], n: usize, row: usize, col: usize, value: f64) {
    sset(data, row.saturating_mul(n).saturating_add(col), value);
}

fn pythag(a: f64, b: f64) -> f64 {
    let aa = a.abs();
    let ab = b.abs();
    if aa > ab {
        let r = ab / aa;
        aa * (1.0 + r * r).sqrt()
    } else if ab <= 0.0 {
        0.0
    } else {
        let r = aa / ab;
        ab * (1.0 + r * r).sqrt()
    }
}

pub(super) fn dot_slice(left: &[f64], right: &[f64]) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0, 0.0, 0.0, 0.0);
    let (lc_all, l_rem) = left.as_chunks::<4>();
    let (rc_all, r_rem) = right.as_chunks::<4>();
    for ([a0, a1, a2, a3], [b0, b1, b2, b3]) in lc_all.iter().zip(rc_all.iter()) {
        s0 += a0 * b0;
        s1 += a1 * b1;
        s2 += a2 * b2;
        s3 += a3 * b3;
    }
    let rem: f64 = l_rem.iter().zip(r_rem.iter()).map(|(a, b)| a * b).sum();
    (s0 + s1) + (s2 + s3) + rem
}

pub(super) fn mat_vec_into(n: usize, matrix: &[f64], vector: &[f64], out: &mut [f64]) {
    for (row, slot) in matrix.chunks_exact(n).zip(out.iter_mut()) {
        *slot = dot_slice(row, vector);
    }
}

pub(super) fn bilinear(n: usize, left: &[f64], matrix: &[f64], right: &[f64]) -> f64 {
    matrix
        .chunks_exact(n)
        .zip(left.iter())
        .map(|(row, &lv)| lv * dot_slice(row, right))
        .sum()
}

pub(super) fn cholesky_lower_in_place(n: usize, lower: &mut [f64]) -> Result<(), ModalError> {
    for row in 0..n {
        let (prev, rest) = lower.split_at_mut(row.saturating_mul(n));
        let Some(r_slice) = rest.get_mut(..n) else {
            return Err(ModalError::NotPositiveDefinite { dof: row });
        };
        for col in 0..row {
            let cb = col.saturating_mul(n);
            let Some(c_slice) = prev.get(cb..cb.saturating_add(col.saturating_add(1))) else {
                return Err(ModalError::NotPositiveDefinite { dof: col });
            };
            let Some((&pivot, c_head)) = c_slice.split_last() else {
                return Err(ModalError::NotPositiveDefinite { dof: col });
            };
            if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
                return Err(ModalError::NotPositiveDefinite { dof: col });
            }
            let dot = dot_slice(r_slice.get(..col).unwrap_or(&[]), c_head);
            if let Some(slot) = r_slice.get_mut(col) {
                *slot = (*slot - dot) / pivot;
            }
        }
        let head = r_slice.get(..row).unwrap_or(&[]);
        let dot = dot_slice(head, head);
        let Some(diag) = r_slice.get_mut(row) else {
            return Err(ModalError::NotPositiveDefinite { dof: row });
        };
        let rem = *diag - dot;
        if !rem.is_finite() || rem <= 0.0 {
            return Err(ModalError::NotPositiveDefinite { dof: row });
        }
        *diag = rem.sqrt();
    }
    Ok(())
}

pub(super) fn reduce_generalized_in_place(n: usize, lower: &[f64], buf: &mut [f64]) {
    for i in 0..n {
        let ib = i.saturating_mul(n);
        let (prev, rest) = buf.split_at_mut(ib);
        let Some(row_i) = rest.get_mut(..n) else {
            break;
        };
        if let Some(l_row) = lower.get(ib..ib.saturating_add(i.saturating_add(1))) {
            for (&lik, row_k) in l_row.iter().take(i).zip(prev.chunks_exact(n)) {
                for (dst, &src) in row_i.iter_mut().zip(row_k) {
                    *dst -= lik * src;
                }
            }
            let inv_diag = 1.0 / sget(l_row, i);
            for dst in row_i.iter_mut() {
                *dst *= inv_diag;
            }
        }
    }
    for (i, row_i) in buf.chunks_exact_mut(n).enumerate() {
        for j in 0..=i {
            let jb = j.saturating_mul(n);
            if let Some(l_row) = lower.get(jb..jb.saturating_add(j.saturating_add(1))) {
                let dot = dot_slice(row_i.get(..j).unwrap_or(&[]), l_row.get(..j).unwrap_or(&[]));
                let inv_diag = 1.0 / sget(l_row, j);
                if let Some(slot) = row_i.get_mut(j) {
                    *slot = (*slot - dot) * inv_diag;
                }
            }
        }
    }
}

pub(super) fn solve_upper_transpose_into(
    n: usize,
    lower: &[f64],
    rhs: &[f64],
    out: &mut [f64],
) -> Result<(), ModalError> {
    out.copy_from_slice(rhs);
    for row in (0..n).rev() {
        let pivot = at(lower, n, row, row);
        if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
            return Err(ModalError::NotPositiveDefinite { dof: row });
        }
        let val = sget(out, row) / pivot;
        sset(out, row, val);
        if let Some(l_row) =
            lower.get(row.saturating_mul(n)..row.saturating_mul(n).saturating_add(row))
        {
            for (dst, &lrk) in out.iter_mut().zip(l_row) {
                *dst -= lrk * val;
            }
        }
    }
    Ok(())
}

fn tred2_step(n: usize, i: usize, z: &mut [f64], d: &mut [f64], e: &mut [f64]) {
    let l = i - 1;
    if l == 0 {
        sset(e, i, at(z, n, i, 0));
        sset(d, i, 0.0);
        return;
    }
    let (top, bot) = z.split_at_mut(i.saturating_mul(n));
    let Some(u) = bot.get_mut(..i) else {
        return;
    };
    let scale: f64 = u.iter().map(|v| v.abs()).sum();
    if scale <= 0.0 {
        sset(e, i, sget(u, l));
        sset(d, i, 0.0);
        return;
    }
    let inv_scale = 1.0 / scale;
    let mut h = 0.0_f64;
    for val in u.iter_mut() {
        let s = *val * inv_scale;
        *val = s;
        h += s * s;
    }
    if h <= 0.0 {
        sset(e, i, 0.0);
        sset(d, i, 0.0);
        return;
    }
    let f = sget(u, l);
    let g = if f >= 0.0 { -h.sqrt() } else { h.sqrt() };
    sset(e, i, scale * g);
    h -= f * g;
    sset(u, l, f - g);
    let Some(e_head) = e.get_mut(..i) else {
        return;
    };
    e_head.fill(0.0);
    let inv_h = 1.0 / h;
    for (j, row_j) in top.chunks_exact_mut(n).enumerate() {
        let uj = sget(u, j);
        sset(row_j, i, uj * inv_h);
        let mut acc = sget(e_head, j);
        if let (Some(j_head), Some(u_head)) = (row_j.get(..j), u.get(..j)) {
            for ((&zjk, &uk), ek) in j_head.iter().zip(u_head).zip(e_head.iter_mut()) {
                acc += zjk * uk;
                *ek += zjk * uj;
            }
        }
        sset(e_head, j, acc + sget(row_j, j) * uj);
    }
    let mut fsum = 0.0_f64;
    for (ek, &uk) in e_head.iter_mut().zip(u.iter()) {
        *ek *= inv_h;
        fsum += *ek * uk;
    }
    let hh = fsum / (h + h);
    for (j, row_j) in top.chunks_exact_mut(n).enumerate() {
        let f3 = sget(u, j);
        let g3 = sget(e_head, j) - hh * f3;
        sset(e_head, j, g3);
        if let Some(j_sub) = row_j.get_mut(..=j) {
            for ((dst, &ek), &uk) in j_sub.iter_mut().zip(e_head.iter()).zip(u.iter()) {
                *dst -= f3 * ek + g3 * uk;
            }
        }
    }
    sset(d, i, h);
}

fn tred2_accumulate_q(n: usize, z: &mut [f64], d: &mut [f64], w: &mut [f64]) {
    sset(d, 0, 0.0);
    for i in 0..n {
        let (top, bot) = z.split_at_mut(i.saturating_mul(n));
        let Some(row_i) = bot.get_mut(..n) else {
            break;
        };
        if sget(d, i) > 0.0
            && let Some(w_head) = w.get_mut(..i)
        {
            w_head.fill(0.0);
            for (&uk, row_k) in row_i.iter().take(i).zip(top.chunks_exact(n)) {
                for (wk, &zkj) in w_head.iter_mut().zip(row_k) {
                    *wk += uk * zkj;
                }
            }
            for row_k in top.chunks_exact_mut(n) {
                let vk = sget(row_k, i);
                for (zkj, &wj) in row_k.iter_mut().zip(w_head.iter()) {
                    *zkj -= wj * vk;
                }
            }
        }
        sset(d, i, sget(row_i, i));
        sset(row_i, i, 1.0);
        for j in 0..i {
            set_at(top, n, j, i, 0.0);
            sset(row_i, j, 0.0);
        }
    }
}

pub(super) fn transpose_square_in_place(n: usize, z: &mut [f64]) {
    for r in 0..n {
        for c in (r + 1)..n {
            let a = at(z, n, r, c);
            let b = at(z, n, c, r);
            set_at(z, n, r, c, b);
            set_at(z, n, c, r, a);
        }
    }
}

fn rotate_rows(n: usize, z: &mut [f64], i: usize, s: f64, c: f64) {
    let row_a = i.saturating_mul(n);
    let row_b = i.saturating_add(1).saturating_mul(n);
    let (top, bot) = z.split_at_mut(row_b);
    if let (Some(za), Some(zb)) = (
        top.get_mut(row_a..row_a.saturating_add(n)),
        bot.get_mut(..n),
    ) {
        for (av, bv) in za.iter_mut().zip(zb.iter_mut()) {
            let a = *av;
            let b = *bv;
            *bv = s * a + c * b;
            *av = c * a - s * b;
        }
    }
}

fn eigen_2x2(z: &mut [f64], d: &mut [f64]) -> usize {
    let a = at(z, 2, 0, 0);
    let b = at(z, 2, 1, 0);
    let c = at(z, 2, 1, 1);
    if b.abs() <= 0.0 {
        sset(d, 0, a);
        sset(d, 1, c);
        z.copy_from_slice(&[1.0, 0.0, 0.0, 1.0]);
        return 0;
    }
    let tau = (c - a) / (2.0 * b);
    let t = if tau >= 0.0 {
        1.0 / (tau + pythag(tau, 1.0))
    } else {
        -1.0 / (-tau + pythag(tau, 1.0))
    };
    let cs = 1.0 / pythag(t, 1.0);
    let sn = t * cs;
    sset(d, 0, a - t * b);
    sset(d, 1, c + t * b);
    z.copy_from_slice(&[cs, -sn, sn, cs]);
    1
}

fn tqli_step(n: usize, l: usize, m: usize, z: &mut [f64], d: &mut [f64], e: &mut [f64]) {
    let el = sget(e, l);
    let mut g = (sget(d, l + 1) - sget(d, l)) / (2.0 * el);
    let mut r = pythag(g, 1.0);
    g = sget(d, m) - sget(d, l) + el / (g + r.copysign(g));
    let (mut s, mut c, mut p) = (1.0_f64, 1.0_f64, 0.0_f64);
    for i in (l..m).rev() {
        let ei = sget(e, i);
        let (f, b) = (s * ei, c * ei);
        r = pythag(f, g);
        sset(e, i + 1, r);
        if r <= 0.0 {
            sset(d, i + 1, sget(d, i + 1) - p);
            sset(e, m, 0.0);
            return;
        }
        s = f / r;
        c = g / r;
        g = sget(d, i + 1) - p;
        r = (sget(d, i) - g) * s + 2.0 * c * b;
        p = s * r;
        sset(d, i + 1, g + p);
        g = c * r - b;
        rotate_rows(n, z, i, s, c);
    }
    sset(d, l, sget(d, l) - p);
    sset(e, l, g);
    sset(e, m, 0.0);
}

pub(super) fn symmetric_eigen_transposed(
    n: usize,
    z: &mut [f64],
    d: &mut [f64],
    e: &mut [f64],
    w: &mut [f64],
) -> Result<usize, ModalError> {
    if n == 0 {
        return Ok(0);
    }
    if n == 1 {
        sset(d, 0, sget(z, 0));
        sset(z, 0, 1.0);
        return Ok(0);
    }
    if n == 2 {
        return Ok(eigen_2x2(z, d));
    }
    for i in (1..n).rev() {
        tred2_step(n, i, z, d, e);
    }
    sset(e, 0, 0.0);
    tred2_accumulate_q(n, z, d, w);
    transpose_square_in_place(n, z);
    for i in 1..n {
        sset(e, i - 1, sget(e, i));
    }
    sset(e, n - 1, 0.0);
    let mut total_iters = 0usize;
    for l in 0..n {
        let mut iter = 0usize;
        loop {
            let mut m = l;
            while m + 1 < n {
                let dd = sget(d, m).abs() + sget(d, m + 1).abs();
                if sget(e, m).abs() <= TQLI_EPS * dd {
                    break;
                }
                m += 1;
            }
            if m == l {
                break;
            }
            if iter >= MAX_TQLI_ITERS {
                return Err(ModalError::DidNotConverge {
                    sweeps: MAX_TQLI_ITERS,
                });
            }
            iter += 1;
            total_iters += 1;
            tqli_step(n, l, m, z, d, e);
        }
    }
    Ok(total_iters)
}
