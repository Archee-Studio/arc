use serde::{Deserialize, Serialize};

use super::analyze::{axis_range, clean_mm, median, percentile};
use super::formats::ScanCloud;
use super::{ScanAxis, ScanBounds, Triangle};

const OUTLIER_SIGMA_K: f64 = 3.5;
const IDENTITY_3X3: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaliperSpec {
    pub axis: Option<ScanAxis>,
    pub measured_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlignmentInfo {
    pub rotation: [[f64; 3]; 3],
    pub tilt_deg: f64,
    pub applied: bool,
}

impl Default for AlignmentInfo {
    fn default() -> Self {
        Self {
            rotation: IDENTITY_3X3,
            tilt_deg: 0.0,
            applied: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreprocessReport {
    pub alignment: AlignmentInfo,
    pub outliers_removed: usize,
    pub scale_factor: f64,
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn mat3_mul_vec(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [dot3(m[0], v), dot3(m[1], v), dot3(m[2], v)]
}

fn mat3_det(m: &[[f64; 3]; 3]) -> f64 {
    dot3(m[0], cross3(m[1], m[2]))
}

fn tri_centroid(tri: &Triangle) -> [f64; 3] {
    [
        (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
        (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
        (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
    ]
}

fn point_cloud_bounds(pts: &[[f64; 3]]) -> Option<ScanBounds> {
    let first = pts.first()?;
    let mut min = *first;
    let mut max = *first;
    for p in pts {
        min[0] = min[0].min(p[0]);
        min[1] = min[1].min(p[1]);
        min[2] = min[2].min(p[2]);
        max[0] = max[0].max(p[0]);
        max[1] = max[1].max(p[1]);
        max[2] = max[2].max(p[2]);
    }
    Some(ScanBounds { min, max })
}

fn mesh_bounds(tris: &[Triangle]) -> Option<ScanBounds> {
    let first = tris.first()?;
    let mut min = first.v[0];
    let mut max = first.v[0];
    for tri in tris {
        for p in tri.v {
            min[0] = min[0].min(p[0]);
            min[1] = min[1].min(p[1]);
            min[2] = min[2].min(p[2]);
            max[0] = max[0].max(p[0]);
            max[1] = max[1].max(p[1]);
            max[2] = max[2].max(p[2]);
        }
    }
    Some(ScanBounds { min, max })
}

fn outlier_flags(centers: &[[f64; 3]]) -> Vec<bool> {
    if centers.len() < 12 {
        return vec![false; centers.len()];
    }
    let mut xs: Vec<f64> = centers.iter().map(|p| p[0]).collect();
    let mut ys: Vec<f64> = centers.iter().map(|p| p[1]).collect();
    let mut zs: Vec<f64> = centers.iter().map(|p| p[2]).collect();
    let med = [median(&mut xs), median(&mut ys), median(&mut zs)];
    let mut dists: Vec<f64> = centers
        .iter()
        .map(|p| {
            let dx = p[0] - med[0];
            let dy = p[1] - med[1];
            let dz = p[2] - med[2];
            (dx * dx + dy * dy + dz * dz).sqrt()
        })
        .collect();
    let mut sorted = dists.clone();
    let q1 = percentile(&mut sorted, 0.25);
    let q3 = percentile(&mut sorted, 0.75);
    let p95 = percentile(&mut sorted, 0.95);
    let iqr = (q3 - q1).max(1e-3);
    let tukey_limit = (q3 + 3.0 * iqr).max(1.85 * p95);
    let n_f = f64::from(u32::try_from(dists.len()).unwrap_or(1));
    let mean = dists.iter().sum::<f64>() / n_f;
    let var = dists
        .iter()
        .map(|d| {
            let diff = *d - mean;
            diff * diff
        })
        .sum::<f64>()
        / n_f;
    let sigma = var.sqrt();
    let sigma_limit = mean + OUTLIER_SIGMA_K * sigma;
    let cutoff = tukey_limit.max(sigma_limit);
    let mut flagged: Vec<bool> = dists.drain(..).map(|d| d > cutoff).collect();
    let kept = flagged.iter().filter(|&&f| !f).count();
    if kept < 4 {
        flagged.fill(false);
    }
    flagged
}

pub(super) fn denoise_triangles(tris: &[Triangle]) -> (Vec<Triangle>, usize) {
    let centers: Vec<[f64; 3]> = tris.iter().map(tri_centroid).collect();
    let flags = outlier_flags(&centers);
    let mut out = Vec::with_capacity(tris.len());
    let mut removed = 0_usize;
    for (tri, is_out) in tris.iter().zip(flags) {
        if is_out {
            removed += 1;
        } else {
            out.push(*tri);
        }
    }
    (out, removed)
}

pub(super) fn denoise_points(pts: &[[f64; 3]]) -> (Vec<[f64; 3]>, usize) {
    let flags = outlier_flags(pts);
    let mut out = Vec::with_capacity(pts.len());
    let mut removed = 0_usize;
    for (p, is_out) in pts.iter().zip(flags) {
        if is_out {
            removed += 1;
        } else {
            out.push(*p);
        }
    }
    (out, removed)
}

fn m_get(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

fn m_set(m: &mut [[f64; 3]; 3], r: usize, c: usize, val: f64) {
    if let Some(slot) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *slot = val;
    }
}

fn v_get(v: &[f64; 3], idx: usize) -> f64 {
    v.get(idx).copied().unwrap_or(0.0)
}

pub(super) fn jacobi_eigen_3x3(mut a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut v = IDENTITY_3X3;
    let pairs = [(0_usize, 1_usize), (0, 2), (1, 2)];
    for _ in 0..64 {
        let mut max_off = 0.0_f64;
        for (p, q) in pairs {
            let apq = m_get(&a, p, q);
            max_off = max_off.max(apq.abs());
            if apq.abs() < 1e-13 {
                continue;
            }
            let app = m_get(&a, p, p);
            let aqq = m_get(&a, q, q);
            let tau = (aqq - app) / (2.0 * apq);
            let t = if tau >= 0.0 {
                1.0 / (tau + (1.0 + tau * tau).sqrt())
            } else {
                -1.0 / (-tau + (1.0 + tau * tau).sqrt())
            };
            let c = 1.0 / (1.0 + t * t).sqrt();
            let s = t * c;
            m_set(&mut a, p, p, app - t * apq);
            m_set(&mut a, q, q, aqq + t * apq);
            m_set(&mut a, p, q, 0.0);
            m_set(&mut a, q, p, 0.0);
            for r in 0..3 {
                if r == p || r == q {
                    continue;
                }
                let arp = m_get(&a, r, p);
                let arq = m_get(&a, r, q);
                let nrp = c * arp - s * arq;
                let nrq = s * arp + c * arq;
                m_set(&mut a, r, p, nrp);
                m_set(&mut a, p, r, nrp);
                m_set(&mut a, r, q, nrq);
                m_set(&mut a, q, r, nrq);
            }
            for row in 0..3 {
                let vp = m_get(&v, row, p);
                let vq = m_get(&v, row, q);
                m_set(&mut v, row, p, c * vp - s * vq);
                m_set(&mut v, row, q, s * vp + c * vq);
            }
        }
        if max_off < 1e-12 {
            break;
        }
    }
    let vals = [a[0][0], a[1][1], a[2][2]];
    let cols = [
        [v[0][0], v[1][0], v[2][0]],
        [v[0][1], v[1][1], v[2][1]],
        [v[0][2], v[1][2], v[2][2]],
    ];
    (vals, cols)
}

fn normalize3(v: [f64; 3]) -> [f64; 3] {
    let len = dot3(v, v).sqrt();
    if len > 1e-12 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [1.0, 0.0, 0.0]
    }
}

fn best_signed_alignment_matrix(vecs: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let perms: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let signs: [[f64; 3]; 8] = [
        [1.0, 1.0, 1.0],
        [1.0, 1.0, -1.0],
        [1.0, -1.0, 1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, 1.0],
        [-1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [-1.0, -1.0, -1.0],
    ];
    let mut best = IDENTITY_3X3;
    let mut best_trace = f64::NEG_INFINITY;
    for p in perms {
        let v0 = vecs.get(p[0]).copied().unwrap_or([1.0, 0.0, 0.0]);
        let v1 = vecs.get(p[1]).copied().unwrap_or([0.0, 1.0, 0.0]);
        let v2 = vecs.get(p[2]).copied().unwrap_or([0.0, 0.0, 1.0]);
        for s in signs {
            let r = [
                [v0[0] * s[0], v0[1] * s[0], v0[2] * s[0]],
                [v1[0] * s[1], v1[1] * s[1], v1[2] * s[1]],
                [v2[0] * s[2], v2[1] * s[2], v2[2] * s[2]],
            ];
            if mat3_det(&r) > 0.5 {
                let trace = r[0][0] + r[1][1] + r[2][2];
                if trace > best_trace {
                    best_trace = trace;
                    best = r;
                }
            }
        }
    }
    best
}

fn covariance_from_samples(samples: &[([f64; 3], f64)]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut sum = [0.0_f64; 3];
    let mut w_sum = 0.0_f64;
    for &(p, w) in samples {
        sum[0] += p[0] * w;
        sum[1] += p[1] * w;
        sum[2] += p[2] * w;
        w_sum += w;
    }
    if w_sum <= 1e-12 {
        return ([0.0; 3], IDENTITY_3X3);
    }
    let mu = [sum[0] / w_sum, sum[1] / w_sum, sum[2] / w_sum];
    let mut cov = [[0.0_f64; 3]; 3];
    for &(p, w) in samples {
        let d = [p[0] - mu[0], p[1] - mu[1], p[2] - mu[2]];
        for i in 0..3 {
            let di = v_get(&d, i);
            for j in 0..3 {
                let prev = m_get(&cov, i, j);
                m_set(&mut cov, i, j, prev + w * di * v_get(&d, j));
            }
        }
    }
    for row in &mut cov {
        for cell in row {
            *cell /= w_sum;
        }
    }
    (mu, cov)
}

fn compute_pca_rotation(samples: &[([f64; 3], f64)]) -> ([f64; 3], AlignmentInfo) {
    let (mu, cov) = covariance_from_samples(samples);
    let (_vals, raw_vecs) = jacobi_eigen_3x3(cov);
    let e0 = normalize3(raw_vecs[0]);
    let e1 = normalize3(raw_vecs[1]);
    let mut e2 = normalize3(cross3(e0, e1));
    if dot3(e2, raw_vecs[2]) < 0.0 {
        e2 = [-e2[0], -e2[1], -e2[2]];
    }
    let r = best_signed_alignment_matrix([e0, e1, e2]);
    let trace = r[0][0] + r[1][1] + r[2][2];
    let cos_theta = ((trace - 1.0) * 0.5).clamp(-1.0, 1.0);
    let tilt_deg = clean_mm(cos_theta.acos().to_degrees());
    (
        mu,
        AlignmentInfo {
            rotation: r,
            tilt_deg,
            applied: tilt_deg > 1e-3,
        },
    )
}

pub(super) fn align_triangles_pca(tris: &[Triangle]) -> (Vec<Triangle>, AlignmentInfo) {
    let mut samples = Vec::with_capacity(tris.len().saturating_mul(3));
    for tri in tris {
        let e1 = [
            tri.v[1][0] - tri.v[0][0],
            tri.v[1][1] - tri.v[0][1],
            tri.v[1][2] - tri.v[0][2],
        ];
        let e2 = [
            tri.v[2][0] - tri.v[0][0],
            tri.v[2][1] - tri.v[0][1],
            tri.v[2][2] - tri.v[0][2],
        ];
        let c = cross3(e1, e2);
        let area = 0.5 * dot3(c, c).sqrt();
        let w = if area > 1e-12 { area / 3.0 } else { 1.0 / 3.0 };
        for p in tri.v {
            samples.push((p, w));
        }
    }
    let (mu, info) = compute_pca_rotation(&samples);
    if !info.applied {
        return (tris.to_vec(), info);
    }
    let r = info.rotation;
    let rotated: Vec<Triangle> = tris
        .iter()
        .map(|tri| {
            let v = tri.v.map(|p| {
                let d = [p[0] - mu[0], p[1] - mu[1], p[2] - mu[2]];
                let q = mat3_mul_vec(&r, d);
                [q[0] + mu[0], q[1] + mu[1], q[2] + mu[2]]
            });
            let n = normalize3(mat3_mul_vec(&r, tri.normal));
            Triangle { normal: n, v }
        })
        .collect();
    (rotated, info)
}

pub(super) fn align_points_pca(pts: &[[f64; 3]]) -> (Vec<[f64; 3]>, AlignmentInfo) {
    let samples: Vec<([f64; 3], f64)> = pts.iter().map(|&p| (p, 1.0)).collect();
    let (mu, info) = compute_pca_rotation(&samples);
    if !info.applied {
        return (pts.to_vec(), info);
    }
    let r = info.rotation;
    let rotated = pts
        .iter()
        .map(|&p| {
            let d = [p[0] - mu[0], p[1] - mu[1], p[2] - mu[2]];
            let q = mat3_mul_vec(&r, d);
            [q[0] + mu[0], q[1] + mu[1], q[2] + mu[2]]
        })
        .collect();
    (rotated, info)
}

fn span_for_caliper(bounds: &ScanBounds, spec: CaliperSpec) -> f64 {
    match spec.axis {
        Some(ax) => {
            let (lo, hi) = axis_range(bounds, ax);
            hi - lo
        }
        None => {
            let size = bounds.size();
            size[0].max(size[1]).max(size[2])
        }
    }
}

pub(super) fn apply_caliper_mesh(tris: &mut [Triangle], spec: CaliperSpec) -> f64 {
    if !spec.measured_mm.is_finite() || spec.measured_mm <= 0.0 {
        return 1.0;
    }
    let Some(bounds) = mesh_bounds(tris) else {
        return 1.0;
    };
    let span = span_for_caliper(&bounds, spec);
    if span <= 1e-6 {
        return 1.0;
    }
    let factor = spec.measured_mm / span;
    let origin = bounds.min;
    for tri in tris {
        for p in &mut tri.v {
            p[0] = origin[0] + (p[0] - origin[0]) * factor;
            p[1] = origin[1] + (p[1] - origin[1]) * factor;
            p[2] = origin[2] + (p[2] - origin[2]) * factor;
        }
    }
    factor
}

pub(super) fn apply_caliper_points(pts: &mut [[f64; 3]], spec: CaliperSpec) -> f64 {
    if !spec.measured_mm.is_finite() || spec.measured_mm <= 0.0 {
        return 1.0;
    }
    let Some(bounds) = point_cloud_bounds(pts) else {
        return 1.0;
    };
    let span = span_for_caliper(&bounds, spec);
    if span <= 1e-6 {
        return 1.0;
    }
    let factor = spec.measured_mm / span;
    let origin = bounds.min;
    for p in pts {
        p[0] = origin[0] + (p[0] - origin[0]) * factor;
        p[1] = origin[1] + (p[1] - origin[1]) * factor;
        p[2] = origin[2] + (p[2] - origin[2]) * factor;
    }
    factor
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PreprocessConfig {
    pub(super) denoise: bool,
    pub(super) auto_align: bool,
    pub(super) caliper: Option<CaliperSpec>,
}

pub(super) fn preprocess_cloud(
    cloud: ScanCloud,
    cfg: PreprocessConfig,
) -> (ScanCloud, PreprocessReport) {
    match cloud {
        ScanCloud::Mesh(mut tris) => {
            let mut outliers_removed = 0_usize;
            if cfg.denoise {
                let (clean, dropped) = denoise_triangles(&tris);
                tris = clean;
                outliers_removed = dropped;
            }
            let alignment = if cfg.auto_align {
                let (aligned, info) = align_triangles_pca(&tris);
                tris = aligned;
                info
            } else {
                AlignmentInfo::default()
            };
            let scale_factor = cfg
                .caliper
                .map_or(1.0, |spec| apply_caliper_mesh(&mut tris, spec));
            (
                ScanCloud::Mesh(tris),
                PreprocessReport {
                    alignment,
                    outliers_removed,
                    scale_factor,
                },
            )
        }
        ScanCloud::Points(mut pts) => {
            let mut outliers_removed = 0_usize;
            if cfg.denoise {
                let (clean, dropped) = denoise_points(&pts);
                pts = clean;
                outliers_removed = dropped;
            }
            let alignment = if cfg.auto_align {
                let (aligned, info) = align_points_pca(&pts);
                pts = aligned;
                info
            } else {
                AlignmentInfo::default()
            };
            let scale_factor = cfg
                .caliper
                .map_or(1.0, |spec| apply_caliper_points(&mut pts, spec));
            (
                ScanCloud::Points(pts),
                PreprocessReport {
                    alignment,
                    outliers_removed,
                    scale_factor,
                },
            )
        }
    }
}
