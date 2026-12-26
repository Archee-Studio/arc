use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{ScanError, Triangle};

const QUANT_SCALE: f64 = 1000.0;
const JACOBI_MAX_SWEEPS: usize = 60;
const JACOBI_EPS: f64 = 1e-14;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct IcpOpts {
    pub max_iters: usize,
    pub tol_mm: f64,
    pub max_correspondence_mm: f64,
    pub sample_limit: usize,
}

impl Default for IcpOpts {
    fn default() -> Self {
        Self {
            max_iters: 60,
            tol_mm: 1e-4,
            max_correspondence_mm: 1000.0,
            sample_limit: 512,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RigidTransform {
    pub rotation: [[f64; 3]; 3],
    pub translation: [f64; 3],
}

impl Default for RigidTransform {
    fn default() -> Self {
        Self::identity()
    }
}

impl RigidTransform {
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [0.0, 0.0, 0.0],
        }
    }

    #[must_use]
    pub fn apply_point(&self, p: [f64; 3]) -> [f64; 3] {
        let r = self.rotation;
        let t = self.translation;
        [
            r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + t[0],
            r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + t[1],
            r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + t[2],
        ]
    }

    #[must_use]
    pub fn apply_normal(&self, n: [f64; 3]) -> [f64; 3] {
        let r = self.rotation;
        let out = [
            r[0][0] * n[0] + r[0][1] * n[1] + r[0][2] * n[2],
            r[1][0] * n[0] + r[1][1] * n[1] + r[1][2] * n[2],
            r[2][0] * n[0] + r[2][1] * n[1] + r[2][2] * n[2],
        ];
        let len = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
        if len > 1e-12 {
            [out[0] / len, out[1] / len, out[2] / len]
        } else {
            out
        }
    }

    #[must_use]
    pub fn apply_triangle(&self, tri: Triangle) -> Triangle {
        Triangle {
            normal: self.apply_normal(tri.normal),
            v: [
                self.apply_point(tri.v[0]),
                self.apply_point(tri.v[1]),
                self.apply_point(tri.v[2]),
            ],
        }
    }

    #[must_use]
    pub fn compose(&self, inner: &Self) -> Self {
        let mut rotation = [[0.0_f64; 3]; 3];
        for row in 0..3 {
            for col in 0..3 {
                let mut sum = 0.0_f64;
                for k in 0..3 {
                    let a = self
                        .rotation
                        .get(row)
                        .and_then(|r| r.get(k))
                        .copied()
                        .unwrap_or(0.0);
                    let b = inner
                        .rotation
                        .get(k)
                        .and_then(|r| r.get(col))
                        .copied()
                        .unwrap_or(0.0);
                    sum += a * b;
                }
                if let Some(cell) = rotation.get_mut(row).and_then(|r| r.get_mut(col)) {
                    *cell = sum;
                }
            }
        }
        let translation = self.apply_point(inner.translation);
        Self {
            rotation,
            translation,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct IcpReport {
    pub transform: RigidTransform,
    pub rms_error_mm: f64,
    pub converged: bool,
    pub iterations: usize,
    pub inlier_ratio: f64,
}

#[derive(Clone, Copy, Debug)]
struct KdNode {
    point: [f64; 3],
    axis: u8,
    left: Option<usize>,
    right: Option<usize>,
}

#[derive(Clone, Debug)]
pub(super) struct PointIndex {
    nodes: Vec<KdNode>,
    root: Option<usize>,
}

fn coord(p: [f64; 3], axis: u8) -> f64 {
    match axis {
        0 => p[0],
        1 => p[1],
        _ => p[2],
    }
}

fn sq_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

fn build_kd_node(
    indices: &mut [usize],
    points: &[[f64; 3]],
    nodes: &mut Vec<KdNode>,
    depth: usize,
) -> Option<usize> {
    if indices.is_empty() {
        return None;
    }
    let axis = match depth % 3 {
        0 => 0_u8,
        1 => 1_u8,
        _ => 2_u8,
    };
    indices.sort_by(|&a, &b| {
        let pa = points.get(a).copied().unwrap_or([0.0; 3]);
        let pb = points.get(b).copied().unwrap_or([0.0; 3]);
        coord(pa, axis).total_cmp(&coord(pb, axis))
    });
    let mid = indices.len() / 2;
    let (left_slice, rest) = indices.split_at_mut(mid);
    let (mid_slot, right_slice) = rest.split_first_mut()?;
    let point = points.get(*mid_slot).copied()?;
    let node_idx = nodes.len();
    nodes.push(KdNode {
        point,
        axis,
        left: None,
        right: None,
    });
    let left = build_kd_node(left_slice, points, nodes, depth + 1);
    let right = build_kd_node(right_slice, points, nodes, depth + 1);
    if let Some(node) = nodes.get_mut(node_idx) {
        node.left = left;
        node.right = right;
    }
    Some(node_idx)
}

impl PointIndex {
    pub(super) fn build(points: &[[f64; 3]]) -> Self {
        let mut indices: Vec<usize> = (0..points.len()).collect();
        let mut nodes = Vec::with_capacity(points.len());
        let root = build_kd_node(&mut indices, points, &mut nodes, 0);
        Self { nodes, root }
    }

    pub(super) fn nearest(&self, query: [f64; 3]) -> Option<([f64; 3], f64)> {
        let root = self.root?;
        let mut best_pt = [0.0_f64; 3];
        let mut best_sq = f64::INFINITY;
        let mut stack = vec![root];
        while let Some(idx) = stack.pop() {
            let Some(node) = self.nodes.get(idx) else {
                continue;
            };
            let d2 = sq_dist(query, node.point);
            if d2 < best_sq {
                best_sq = d2;
                best_pt = node.point;
            }
            let diff = coord(query, node.axis) - coord(node.point, node.axis);
            let (near, far) = if diff <= 0.0 {
                (node.left, node.right)
            } else {
                (node.right, node.left)
            };
            if let Some(f) = far
                && diff * diff < best_sq
            {
                stack.push(f);
            }
            if let Some(n) = near {
                stack.push(n);
            }
        }
        Some((best_pt, best_sq.sqrt()))
    }
}

pub(super) fn quant_bits(v: f64, scale: f64) -> u64 {
    let q = (v * scale).round();
    if q.abs() < 0.5 {
        0.0_f64.to_bits()
    } else {
        q.to_bits()
    }
}

pub(super) fn vertex_key(p: [f64; 3], scale: f64) -> [u64; 3] {
    [
        quant_bits(p[0], scale),
        quant_bits(p[1], scale),
        quant_bits(p[2], scale),
    ]
}

pub(super) fn triangle_key(tri: &Triangle, scale: f64) -> [[u64; 3]; 3] {
    let mut keys = [
        vertex_key(tri.v[0], scale),
        vertex_key(tri.v[1], scale),
        vertex_key(tri.v[2], scale),
    ];
    keys.sort_unstable();
    keys
}

pub(super) fn unique_vertices(tris: &[Triangle], scale: f64) -> Vec<[f64; 3]> {
    let mut seen = HashSet::new();
    let mut pts = Vec::new();
    for tri in tris {
        for p in tri.v {
            if seen.insert(vertex_key(p, scale)) {
                pts.push(p);
            }
        }
    }
    pts
}

fn validate_mesh(tris: &[Triangle]) -> Result<(), ScanError> {
    if tris.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    for tri in tris {
        for p in tri.v {
            if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
                return Err(ScanError::NonFiniteCoordinate);
            }
        }
    }
    Ok(())
}

fn sample_points(tris: &[Triangle], limit: usize) -> Vec<[f64; 3]> {
    let mut pts = unique_vertices(tris, QUANT_SCALE);
    if limit == 0 || pts.len() <= limit {
        return pts;
    }
    let total = pts.len();
    let mut sampled = Vec::with_capacity(limit);
    for i in 0..limit {
        let idx = i.saturating_mul(total) / limit;
        if let Some(&p) = pts.get(idx) {
            sampled.push(p);
        }
    }
    pts = sampled;
    pts
}

fn mean_point(pts: &[[f64; 3]]) -> [f64; 3] {
    if pts.is_empty() {
        return [0.0; 3];
    }
    let mut sum = [0.0_f64; 3];
    for p in pts {
        sum[0] += p[0];
        sum[1] += p[1];
        sum[2] += p[2];
    }
    let n = usize_to_f64(pts.len()).max(1.0);
    [sum[0] / n, sum[1] / n, sum[2] / n]
}

fn usize_to_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn mat4_get(m: &[[f64; 4]; 4], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

fn mat4_set(m: &mut [[f64; 4]; 4], r: usize, c: usize, val: f64) {
    if let Some(cell) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *cell = val;
    }
}

fn jacobi_pivot(a: &[[f64; 4]; 4]) -> (usize, usize, f64) {
    let mut p = 0_usize;
    let mut q = 1_usize;
    let mut max_val = mat4_get(a, 0, 1).abs();
    for i in 0..4 {
        for j in (i + 1)..4 {
            let v = mat4_get(a, i, j).abs();
            if v > max_val {
                max_val = v;
                p = i;
                q = j;
            }
        }
    }
    (p, q, max_val)
}

fn apply_jacobi_rotation(a: &mut [[f64; 4]; 4], v: &mut [[f64; 4]; 4], p: usize, q: usize) {
    let app = mat4_get(a, p, p);
    let aqq = mat4_get(a, q, q);
    let apq = mat4_get(a, p, q);
    if apq.abs() < JACOBI_EPS {
        return;
    }
    let tau = (aqq - app) / (2.0 * apq);
    let t = if tau >= 0.0 {
        1.0 / (tau + (1.0 + tau * tau).sqrt())
    } else {
        -1.0 / (-tau + (1.0 + tau * tau).sqrt())
    };
    let c = 1.0 / (1.0 + t * t).sqrt();
    let s = t * c;
    mat4_set(a, p, p, app - t * apq);
    mat4_set(a, q, q, aqq + t * apq);
    mat4_set(a, p, q, 0.0);
    mat4_set(a, q, p, 0.0);
    for r in 0..4 {
        if r != p && r != q {
            let arp = mat4_get(a, r, p);
            let arq = mat4_get(a, r, q);
            mat4_set(a, r, p, c * arp - s * arq);
            mat4_set(a, p, r, c * arp - s * arq);
            mat4_set(a, r, q, s * arp + c * arq);
            mat4_set(a, q, r, s * arp + c * arq);
        }
    }
    for r in 0..4 {
        let vrp = mat4_get(v, r, p);
        let vrq = mat4_get(v, r, q);
        mat4_set(v, r, p, c * vrp - s * vrq);
        mat4_set(v, r, q, s * vrp + c * vrq);
    }
}

fn dominant_eigenvector_4x4(mut a: [[f64; 4]; 4]) -> [f64; 4] {
    let mut v = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for _ in 0..JACOBI_MAX_SWEEPS {
        let (p, q, max_val) = jacobi_pivot(&a);
        if max_val < JACOBI_EPS {
            break;
        }
        apply_jacobi_rotation(&mut a, &mut v, p, q);
    }
    let mut best_col = 0_usize;
    let mut best_eig = mat4_get(&a, 0, 0);
    for i in 1..4 {
        let eig = mat4_get(&a, i, i);
        if eig > best_eig {
            best_eig = eig;
            best_col = i;
        }
    }
    let q = [
        mat4_get(&v, 0, best_col),
        mat4_get(&v, 1, best_col),
        mat4_get(&v, 2, best_col),
        mat4_get(&v, 3, best_col),
    ];
    let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if norm > 1e-12 {
        [q[0] / norm, q[1] / norm, q[2] / norm, q[3] / norm]
    } else {
        [1.0, 0.0, 0.0, 0.0]
    }
}

fn quat_to_rotation(q: [f64; 4]) -> [[f64; 3]; 3] {
    let [w, x, y, z] = q;
    [
        [
            w * w + x * x - y * y - z * z,
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            w * w - x * x + y * y - z * z,
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            w * w - x * x - y * y + z * z,
        ],
    ]
}

fn solve_horn_rigid(pairs: &[([f64; 3], [f64; 3])]) -> RigidTransform {
    if pairs.len() < 3 {
        return RigidTransform::identity();
    }
    let n = usize_to_f64(pairs.len()).max(1.0);
    let mut mu_p = [0.0_f64; 3];
    let mut mu_q = [0.0_f64; 3];
    for &(p, q) in pairs {
        for k in 0..3 {
            if let (Some(mp), Some(mq), Some(&pv), Some(&qv)) =
                (mu_p.get_mut(k), mu_q.get_mut(k), p.get(k), q.get(k))
            {
                *mp += pv;
                *mq += qv;
            }
        }
    }
    mu_p = [mu_p[0] / n, mu_p[1] / n, mu_p[2] / n];
    mu_q = [mu_q[0] / n, mu_q[1] / n, mu_q[2] / n];
    let mut s = [[0.0_f64; 3]; 3];
    for &(p, q) in pairs {
        let dp = [p[0] - mu_p[0], p[1] - mu_p[1], p[2] - mu_p[2]];
        let dq = [q[0] - mu_q[0], q[1] - mu_q[1], q[2] - mu_q[2]];
        for r in 0..3 {
            let pr = dp.get(r).copied().unwrap_or(0.0);
            for c in 0..3 {
                let qc = dq.get(c).copied().unwrap_or(0.0);
                if let Some(cell) = s.get_mut(r).and_then(|row| row.get_mut(c)) {
                    *cell += pr * qc;
                }
            }
        }
    }
    let sxx = s[0][0];
    let sxy = s[0][1];
    let sxz = s[0][2];
    let syx = s[1][0];
    let syy = s[1][1];
    let syz = s[1][2];
    let szx = s[2][0];
    let szy = s[2][1];
    let szz = s[2][2];
    let horn = [
        [sxx + syy + szz, syz - szy, szx - sxz, sxy - syx],
        [syz - szy, sxx - syy - szz, sxy + syx, szx + sxz],
        [szx - sxz, sxy + syx, -sxx + syy - szz, syz + szy],
        [sxy - syx, szx + sxz, syz + szy, -sxx - syy + szz],
    ];
    let quat = dominant_eigenvector_4x4(horn);
    let rotation = quat_to_rotation(quat);
    let rot_only = RigidTransform {
        rotation,
        translation: [0.0; 3],
    };
    let r_mu_p = rot_only.apply_point(mu_p);
    let translation = [
        mu_q[0] - r_mu_p[0],
        mu_q[1] - r_mu_p[1],
        mu_q[2] - r_mu_p[2],
    ];
    RigidTransform {
        rotation,
        translation,
    }
}

type PointPair = ([f64; 3], [f64; 3]);

struct CorrespondenceEval {
    rms: f64,
    ratio: f64,
    pairs: Vec<PointPair>,
}

fn transform_rms(
    index: &PointIndex,
    source_pts: &[[f64; 3]],
    tf: &RigidTransform,
    max_corr: f64,
) -> CorrespondenceEval {
    let mut pairs = Vec::with_capacity(source_pts.len());
    let mut sum_sq = 0.0_f64;
    for &p in source_pts {
        let moved = tf.apply_point(p);
        if let Some((q, d)) = index.nearest(moved)
            && d <= max_corr
        {
            pairs.push((moved, q));
            sum_sq += d * d;
        }
    }
    if source_pts.is_empty() || pairs.is_empty() {
        return CorrespondenceEval {
            rms: f64::INFINITY,
            ratio: 0.0,
            pairs,
        };
    }
    let rms = (sum_sq / usize_to_f64(pairs.len())).sqrt();
    let ratio = usize_to_f64(pairs.len()) / usize_to_f64(source_pts.len());
    CorrespondenceEval { rms, ratio, pairs }
}

fn run_icp_from(
    index: &PointIndex,
    source_pts: &[[f64; 3]],
    initial: RigidTransform,
    opts: &IcpOpts,
) -> IcpReport {
    let max_corr = if opts.max_correspondence_mm.is_finite() && opts.max_correspondence_mm > 0.0 {
        opts.max_correspondence_mm
    } else {
        f64::INFINITY
    };
    let tol = opts.tol_mm.max(1e-9);
    let mut current = initial;
    let mut prev_rms = f64::INFINITY;
    let mut converged = false;
    let mut iterations = 0_usize;
    let mut inlier_ratio = 0.0_f64;
    for iter in 0..opts.max_iters {
        let eval = transform_rms(index, source_pts, &current, max_corr);
        inlier_ratio = eval.ratio;
        if eval.pairs.len() < 3 || !eval.rms.is_finite() {
            prev_rms = eval.rms;
            iterations = iter + 1;
            break;
        }
        let step = solve_horn_rigid(&eval.pairs);
        current = step.compose(&current);
        iterations = iter + 1;
        let next = transform_rms(index, source_pts, &current, max_corr);
        inlier_ratio = next.ratio;
        let delta = (prev_rms - next.rms).abs();
        prev_rms = next.rms;
        if next.rms < tol || delta < tol {
            converged = true;
            break;
        }
    }
    if opts.max_iters == 0 {
        let eval = transform_rms(index, source_pts, &current, max_corr);
        prev_rms = eval.rms;
        inlier_ratio = eval.ratio;
    }
    IcpReport {
        transform: current,
        rms_error_mm: if prev_rms.is_finite() { prev_rms } else { 0.0 },
        converged,
        iterations,
        inlier_ratio,
    }
}

pub fn register_scans(
    target: &[Triangle],
    source: &[Triangle],
    opts: &IcpOpts,
) -> Result<IcpReport, ScanError> {
    validate_mesh(target)?;
    validate_mesh(source)?;
    let target_pts = sample_points(target, opts.sample_limit);
    let source_pts = sample_points(source, opts.sample_limit);
    if target_pts.is_empty() || source_pts.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    let index = PointIndex::build(&target_pts);
    let mu_t = mean_point(&target_pts);
    let mu_s = mean_point(&source_pts);
    let shifted = RigidTransform {
        rotation: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [mu_t[0] - mu_s[0], mu_t[1] - mu_s[1], mu_t[2] - mu_s[2]],
    };
    let report_id = run_icp_from(&index, &source_pts, RigidTransform::identity(), opts);
    let report_sh = run_icp_from(&index, &source_pts, shifted, opts);
    let score = |r: &IcpReport| {
        if r.inlier_ratio < 1e-6 {
            f64::INFINITY
        } else {
            r.rms_error_mm - 0.05 * r.inlier_ratio
        }
    };
    if report_sh.inlier_ratio > report_id.inlier_ratio + 0.1
        || (report_sh.inlier_ratio + 0.05 >= report_id.inlier_ratio
            && score(&report_sh) < score(&report_id))
    {
        Ok(report_sh)
    } else {
        Ok(report_id)
    }
}

pub fn merge_registered_scans(
    scans: &[Vec<Triangle>],
    opts: &IcpOpts,
) -> Result<(Vec<Triangle>, Vec<IcpReport>), ScanError> {
    let Some(first) = scans.first() else {
        return Err(ScanError::EmptyMesh);
    };
    validate_mesh(first)?;
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for &tri in first {
        if seen.insert(triangle_key(&tri, QUANT_SCALE)) {
            merged.push(tri);
        }
    }
    let mut reports = Vec::with_capacity(scans.len().saturating_sub(1));
    for scan in scans.iter().skip(1) {
        validate_mesh(scan)?;
        let report = register_scans(&merged, scan, opts)?;
        for &tri in scan {
            let aligned = report.transform.apply_triangle(tri);
            if seen.insert(triangle_key(&aligned, QUANT_SCALE)) {
                merged.push(aligned);
            }
        }
        reports.push(report);
    }
    Ok((merged, reports))
}
