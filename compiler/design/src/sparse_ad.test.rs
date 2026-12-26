use super::{AdTape, AdWorkspace, Dual, Var};

fn assert_close(a: f64, b: f64, tol: f64) {
    assert!(
        (a - b).abs() < tol,
        "expected {a} ~ {b} (diff {}, tol {tol})",
        (a - b).abs()
    );
}

fn build_all_ops_tape() -> AdTape {
    let mut t = AdTape::new();
    let (x0, x1, x2) = (t.input(), t.input(), t.input());
    let (c, c2, c15, c08, c12) = (
        t.constant(0.35),
        t.constant(2.0),
        t.constant(1.5),
        t.constant(0.8),
        t.constant(1.2),
    );
    let a = t.add(x0, x1);
    let s = t.sub(a, c);
    let m = t.mul(s, x2);
    let den = t.add(x0, c2);
    let d = t.div(m, den);
    let n = t.neg(d);
    let sx0 = t.sin(x0);
    let cx1 = t.cos(x1);
    let tr = t.add(sx0, cx1);
    let cx2 = t.mul(c, x2);
    let ex = t.exp(cx2);
    let sq1 = t.sq(x1);
    let lp = t.add(sq1, c15);
    let lg = t.ln(lp);
    let sq0 = t.sq(x0);
    let rp = t.add(sq0, c08);
    let rt = t.sqrt(rp);
    let xp = t.add(x2, c12);
    let pw = t.pow_const(xp, 2.5);
    let hy = t.hypot(x0, x1);
    let at = t.atan2(x1, x0);
    let s1 = t.add(n, tr);
    let s2 = t.add(ex, lg);
    let s3 = t.add(rt, pw);
    let s4 = t.add(hy, at);
    let sa = t.add(s1, s2);
    let sb = t.add(s3, s4);
    let y0 = t.add(sa, sb);
    let hy_tr = t.mul(hy, tr);
    let at_ex = t.div(at, ex);
    let y1 = t.sub(hy_tr, at_ex);
    t.output(y0);
    t.output(y1);
    t
}

#[test]
fn dual_matches_all_ops_central_fd() {
    let h = 1e-6;
    let (x0, x1) = (1.1, 0.7);
    let eval = |da: Dual, db: Dual| {
        ((da.sin() + db.cos()) * (da.exp() / (db + Dual::constant(2.0)))) - (-da)
            + da.ln()
            + db.sqrt()
            + da.sq()
            + db.pow_const(2.3)
            + da.hypot(db)
            + db.atan2(da)
    };
    let d0 = eval(Dual::variable(x0), Dual::constant(x1)).dot;
    let fd0 = (eval(Dual::constant(x0 + h), Dual::constant(x1)).val
        - eval(Dual::constant(x0 - h), Dual::constant(x1)).val)
        / (2.0 * h);
    assert_close(d0, fd0, 1e-8);
    let d1 = eval(Dual::constant(x0), Dual::variable(x1)).dot;
    let fd1 = (eval(Dual::constant(x0), Dual::constant(x1 + h)).val
        - eval(Dual::constant(x0), Dual::constant(x1 - h)).val)
        / (2.0 * h);
    assert_close(d1, fd1, 1e-8);
}

