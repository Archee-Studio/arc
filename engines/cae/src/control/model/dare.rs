use super::super::ControlError;
use super::super::mat::{
    DenseMat, dot_self, dot_slice, mat_mul_flat, mat_mul_t_flat, mat_t_mul_flat, sym_flat,
};

const PIVOT_EPS: f64 = 1e-14;
const DARE_TOL: f64 = 1e-12;
const SDA_TOL: f64 = 1e-13;
const DARE_MAX_ITERS: usize = 2000;
const SDA_MAX_ITERS: usize = 60;
const LYAP_MAX_ITERS: usize = 40;
const LYAP_TOL: f64 = 1e-12;

pub(super) struct LqrSys<'a> {
    pub(super) n: usize,
    pub(super) m: usize,
    pub(super) a: &'a [f64],
    pub(super) b: &'a [f64],
    pub(super) q: &'a [f64],
    pub(super) r: &'a [f64],
}

fn chol_in_place(n: usize, l: &mut [f64]) -> bool {
    for row in 0..n {
        let (prev, rest) = l.split_at_mut(row.saturating_mul(n));
        let Some(r_slice) = rest.get_mut(..n) else {
            return false;
        };
        for col in 0..row {
            let cb = col.saturating_mul(n);
            let Some(c_slice) = prev.get(cb..cb.saturating_add(col.saturating_add(1))) else {
                return false;
            };
            let Some((&pivot, c_head)) = c_slice.split_last() else {
                return false;
            };
            if !pivot.is_finite() || pivot.abs() <= 1e-15 {
                return false;
            }
            let dot = dot_slice(r_slice.get(..col).unwrap_or(&[]), c_head);
            if let Some(slot) = r_slice.get_mut(col) {
                *slot = (*slot - dot) / pivot;
            }
        }
        let dot = dot_self(r_slice.get(..row).unwrap_or(&[]));
        let Some(diag) = r_slice.get_mut(row) else {
            return false;
        };
        let rem = *diag - dot;
        if !rem.is_finite() || rem <= 0.0 {
            return false;
        }
        *diag = rem.sqrt();
    }
    true
}

fn solve_spd_multi(n: usize, cols: usize, l: &[f64], rhs: &[f64], out: &mut [f64]) {
    for r in 0..n {
        let l_row = l.get(r * n..r * n + r).unwrap_or(&[]);
        let diag = l.get(r * n + r).copied().unwrap_or(1.0);
        for c in 0..cols {
            let mut sum = rhs.get(r * cols + c).copied().unwrap_or(0.0);
            for (k, &lv) in l_row.iter().enumerate() {
                sum -= lv * out.get(k * cols + c).copied().unwrap_or(0.0);
            }
            if let Some(slot) = out.get_mut(r * cols + c) {
                *slot = sum / diag;
            }
        }
    }
    for r in (0..n).rev() {
        let l_row = l.get(r * n..r * n + r).unwrap_or(&[]);
        let diag = l.get(r * n + r).copied().unwrap_or(1.0);
        for c in 0..cols {
            let val = out.get(r * cols + c).copied().unwrap_or(0.0) / diag;
            if let Some(slot) = out.get_mut(r * cols + c) {
                *slot = val;
            }
            for (k, &lv) in l_row.iter().enumerate() {
                if let Some(slot) = out.get_mut(k * cols + c) {
                    *slot -= lv * val;
                }
            }
        }
    }
}

fn lu_factor(n: usize, a: &mut [f64], piv: &mut [usize]) -> bool {
    for (i, slot) in piv.iter_mut().take(n).enumerate() {
        *slot = i;
    }
    for k in 0..n {
        let mut best_r = k;
        let mut best_v = a.get(k * n + k).copied().unwrap_or(0.0).abs();
        for r in (k + 1)..n {
            let cand = a.get(r * n + k).copied().unwrap_or(0.0).abs();
            if cand > best_v {
                best_v = cand;
                best_r = r;
            }
        }
        if best_v <= PIVOT_EPS || !best_v.is_finite() {
            return false;
        }
        if best_r != k {
            piv.swap(k, best_r);
            for c in 0..n {
                a.swap(k * n + c, best_r * n + c);
            }
        }
        let diag = a.get(k * n + k).copied().unwrap_or(1.0);
        for r in (k + 1)..n {
            let factor = a.get(r * n + k).copied().unwrap_or(0.0) / diag;
            if let Some(slot) = a.get_mut(r * n + k) {
                *slot = factor;
            }
            let (top, bot) = a.split_at_mut(r * n);
            let k_tail = top.get(k * n + k + 1..k * n + n).unwrap_or(&[]);
            let r_tail = bot.get_mut(k + 1..n).unwrap_or(&mut []);
            for (dst, &kv) in r_tail.iter_mut().zip(k_tail.iter()) {
                *dst -= factor * kv;
            }
        }
    }
    true
}

