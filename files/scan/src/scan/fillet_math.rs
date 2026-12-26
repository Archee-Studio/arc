use std::f64::consts::TAU;

pub(super) fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(super) fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub(super) fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn norm3(a: [f64; 3]) -> f64 {
    dot3(a, a).sqrt()
}

pub(super) fn normalize3(a: [f64; 3]) -> Option<[f64; 3]> {
    let n = norm3(a);
    if n < 1e-12 || !n.is_finite() {
        return None;
    }
    Some([a[0] / n, a[1] / n, a[2] / n])
}

pub(super) fn canonical_axis(axis: [f64; 3]) -> [f64; 3] {
    for c in axis {
        if c.abs() > 1e-6 {
            return if c < 0.0 { scale3(axis, -1.0) } else { axis };
        }
    }
    axis
}

pub(super) fn basis_from_axis(axis: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let ref_v = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize3(cross3(axis, ref_v)).unwrap_or([1.0, 0.0, 0.0]);
    (u, cross3(axis, u))
}

fn mat_get(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

fn mat_set(m: &mut [[f64; 3]; 3], r: usize, c: usize, val: f64) {
    if let Some(cell) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *cell = val;
    }
}

fn jacobi_pivot(a: &[[f64; 3]; 3]) -> (usize, usize, f64) {
    let mut best = (0_usize, 1_usize, a[0][1].abs());
    if a[0][2].abs() > best.2 {
        best = (0, 2, a[0][2].abs());
    }
    if a[1][2].abs() > best.2 {
        best = (1, 2, a[1][2].abs());
    }
    best
}

pub(super) fn smallest_eigenvector_3x3(mut a: [[f64; 3]; 3]) -> Option<[f64; 3]> {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..32 {
        let (p, q, max_off) = jacobi_pivot(&a);
        if max_off < 1e-12 {
            break;
        }
        let app = mat_get(&a, p, p);
        let aqq = mat_get(&a, q, q);
        let apq = mat_get(&a, p, q);
        let theta = 0.5 * (2.0 * apq).atan2(aqq - app);
        let c = theta.cos();
        let s = theta.sin();
        for k in 0..3 {
            if k != p && k != q {
                let akp = mat_get(&a, k, p);
                let akq = mat_get(&a, k, q);
                let np = c * akp - s * akq;
                let nq = s * akp + c * akq;
                mat_set(&mut a, k, p, np);
                mat_set(&mut a, p, k, np);
                mat_set(&mut a, k, q, nq);
                mat_set(&mut a, q, k, nq);
            }
            let vkp = mat_get(&v, k, p);
            let vkq = mat_get(&v, k, q);
            mat_set(&mut v, k, p, c * vkp - s * vkq);
            mat_set(&mut v, k, q, s * vkp + c * vkq);
        }
        mat_set(&mut a, p, p, c * c * app - 2.0 * s * c * apq + s * s * aqq);
        mat_set(&mut a, q, q, s * s * app + 2.0 * s * c * apq + c * c * aqq);
        mat_set(&mut a, p, q, 0.0);
        mat_set(&mut a, q, p, 0.0);
    }
    let mut best = (0_usize, a[0][0]);
    if a[1][1] < best.1 {
        best = (1, a[1][1]);
    }
    if a[2][2] < best.1 {
        best = (2, a[2][2]);
    }
    normalize3([
        mat_get(&v, 0, best.0),
        mat_get(&v, 1, best.0),
        mat_get(&v, 2, best.0),
    ])
}

pub(super) fn fit_line_2d(pts: &[[f64; 2]]) -> f64 {
    if pts.len() < 2 {
        return 0.0;
    }
    let n_f = f64::from(u32::try_from(pts.len()).unwrap_or(1));
    let (mut cxx, mut cyy, mut cxy) = (0.0_f64, 0.0_f64, 0.0_f64);
    for &[x, y] in pts {
        cxx += x * x;
        cyy += y * y;
        cxy += x * y;
    }
    let disc = ((cxx - cyy) * (cxx - cyy) + 4.0 * cxy * cxy).sqrt();
    let lam_min = 0.5 * ((cxx + cyy) - disc).max(0.0);
    (lam_min / n_f).sqrt()
}

fn solve_3x3(mut m: [[f64; 3]; 3], mut rhs: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let mut piv = col;
        let mut best = mat_get(&m, col, col).abs();
        for row in (col + 1)..3 {
            let val = mat_get(&m, row, col).abs();
            if val > best {
                best = val;
                piv = row;
            }
        }
        if best < 1e-12 {
            return None;
        }
        if piv != col {
            m.swap(piv, col);
            rhs.swap(piv, col);
        }
        let diag = mat_get(&m, col, col);
        for row in (col + 1)..3 {
            let factor = mat_get(&m, row, col) / diag;
            for k in col..3 {
                let val = mat_get(&m, row, k) - factor * mat_get(&m, col, k);
                mat_set(&mut m, row, k, val);
            }
            let rc = rhs.get(col).copied().unwrap_or(0.0);
            if let Some(cell) = rhs.get_mut(row) {
                *cell -= factor * rc;
            }
        }
    }
    let mut x = [0.0_f64; 3];
    for row in (0..3).rev() {
        let mut sum = rhs.get(row).copied().unwrap_or(0.0);
        for k in (row + 1)..3 {
            sum -= mat_get(&m, row, k) * x.get(k).copied().unwrap_or(0.0);
        }
        if let Some(slot) = x.get_mut(row) {
            *slot = sum / mat_get(&m, row, row);
        }
    }
    Some(x)
}