#[test]
fn forward_jvp_reverse_vjp_and_fd_agree() {
    let tape = build_all_ops_tape();
    let (x, v, w, h) = ([1.2, 0.8, 0.6], [0.4, -0.7, 0.9], [1.3, -0.5], 1e-6);
    let (Ok(jv), Ok(vj)) = (tape.forward_jvp(&x, &v), tape.reverse_vjp(&x, &w)) else {
        assert!(tape.forward_jvp(&x, &v).is_ok());
        return;
    };
    let xp = [x[0] + h * v[0], x[1] + h * v[1], x[2] + h * v[2]];
    let xm = [x[0] - h * v[0], x[1] - h * v[1], x[2] - h * v[2]];
    let (Ok(yp), Ok(ym)) = (tape.eval(&xp), tape.eval(&xm)) else {
        assert!(tape.eval(&xp).is_ok());
        return;
    };
    for k in 0..2 {
        let fd =
            (yp.get(k).copied().unwrap_or(0.0) - ym.get(k).copied().unwrap_or(0.0)) / (2.0 * h);
        assert_close(jv.get(k).copied().unwrap_or(0.0), fd, 1e-8);
    }
    let lhs = w[0] * jv.first().copied().unwrap_or(0.0) + w[1] * jv.get(1).copied().unwrap_or(0.0);
    let rhs = vj.first().copied().unwrap_or(0.0) * v[0]
        + vj.get(1).copied().unwrap_or(0.0) * v[1]
        + vj.get(2).copied().unwrap_or(0.0) * v[2];
    assert_close(lhs, rhs, 1e-12);
}

#[test]
fn pow_const_zero_has_zero_derivative_and_empty_sparsity() {
    let mut t = AdTape::new();
    let x = t.input();
    let y = t.pow_const(x, 0.0);
    t.output(y);
    let Ok(sp) = t.sparsity() else {
        assert!(t.sparsity().is_ok());
        return;
    };
    assert_eq!(sp.nnz(), 0);
    let Ok(jvp) = t.forward_jvp(&[0.0], &[1.0]) else {
        assert!(t.forward_jvp(&[0.0], &[1.0]).is_ok());
        return;
    };
    assert_close(jvp.first().copied().unwrap_or(1.0), 0.0, 1e-15);
}

fn build_banded_tape(n: usize, bw: usize) -> AdTape {
    let mut t = AdTape::new();
    let vars: Vec<Var> = (0..n).map(|_| t.input()).collect();
    let (c02, c01, c10) = (t.constant(0.2), t.constant(0.1), t.constant(1.0));
    for i in 0..n {
        let Some(&xi) = vars.get(i) else { continue };
        let sqx = t.sq(xi);
        let snx = t.sin(xi);
        let mut r = t.add(sqx, snx);
        if i >= 1
            && let Some(&xm1) = vars.get(i - 1)
        {
            let cs = t.cos(xm1);
            let tm = t.mul(c02, cs);
            r = t.sub(r, tm);
        }
        if bw >= 2
            && i >= 2
            && let Some(&xm2) = vars.get(i - 2)
        {
            let sc = t.mul(c01, xm2);
            let ex = t.exp(sc);
            let tm = t.mul(c01, ex);
            r = t.add(r, tm);
        }
        if i + 1 < n
            && let Some(&xp1) = vars.get(i + 1)
        {
            let hy = t.hypot(xi, xp1);
            let tm = t.mul(c02, hy);
            r = t.add(r, tm);
        }
        if bw >= 2
            && i + 2 < n
            && let Some(&xp2) = vars.get(i + 2)
        {
            let num = t.mul(c01, xp2);
            let den = t.add(sqx, c10);
            let tm = t.div(num, den);
            r = t.sub(r, tm);
        }
        if bw >= 3
            && i + 3 < n
            && let Some(&xp3) = vars.get(i + 3)
        {
            let tm = t.mul(c01, xp3);
            r = t.add(r, tm);
        }
        if bw >= 3
            && i >= 3
            && let Some(&xm3) = vars.get(i - 3)
        {
            let tm = t.mul(c01, xm3);
            r = t.sub(r, tm);
        }
        t.output(r);
    }
    t
}