fn lu_solve(n: usize, cols: usize, lu: &[f64], piv: &[usize], rhs: &[f64], out: &mut [f64]) {
    for r in 0..n {
        let pr = piv.get(r).copied().unwrap_or(r);
        if let (Some(dst), Some(src)) = (
            out.get_mut(r * cols..(r + 1) * cols),
            rhs.get(pr * cols..(pr + 1) * cols),
        ) {
            dst.copy_from_slice(src);
        }
    }
    for k in 0..n {
        let (top, bot) = out.split_at_mut((k + 1) * cols);
        let k_row = top.get(k * cols..(k + 1) * cols).unwrap_or(&[]);
        for r in (k + 1)..n {
            let lv = lu.get(r * n + k).copied().unwrap_or(0.0);
            let off = (r - k - 1) * cols;
            if let Some(r_row) = bot.get_mut(off..off + cols) {
                for (dst, &kv) in r_row.iter_mut().zip(k_row.iter()) {
                    *dst -= lv * kv;
                }
            }
        }
    }
    for k in (0..n).rev() {
        let diag = lu.get(k * n + k).copied().unwrap_or(1.0);
        let (top, bot) = out.split_at_mut(k * cols);
        let k_row = bot.get_mut(..cols).unwrap_or(&mut []);
        for dst in k_row.iter_mut() {
            *dst /= diag;
        }
        for r in 0..k {
            let uv = lu.get(r * n + k).copied().unwrap_or(0.0);
            if let Some(r_row) = top.get_mut(r * cols..(r + 1) * cols) {
                for (dst, &kv) in r_row.iter_mut().zip(k_row.iter()) {
                    *dst -= uv * kv;
                }
            }
        }
    }
}

fn solve_gain(sys: &LqrSys<'_>, p: &[f64], gain: &mut [f64]) -> bool {
    let (n, m) = (sys.n, sys.m);
    let mut pb = [0.0_f64; 32];
    let mut s = [0.0_f64; 16];
    let mut pa = [0.0_f64; 64];
    let mut btpa = [0.0_f64; 32];
    let (Some(pb_s), Some(s_s), Some(pa_s), Some(btpa_s)) = (
        pb.get_mut(..n * m),
        s.get_mut(..m * m),
        pa.get_mut(..n * n),
        btpa.get_mut(..n * m),
    ) else {
        return false;
    };
    mat_mul_flat(n, n, m, p, sys.b, pb_s);
    mat_t_mul_flat(m, n, m, sys.b, pb_s, s_s);
    for (slot, &rv) in s_s.iter_mut().zip(sys.r.iter()) {
        *slot += rv;
    }
    sym_flat(m, s_s);
    if !chol_in_place(m, s_s) {
        return false;
    }
    mat_mul_flat(n, n, n, p, sys.a, pa_s);
    mat_t_mul_flat(m, n, n, sys.b, pa_s, btpa_s);
    solve_spd_multi(m, n, s_s, btpa_s, gain);
    true
}

fn bellman_ok(sys: &LqrSys<'_>, p: &[f64], gain: &[f64]) -> bool {
    let (n, m) = (sys.n, sys.m);
    let nn = n * n;
    let mut pb = [0.0_f64; 32];
    let mut pa = [0.0_f64; 64];
    let mut atpa = [0.0_f64; 64];
    let mut pbg = [0.0_f64; 64];
    let mut atpbg = [0.0_f64; 64];
    let (Some(pb_s), Some(pa_s), Some(atpa_s), Some(pbg_s), Some(atpbg_s)) = (
        pb.get_mut(..n * m),
        pa.get_mut(..nn),
        atpa.get_mut(..nn),
        pbg.get_mut(..nn),
        atpbg.get_mut(..nn),
    ) else {
        return false;
    };
    mat_mul_flat(n, n, m, p, sys.b, pb_s);
    mat_mul_flat(n, n, n, p, sys.a, pa_s);
    mat_t_mul_flat(n, n, n, sys.a, pa_s, atpa_s);
    mat_mul_flat(n, m, n, pb_s, gain, pbg_s);
    mat_t_mul_flat(n, n, n, sys.a, pbg_s, atpbg_s);
    let mut err = 0.0_f64;
    let mut scale = 1.0_f64;
    for i in 0..nn {
        let pv = p.get(i).copied().unwrap_or(0.0);
        if !pv.is_finite() {
            return false;
        }
        let rhs = sys.q.get(i).copied().unwrap_or(0.0) + atpa_s.get(i).copied().unwrap_or(0.0)
            - atpbg_s.get(i).copied().unwrap_or(0.0);
        err = err.max((pv - rhs).abs());
        scale = scale.max(pv.abs());
    }
    err <= 1e-9 * scale
}