fn circle_lm_step(pts: &[[f64; 2]], cx: f64, cy: f64, r: f64, lambda: f64) -> Option<[f64; 3]> {
    let mut h = [[0.0_f64; 3]; 3];
    let mut g = [0.0_f64; 3];
    for &[x, y] in pts {
        let dx = x - cx;
        let dy = y - cy;
        let d = dx.hypot(dy);
        if d < 1e-12 {
            continue;
        }
        let res = d - r;
        let j = [-dx / d, -dy / d, -1.0];
        for rr in 0..3 {
            let jr = j.get(rr).copied().unwrap_or(0.0);
            if let Some(gv) = g.get_mut(rr) {
                *gv += jr * res;
            }
            for cc in 0..3 {
                let jc = j.get(cc).copied().unwrap_or(0.0);
                let val = mat_get(&h, rr, cc) + jr * jc;
                mat_set(&mut h, rr, cc, val);
            }
        }
    }
    for k in 0..3 {
        let val = mat_get(&h, k, k) + lambda;
        mat_set(&mut h, k, k, val);
    }
    solve_3x3(h, [-g[0], -g[1], -g[2]])
}

pub(super) fn fit_circle_kasa_lm(pts: &[[f64; 2]]) -> Option<(f64, f64, f64, f64)> {
    if pts.len() < 3 {
        return None;
    }
    let n_f = f64::from(u32::try_from(pts.len()).unwrap_or(1));
    let (mut sxx, mut syy, mut sxy, mut sxz, mut syz, mut sz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &[x, y] in pts {
        let z = x * x + y * y;
        sxx += x * x;
        syy += y * y;
        sxy += x * y;
        sxz += x * z;
        syz += y * z;
        sz += z;
    }
    let det = sxx * syy - sxy * sxy;
    if det.abs() < 1e-12 {
        return None;
    }
    let mut cx = (0.5 * sxz * syy - 0.5 * syz * sxy) / det;
    let mut cy = (0.5 * syz * sxx - 0.5 * sxz * sxy) / det;
    let r_sq = cx * cx + cy * cy + sz / n_f;
    if r_sq <= 1e-12 || !r_sq.is_finite() {
        return None;
    }
    let mut r = r_sq.sqrt();
    let eval_rms = |px: f64, py: f64, pr: f64| -> f64 {
        let sum: f64 = pts
            .iter()
            .map(|&[x, y]| {
                let d = (x - px).hypot(y - py) - pr;
                d * d
            })
            .sum();
        (sum / n_f).sqrt()
    };
    let mut err = eval_rms(cx, cy, r);
    let mut lambda = 1e-3_f64;
    for _ in 0..16 {
        let Some([d_cx, d_cy, d_r]) = circle_lm_step(pts, cx, cy, r, lambda) else {
            break;
        };
        let (ncx, ncy, nr) = (cx + d_cx, cy + d_cy, r + d_r);
        if !nr.is_finite() || nr <= 1e-6 {
            lambda *= 10.0;
            continue;
        }
        let next_err = eval_rms(ncx, ncy, nr);
        if next_err < err {
            let improved = err - next_err;
            cx = ncx;
            cy = ncy;
            r = nr;
            err = next_err;
            lambda = (lambda * 0.3).max(1e-9);
            if improved < 1e-9 {
                break;
            }
        } else {
            lambda = (lambda * 5.0).min(1e6);
        }
    }
    Some((cx, cy, r, err))
}

pub(super) fn arc_span_deg(pts: &[[f64; 2]], cx: f64, cy: f64) -> f64 {
    if pts.len() < 2 {
        return 0.0;
    }
    let mut angles: Vec<f64> = pts
        .iter()
        .map(|&[x, y]| (y - cy).atan2(x - cx).rem_euclid(TAU))
        .collect();
    angles.sort_by(f64::total_cmp);
    let mut max_gap = 0.0_f64;
    for pair in angles.windows(2) {
        if let [a, b] = *pair {
            max_gap = max_gap.max(b - a);
        }
    }
    if let (Some(&first), Some(&last)) = (angles.first(), angles.last()) {
        max_gap = max_gap.max((first + TAU) - last);
    }
    (TAU - max_gap).clamp(0.0, TAU).to_degrees()
}