#[test]
fn pentadiagonal_200_sparsity_coloring_and_exact_jacobian() {
    let n = 200usize;
    let tape = build_banded_tape(n, 2);
    let inputs: Vec<f64> = (0..n)
        .map(|i| 0.3 + 0.01 * f64::from(u16::try_from(i % 97).unwrap_or(0)))
        .collect();
    let Ok(sp) = tape.sparsity() else {
        assert!(tape.sparsity().is_ok());
        return;
    };
    assert_eq!(sp.num_rows, n);
    assert_eq!(sp.num_cols, n);
    for row in 0..n {
        let (lo, hi) = (row.saturating_sub(2), (row + 2).min(n - 1));
        for col in 0..n {
            assert_eq!(sp.contains(row, col), col >= lo && col <= hi);
        }
    }
    let coloring = sp.color_columns();
    assert!(
        coloring.num_colors <= 5,
        "expected <= 5 colors, got {}",
        coloring.num_colors
    );
    let mut ws = AdWorkspace::new();
    let Ok(sjac) = tape.sparse_jacobian_colored_with(&inputs, &sp, &coloring, &mut ws) else {
        assert!(tape.sparse_jacobian_colored(&inputs).is_ok());
        return;
    };
    let (mut tangent, mut col_out) = (vec![0.0; n], vec![0.0; n]);
    for col in 0..n {
        if let Some(s) = tangent.get_mut(col) {
            *s = 1.0;
        }
        assert!(
            tape.forward_jvp_into(&inputs, &tangent, &mut col_out, &mut ws)
                .is_ok()
        );
        for row in 0..n {
            assert_close(
                sjac.get(row, col),
                col_out.get(row).copied().unwrap_or(0.0),
                1e-13,
            );
        }
        if let Some(s) = tangent.get_mut(col) {
            *s = 0.0;
        }
    }
}

#[test]
fn heptadiagonal_multi_batch_and_tridiagonal_paths_match_jvp() {
    for bw in [1usize, 3] {
        let n = 30usize;
        let tape = build_banded_tape(n, bw);
        let inputs: Vec<f64> = (0..n)
            .map(|i| 0.4 + 0.02 * f64::from(u16::try_from(i).unwrap_or(0)))
            .collect();
        let Ok(sjac) = tape.sparse_jacobian_colored(&inputs) else {
            assert!(tape.sparse_jacobian_colored(&inputs).is_ok());
            return;
        };
        let mut ws = AdWorkspace::new();
        let (mut tangent, mut col_out) = (vec![0.0; n], vec![0.0; n]);
        for col in 0..n {
            if let Some(s) = tangent.get_mut(col) {
                *s = 1.0;
            }
            assert!(
                tape.forward_jvp_into(&inputs, &tangent, &mut col_out, &mut ws)
                    .is_ok()
            );
            for row in 0..n {
                assert_close(
                    sjac.get(row, col),
                    col_out.get(row).copied().unwrap_or(0.0),
                    1e-13,
                );
            }
            if let Some(s) = tangent.get_mut(col) {
                *s = 0.0;
            }
        }
    }
}

fn solve_coupled_newton(p0: f64, p1: f64) -> (f64, f64) {
    let (mut x0, mut x1) = (1.2, 0.6);
    for _ in 0..40 {
        let (f0, f1) = (x0 * x0 + x1 - p0, x0 - x1 * x1 - p1);
        let det = (2.0 * x0) * (-2.0 * x1) - 1.0;
        let (dx0, dx1) = (((-2.0 * x1) * f0 - f1) / det, (-f0 + (2.0 * x0) * f1) / det);
        x0 -= dx0;
        x1 -= dx1;
        if dx0.abs() + dx1.abs() < 1e-14 {
            break;
        }
    }
    (x0, x1)
}