fn solve_dare_sda(sys: &LqrSys<'_>, p_out: &mut [f64]) -> Option<usize> {
    let (n, m) = (sys.n, sys.m);
    let (nn, nm, mm) = (n * n, n * m, m * m);
    let mut r_chol = [0.0_f64; 16];
    let rc = r_chol.get_mut(..mm)?;
    rc.copy_from_slice(sys.r);
    if !chol_in_place(m, rc) {
        return None;
    }
    let mut bt = [0.0_f64; 32];
    for row in 0..n {
        for col in 0..m {
            if let Some(slot) = bt.get_mut(col * n + row) {
                *slot = sys.b.get(row * m + col).copied().unwrap_or(0.0);
            }
        }
    }
    let mut rinv_bt = [0.0_f64; 32];
    let rbt = rinv_bt.get_mut(..nm)?;
    solve_spd_multi(m, n, rc, bt.get(..nm)?, rbt);
    let mut g = [0.0_f64; 64];
    let g_s = g.get_mut(..nn)?;
    mat_mul_flat(n, m, n, sys.b, rbt, g_s);
    sym_flat(n, g_s);

    let mut ak = [0.0_f64; 64];
    let ak_s = ak.get_mut(..nn)?;
    ak_s.copy_from_slice(sys.a);
    let mut hk = [0.0_f64; 64];
    let hk_s = hk.get_mut(..nn)?;
    hk_s.copy_from_slice(sys.q);

    let mut mat_m = [0.0_f64; 64];
    let mut wa = [0.0_f64; 64];
    let mut wg = [0.0_f64; 64];
    let mut tmp = [0.0_f64; 64];
    let mut a_next = [0.0_f64; 64];
    let mut g_next = [0.0_f64; 64];
    let mut h_next = [0.0_f64; 64];
    let mut piv = [0usize; 8];

    let mm_s = mat_m.get_mut(..nn)?;
    let wa_s = wa.get_mut(..nn)?;
    let wg_s = wg.get_mut(..nn)?;
    let tmp_s = tmp.get_mut(..nn)?;
    let an_s = a_next.get_mut(..nn)?;
    let gn_s = g_next.get_mut(..nn)?;
    let hn_s = h_next.get_mut(..nn)?;
    let piv_s = piv.get_mut(..n)?;

    for iter in 0..SDA_MAX_ITERS {
        mat_mul_flat(n, n, n, g_s, hk_s, mm_s);
        for d in 0..n {
            if let Some(slot) = mm_s.get_mut(d * n + d) {
                *slot += 1.0;
            }
        }
        if !lu_factor(n, mm_s, piv_s) {
            return None;
        }
        lu_solve(n, n, mm_s, piv_s, ak_s, wa_s);
        lu_solve(n, n, mm_s, piv_s, g_s, wg_s);

        mat_mul_flat(n, n, n, ak_s, wa_s, an_s);
        mat_mul_t_flat(n, n, n, wg_s, ak_s, tmp_s);
        mat_mul_flat(n, n, n, ak_s, tmp_s, gn_s);
        for (dst, &gv) in gn_s.iter_mut().zip(g_s.iter()) {
            *dst += gv;
        }
        sym_flat(n, gn_s);

        mat_mul_flat(n, n, n, hk_s, wa_s, tmp_s);
        mat_t_mul_flat(n, n, n, ak_s, tmp_s, hn_s);
        let mut diff = 0.0_f64;
        let mut scale = 1.0_f64;
        for (dst, &hv) in hn_s.iter_mut().zip(hk_s.iter()) {
            let nv = hv + *dst;
            if !nv.is_finite() {
                return None;
            }
            diff = diff.max((nv - hv).abs());
            scale = scale.max(nv.abs());
            *dst = nv;
        }
        sym_flat(n, hn_s);

        ak_s.copy_from_slice(an_s);
        g_s.copy_from_slice(gn_s);
        hk_s.copy_from_slice(hn_s);
        if diff <= SDA_TOL * scale {
            p_out.copy_from_slice(hk_s);
            return Some(iter + 1);
        }
    }
    None
}

