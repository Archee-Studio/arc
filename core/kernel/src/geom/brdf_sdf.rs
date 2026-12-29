use crate::geom::GeomError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SdfEval {
    pub dist: f64,
    pub closest_face: FaceId,
    pub grad_xyz: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub enum SdfNode {
    Box { center: [f64; 3], half_extents: [f64; 3], face_base: u32 },
    CylinderZ { center: [f64; 3], radius: f64, half_height: f64, face_base: u32 },
    Sphere { center: [f64; 3], radius: f64, face_id: u32 },
    Union { a: Box<SdfNode>, b: Box<SdfNode>, smooth_k: f64 },
    Subtract { base: Box<SdfNode>, cut: Box<SdfNode>, smooth_k: f64 },
    Intersect { a: Box<SdfNode>, b: Box<SdfNode>, smooth_k: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParamBound {
    pub name: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapeOptReport {
    pub initial_obj: f64,
    pub final_obj: f64,
    pub final_params: Vec<f64>,
    pub constraints_satisfied: bool,
    pub iterations: usize,
}

const EPS_NORM: f64 = 1e-15;
const FEAS_TOL: f64 = 1e-5;

fn sign_nz(v: f64) -> f64 {
    if v < 0.0 { -1.0 } else { 1.0 }
}

fn normalize_or(v: [f64; 3], fallback: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = v;
    let len_sq = x * x + y * y + z * z;
    if len_sq > EPS_NORM * EPS_NORM {
        let len = len_sq.sqrt();
        [x / len, y / len, z / len]
    } else {
        fallback
    }
}

fn eval_box(c: [f64; 3], h: [f64; 3], face_base: u32, p: [f64; 3]) -> SdfEval {
    let ([cx, cy, cz], [hx, hy, hz], [px, py, pz]) = (c, h, p);
    let (dx, dy, dz) = (px - cx, py - cy, pz - cz);
    let (sx, sy, sz) = (sign_nz(dx), sign_nz(dy), sign_nz(dz));
    let (qx, qy, qz) = (dx.abs() - hx, dy.abs() - hy, dz.abs() - hz);

    let (closest_face, q_max, inner_grad) = if qx >= qy && qx >= qz {
        (FaceId(face_base.wrapping_add(u32::from(dx < 0.0))), qx, [sx, 0.0, 0.0])
    } else if qy >= qz {
        (FaceId(face_base.wrapping_add(2 + u32::from(dy < 0.0))), qy, [0.0, sy, 0.0])
    } else {
        (FaceId(face_base.wrapping_add(4 + u32::from(dz < 0.0))), qz, [0.0, 0.0, sz])
    };

    let (ox, oy, oz) = (qx.max(0.0), qy.max(0.0), qz.max(0.0));
    let out_sq = ox * ox + oy * oy + oz * oz;
    if out_sq > EPS_NORM * EPS_NORM {
        let dist = out_sq.sqrt();
        SdfEval { dist, closest_face, grad_xyz: [sx * ox / dist, sy * oy / dist, sz * oz / dist] }
    } else {
        SdfEval { dist: q_max, closest_face, grad_xyz: inner_grad }
    }
}

fn eval_cylinder_z(c: [f64; 3], radius: f64, half_h: f64, face_base: u32, p: [f64; 3]) -> SdfEval {
    let ([cx, cy, cz], [px, py, pz]) = (c, p);
    let (dx, dy, dz) = (px - cx, py - cy, pz - cz);
    let r = (dx * dx + dy * dy).sqrt();
    let (dr, da, sz) = (r - radius, dz.abs() - half_h, sign_nz(dz));
    let (urx, ury) = if r > EPS_NORM { (dx / r, dy / r) } else { (1.0, 0.0) };

    let (closest_face, inner_dist, inner_grad) = if dr >= da {
        (FaceId(face_base), dr, [urx, ury, 0.0])
    } else {
        (FaceId(face_base.wrapping_add(1 + u32::from(dz < 0.0))), da, [0.0, 0.0, sz])
    };

    let (or, oa) = (dr.max(0.0), da.max(0.0));
    let out_sq = or * or + oa * oa;
    if out_sq > EPS_NORM * EPS_NORM {
        let dist = out_sq.sqrt();
        SdfEval { dist, closest_face, grad_xyz: [urx * or / dist, ury * or / dist, sz * oa / dist] }
    } else {
        SdfEval { dist: inner_dist, closest_face, grad_xyz: inner_grad }
    }
}

fn eval_sphere(c: [f64; 3], radius: f64, face_id: u32, p: [f64; 3]) -> SdfEval {
    let ([cx, cy, cz], [px, py, pz]) = (c, p);
    let (dx, dy, dz) = (px - cx, py - cy, pz - cz);
    let r = (dx * dx + dy * dy + dz * dz).sqrt();
    let grad_xyz = if r > EPS_NORM { [dx / r, dy / r, dz / r] } else { [1.0, 0.0, 0.0] };
    SdfEval { dist: r - radius, closest_face: FaceId(face_id), grad_xyz }
}

fn blend_grad(ga: [f64; 3], gb: [f64; 3], h: f64, fallback: [f64; 3]) -> [f64; 3] {
    let ([ax, ay, az], [bx, by, bz]) = (ga, gb);
    let inv = 1.0 - h;
    normalize_or([ax * h + bx * inv, ay * h + by * inv, az * h + bz * inv], fallback)
}

fn eval_union(a: SdfEval, b: SdfEval, k: f64) -> SdfEval {
    let winner = if a.dist <= b.dist { a } else { b };
    if k <= 0.0 || !k.is_finite() {
        return winner;
    }
    let h = (0.5 + 0.5 * (b.dist - a.dist) / k).clamp(0.0, 1.0);
    let dist = b.dist * (1.0 - h) + a.dist * h - k * h * (1.0 - h);
    SdfEval {
        dist,
        closest_face: winner.closest_face,
        grad_xyz: blend_grad(a.grad_xyz, b.grad_xyz, h, winner.grad_xyz),
    }
}

fn eval_intersect(a: SdfEval, b: SdfEval, k: f64) -> SdfEval {
    let winner = if a.dist >= b.dist { a } else { b };
    if k <= 0.0 || !k.is_finite() {
        return winner;
    }
    let h = (0.5 - 0.5 * (b.dist - a.dist) / k).clamp(0.0, 1.0);
    let dist = b.dist * (1.0 - h) + a.dist * h + k * h * (1.0 - h);
    SdfEval {
        dist,
        closest_face: winner.closest_face,
        grad_xyz: blend_grad(a.grad_xyz, b.grad_xyz, h, winner.grad_xyz),
    }
}

pub fn eval_sdf(node: &SdfNode, p: [f64; 3]) -> SdfEval {
    match node {
        SdfNode::Box { center, half_extents, face_base } => {
            eval_box(*center, *half_extents, *face_base, p)
        }
        SdfNode::CylinderZ { center, radius, half_height, face_base } => {
            eval_cylinder_z(*center, *radius, *half_height, *face_base, p)
        }
        SdfNode::Sphere { center, radius, face_id } => eval_sphere(*center, *radius, *face_id, p),
        SdfNode::Union { a, b, smooth_k } => eval_union(eval_sdf(a, p), eval_sdf(b, p), *smooth_k),
        SdfNode::Intersect { a, b, smooth_k } => {
            eval_intersect(eval_sdf(a, p), eval_sdf(b, p), *smooth_k)
        }
        SdfNode::Subtract { base, cut, smooth_k } => {
            let eb = eval_sdf(base, p);
            let ec = eval_sdf(cut, p);
            let [gx, gy, gz] = ec.grad_xyz;
            let neg = SdfEval { dist: -ec.dist, closest_face: ec.closest_face, grad_xyz: [-gx, -gy, -gz] };
            eval_intersect(eb, neg, *smooth_k)
        }
    }
}

fn smooth_heaviside(signed_inside: f64, eps: f64) -> f64 {
    if signed_inside <= -eps {
        0.0
    } else if signed_inside >= eps {
        1.0
    } else {
        let t = 0.5 * (signed_inside / eps + 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

pub fn estimate_volume_and_centroid(
    node: &SdfNode,
    bounds: ([f64; 3], [f64; 3]),
    grid_n: usize,
) -> (f64, [f64; 3]) {
    let ([x0, y0, z0], [x1, y1, z1]) = bounds;
    let mid = [0.5 * (x0 + x1), 0.5 * (y0 + y1), 0.5 * (z0 + z1)];
    let valid = grid_n > 0
        && [x0, y0, z0, x1, y1, z1].iter().all(|v| v.is_finite())
        && x1 > x0
        && y1 > y0
        && z1 > z0;
    let Ok(n_u32) = u32::try_from(grid_n) else { return (0.0, mid) };
    if !valid {
        return (0.0, mid);
    }
    let nf = f64::from(n_u32);
    let (dx, dy, dz) = ((x1 - x0) / nf, (y1 - y0) / nf, (z1 - z0) / nf);
    let dv = dx * dy * dz;
    let eps = 1.5 * dx.max(dy).max(dz);
    let (mut w_sum, mut cx, mut cy, mut cz) = (0.0, 0.0, 0.0, 0.0);

    for ix in 0..n_u32 {
        let px = x0 + (f64::from(ix) + 0.5) * dx;
        for iy in 0..n_u32 {
            let py = y0 + (f64::from(iy) + 0.5) * dy;
            for iz in 0..n_u32 {
                let pz = z0 + (f64::from(iz) + 0.5) * dz;
                let w = smooth_heaviside(-eval_sdf(node, [px, py, pz]).dist, eps);
                if w > 0.0 {
                    w_sum += w;
                    cx += w * px;
                    cy += w * py;
                    cz += w * pz;
                }
            }
        }
    }

    if w_sum > 1e-18 { (w_sum * dv, [cx / w_sum, cy / w_sum, cz / w_sum]) } else { (0.0, mid) }
}

fn eval_lag<F: Fn(&[f64]) -> f64, C: Fn(&[f64]) -> Vec<f64>>(
    x: &[f64],
    obj_fn: &F,
    con_fn: &C,
    lambda: &[f64],
    rho: f64,
) -> (f64, f64, Vec<f64>) {
    let obj = obj_fn(x);
    let cons = con_fn(x);
    let mut lag = obj;
    for (c, l) in cons.iter().zip(lambda.iter()) {
        if !c.is_finite() {
            lag = f64::NAN;
            break;
        }
        let s = (l + rho * c).max(0.0);
        lag += (s * s - l * l) / (2.0 * rho);
    }
    (lag, obj, cons)
}

fn max_viol(cons: &[f64]) -> f64 {
    let mut best = 0.0_f64;
    for &c in cons {
        if !c.is_finite() {
            return f64::INFINITY;
        }
        if c > best {
            best = c;
        }
    }
    best
}

fn all_sat(cons: &[f64]) -> bool {
    cons.iter().all(|c| c.is_finite() && *c <= FEAS_TOL)
}

fn lag_grad<F: Fn(&[f64]) -> f64, C: Fn(&[f64]) -> Vec<f64>>(
    x: &[f64],
    mins: &[f64],
    maxs: &[f64],
    obj_fn: &F,
    con_fn: &C,
    lambda: &[f64],
    rho: f64,
) -> Vec<f64> {
    let mut grad = Vec::with_capacity(x.len());
    let mut probe = x.to_vec();
    for (i, ((xi, lo), hi)) in x.iter().zip(mins.iter()).zip(maxs.iter()).enumerate() {
        let span = hi - lo;
        if span <= 0.0 {
            grad.push(0.0);
            continue;
        }
        let h = (1e-5 * span).max(1e-7 * xi.abs().max(1.0)).min(0.05 * span);
        let (xp, xm) = ((xi + h).min(*hi), (xi - h).max(*lo));
        let denom = xp - xm;
        if denom <= 0.0 {
            grad.push(0.0);
            continue;
        }
        if let Some(slot) = probe.get_mut(i) {
            *slot = xp;
        }
        let (lp, _, _) = eval_lag(&probe, obj_fn, con_fn, lambda, rho);
        if let Some(slot) = probe.get_mut(i) {
            *slot = xm;
        }
        let (lm, _, _) = eval_lag(&probe, obj_fn, con_fn, lambda, rho);
        if let Some(slot) = probe.get_mut(i) {
            *slot = *xi;
        }
        let g = (lp - lm) / denom;
        grad.push(if g.is_finite() { g } else { 0.0 });
    }
    grad
}

fn project_step(x: &[f64], mins: &[f64], maxs: &[f64], dir_u: &[f64], alpha: f64) -> Vec<f64> {
    x.iter()
        .zip(mins.iter())
        .zip(maxs.iter())
        .zip(dir_u.iter())
        .map(|(((xi, lo), hi), di)| (xi - alpha * di * (hi - lo)).clamp(*lo, *hi))
        .collect()
}

pub fn optimize_shape_params<F, C>(
    params: &[ParamBound],
    objective: F,
    constraints: C,
    step_size: f64,
    max_iters: usize,
) -> Result<ShapeOptReport, GeomError>
where
    F: Fn(&[f64]) -> f64,
    C: Fn(&[f64]) -> Vec<f64>,
{
    if params.is_empty() {
        return Err(GeomError::EmptyPointSet);
    }
    if !step_size.is_finite() || step_size <= 0.0 {
        return Err(GeomError::NonPositiveDimension { name: "step_size", value: step_size });
    }

    let n = params.len();
    let (mut x, mut mins, mut maxs, mut spans) =
        (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for p in params {
        if !p.value.is_finite() || !p.min.is_finite() || !p.max.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
        if p.min > p.max {
            return Err(GeomError::InvertedBounds);
        }
        x.push(p.value.clamp(p.min, p.max));
        mins.push(p.min);
        maxs.push(p.max);
        spans.push(p.max - p.min);
    }

    let initial_obj = objective(&x);
    if !initial_obj.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    let init_cons = constraints(&x);
    if max_iters == 0 {
        return Ok(ShapeOptReport {
            initial_obj,
            final_obj: initial_obj,
            final_params: x,
            constraints_satisfied: all_sat(&init_cons),
            iterations: 0,
        });
    }

    let mut lambda = vec![0.0_f64; init_cons.len()];
    let mut rho = 10.0_f64;
    let mut best_feas = all_sat(&init_cons).then(|| (initial_obj, x.clone()));
    let (mut iterations, mut prev_viol, mut inner, mut settled) =
        (0_usize, max_viol(&init_cons), 0_usize, 0_usize);

    for iter in 0..max_iters {
        iterations = iter + 1;
        let (cur_lag, cur_obj, cur_cons) = eval_lag(&x, &objective, &constraints, &lambda, rho);
        if all_sat(&cur_cons) && best_feas.as_ref().is_none_or(|(bo, _)| cur_obj < *bo) {
            best_feas = Some((cur_obj, x.clone()));
        }

        let grad_x = lag_grad(&x, &mins, &maxs, &objective, &constraints, &lambda, rho);
        let grad_u: Vec<f64> = grad_x.iter().zip(spans.iter()).map(|(gx, s)| gx * s).collect();
        let g_norm = grad_u.iter().map(|g| g * g).sum::<f64>().sqrt();

        let (mut accepted, mut step_len_u) = (false, 0.0_f64);
        if g_norm > 1e-12 {
            let dir_u: Vec<f64> = grad_u.iter().map(|g| g / g_norm).collect();
            let mut alpha = step_size.clamp(1e-4, 0.35);
            for _ in 0..32_usize {
                let cand = project_step(&x, &mins, &maxs, &dir_u, alpha);
                let (cand_lag, _, _) = eval_lag(&cand, &objective, &constraints, &lambda, rho);
                let mut dot_dec = 0.0_f64;
                for (((xi, ci), s), gx) in x.iter().zip(cand.iter()).zip(spans.iter()).zip(grad_x.iter()) {
                    dot_dec += gx * (xi - ci);
                    if *s > 0.0 {
                        let du = (xi - ci) / s;
                        step_len_u += du * du;
                    }
                }
                step_len_u = step_len_u.sqrt();
                if cand_lag.is_finite() && cand_lag < cur_lag - 1e-4 * dot_dec {
                    x = cand;
                    accepted = true;
                    break;
                }
                step_len_u = 0.0;
                alpha *= 0.5;
            }
        }

        inner += 1;
        let stalled = !accepted || step_len_u < 1e-6;
        if stalled || inner >= 12 {
            let (_, _, post_cons) = eval_lag(&x, &objective, &constraints, &lambda, rho);
            let viol = max_viol(&post_cons);
            for (l, c) in lambda.iter_mut().zip(post_cons.iter()) {
                if c.is_finite() {
                    *l = (*l + rho * c).max(0.0);
                }
            }
            if viol > FEAS_TOL && viol > 0.25 * prev_viol {
                rho = (rho * 4.0).min(1e9);
            }
            prev_viol = viol;
            inner = 0;
            if viol <= FEAS_TOL && stalled {
                settled += 1;
                if settled >= 2 {
                    break;
                }
            } else {
                settled = 0;
            }
        }
    }

    let mut final_obj = objective(&x);
    let mut satisfied = all_sat(&constraints(&x));
    if !satisfied && let Some((best_obj, best_x)) = best_feas {
        x = best_x;
        final_obj = best_obj;
        satisfied = true;
    }

    Ok(ShapeOptReport { initial_obj, final_obj, final_params: x, constraints_satisfied: satisfied, iterations })
}