#[test]
fn implicit_sensitivity_matches_fd_newton_solve() {
    let mut t = AdTape::new();
    let (x0, x1, p0, p1) = (t.input(), t.input(), t.input(), t.input());
    let sx0 = t.sq(x0);
    let sx1 = t.sq(x1);
    let a0 = t.add(sx0, x1);
    let f0 = t.sub(a0, p0);
    let s1 = t.sub(x0, sx1);
    let f1 = t.sub(s1, p1);
    t.output(f0);
    t.output(f1);

    let p = [2.5, 0.4];
    let (s0, s1v) = solve_coupled_newton(p[0], p[1]);
    let Ok(sens) = t.implicit_sensitivity(&[s0, s1v], &p) else {
        assert!(t.implicit_sensitivity(&[s0, s1v], &p).is_ok());
        return;
    };
    let h = 1e-6;
    let (p0p_x0, p0p_x1) = solve_coupled_newton(p[0] + h, p[1]);
    let (p0m_x0, p0m_x1) = solve_coupled_newton(p[0] - h, p[1]);
    let (p1p_x0, p1p_x1) = solve_coupled_newton(p[0], p[1] + h);
    let (p1m_x0, p1m_x1) = solve_coupled_newton(p[0], p[1] - h);
    assert_close(
        sens.first().copied().unwrap_or(0.0),
        (p0p_x0 - p0m_x0) / (2.0 * h),
        1e-9,
    );
    assert_close(
        sens.get(2).copied().unwrap_or(0.0),
        (p0p_x1 - p0m_x1) / (2.0 * h),
        1e-9,
    );
    assert_close(
        sens.get(1).copied().unwrap_or(0.0),
        (p1p_x0 - p1m_x0) / (2.0 * h),
        1e-9,
    );
    assert_close(
        sens.get(3).copied().unwrap_or(0.0),
        (p1p_x1 - p1m_x1) / (2.0 * h),
        1e-9,
    );
}

#[test]
fn emit_c99_and_rust_signatures_and_zero_heap() {
    let tape = build_all_ops_tape();
    let Ok(c99) = tape.emit_c99("eval_grad") else {
        assert!(tape.emit_c99("eval_grad").is_ok());
        return;
    };
    assert!(c99.contains("#include <math.h>"));
    assert!(c99.contains("void eval_grad(const double *x, double *y, double *g)"));
    assert!(c99.contains("y[0] = v") && c99.contains("y[1] = v"));
    assert!(c99.contains("g[0] += a") && c99.contains("g[2] += a"));
    assert!(!c99.contains("malloc") && !c99.contains("calloc"));

    let Ok(rs) = tape.emit_rust("eval_grad") else {
        assert!(tape.emit_rust("eval_grad").is_ok());
        return;
    };
    assert!(rs.contains("pub fn eval_grad(x: &[f64; 3], y: &mut [f64; 2], g: &mut [f64; 3])"));
    assert!(rs.contains("g.fill(0.0);") && rs.contains("y[0] = v") && rs.contains("g[0] += a"));
    assert!(!rs.contains("Vec") && !rs.contains("Box"));
    assert!(tape.emit_c99("1bad").is_err() && tape.emit_rust("a-b").is_err());
}

#[test]
fn workspace_reuse_matches_fresh_calls() {
    let tape = build_banded_tape(40, 2);
    let inputs: Vec<f64> = (0..40)
        .map(|i| 0.25 + 0.02 * f64::from(u16::try_from(i).unwrap_or(0)))
        .collect();
    let Ok(sp) = tape.sparsity() else {
        assert!(tape.sparsity().is_ok());
        return;
    };
    let coloring = sp.color_columns();
    let mut ws = AdWorkspace::new();
    let (mut vals1, mut vals2) = (vec![0.0; sp.nnz()], vec![0.0; sp.nnz()]);
    assert!(
        tape.sparse_jacobian_values_into(&inputs, &sp, &coloring, &mut vals1, &mut ws)
            .is_ok()
    );
    let inputs2: Vec<f64> = inputs.iter().map(|v| v + 0.15).collect();
    assert!(
        tape.sparse_jacobian_values_into(&inputs2, &sp, &coloring, &mut vals2, &mut ws)
            .is_ok()
    );
    let Ok(fresh) = tape.sparse_jacobian_colored(&inputs2) else {
        assert!(tape.sparse_jacobian_colored(&inputs2).is_ok());
        return;
    };
    for (a, b) in vals2.iter().zip(fresh.values.iter()) {
        assert_close(*a, *b, 1e-15);
    }
}