fn solve_dare_fixed(
    sys: &LqrSys<'_>,
    p_out: &mut [f64],
    gain: &mut [f64],
) -> Result<usize, ControlError> {
    let (n, m) = (sys.n, sys.m);
    let nn = n * n;
    p_out.copy_from_slice(sys.q);
    let mut pb = [0.0_f64; 32];
    let mut pa = [0.0_f64; 64];
    let mut atpa = [0.0_f64; 64];
    let mut pbg = [0.0_f64; 64];
    let mut p_next = [0.0_f64; 64];
    let (Some(pb_s), Some(pa_s), Some(atpa_s), Some(pbg_s), Some(pn_s)) = (
        pb.get_mut(..n * m),
        pa.get_mut(..nn),
        atpa.get_mut(..nn),
        pbg.get_mut(..nn),
        p_next.get_mut(..nn),
    ) else {
        return Err(ControlError::DidNotConverge);
    };
    for iter in 0..DARE_MAX_ITERS {
        if !solve_gain(sys, p_out, gain) {
            return Err(ControlError::SingularMatrix);
        }
        mat_mul_flat(n, n, m, p_out, sys.b, pb_s);
        mat_mul_flat(n, n, n, p_out, sys.a, pa_s);
        mat_t_mul_flat(n, n, n, sys.a, pa_s, atpa_s);
        mat_mul_flat(n, m, n, pb_s, gain, pbg_s);
        mat_t_mul_flat(n, n, n, sys.a, pbg_s, pn_s);
        for i in 0..nn {
            if let Some(slot) = pn_s.get_mut(i) {
                *slot = sys.q.get(i).copied().unwrap_or(0.0)
                    + atpa_s.get(i).copied().unwrap_or(0.0)
                    - *slot;
            }
        }
        sym_flat(n, pn_s);
        let mut diff = 0.0_f64;
        let mut scale = 1.0_f64;
        for (&nv, &ov) in pn_s.iter().zip(p_out.iter()) {
            diff = diff.max((nv - ov).abs());
            scale = scale.max(nv.abs());
        }
        p_out.copy_from_slice(pn_s);
        if diff <= DARE_TOL * scale {
            return Ok(iter + 1);
        }
    }
    Err(ControlError::DidNotConverge)
}

pub(super) fn solve_dare(
    sys: &LqrSys<'_>,
    p_out: &mut [f64],
    gain: &mut [f64],
) -> Result<usize, ControlError> {
    match solve_dare_sda(sys, p_out) {
        Some(iters) if solve_gain(sys, p_out, gain) && bellman_ok(sys, p_out, gain) => Ok(iters),
        _ => solve_dare_fixed(sys, p_out, gain),
    }
}

pub(super) fn solve_lyap_doubling(n: usize, a_cl: &[f64]) -> (DenseMat, bool) {
    let nn = n * n;
    let mut p_cl = DenseMat::identity(n);
    let mut ak = [0.0_f64; 64];
    let mut a_next = [0.0_f64; 64];
    let mut tmp = [0.0_f64; 64];
    let mut delta = [0.0_f64; 64];
    let (Some(ak_s), Some(an_s), Some(tmp_s), Some(d_s)) = (
        ak.get_mut(..nn),
        a_next.get_mut(..nn),
        tmp.get_mut(..nn),
        delta.get_mut(..nn),
    ) else {
        return (p_cl, false);
    };
    ak_s.copy_from_slice(a_cl);
    for _ in 0..LYAP_MAX_ITERS {
        mat_mul_flat(n, n, n, &p_cl.data, ak_s, tmp_s);
        mat_t_mul_flat(n, n, n, ak_s, tmp_s, d_s);
        let mut diff = 0.0_f64;
        let mut scale = 1.0_f64;
        for (dst, &dv) in p_cl.data.iter_mut().zip(d_s.iter()) {
            let nv = *dst + dv;
            if !nv.is_finite() {
                return (p_cl, false);
            }
            diff = diff.max(dv.abs());
            scale = scale.max(nv.abs());
            *dst = nv;
        }
        p_cl.symmetrize();
        mat_mul_flat(n, n, n, ak_s, ak_s, an_s);
        ak_s.copy_from_slice(an_s);
        if diff <= LYAP_TOL * scale {
            return (p_cl, true);
        }
    }
    (p_cl, false)
}
