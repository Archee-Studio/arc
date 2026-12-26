use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::ScanAxis;
use super::Triangle;
use super::analyze::{Seg2, axis_range, clean_mm, percentile, slice_mesh, transverse_extents};

const ISO54_MODULES: [f64; 13] = [
    0.5, 0.8, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0,
];
const ISO261_PITCHES: [f64; 10] = [0.5, 0.7, 0.8, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

const RADIAL_BINS: usize = 256;
const RADIAL_MIN_K: usize = 4;
const RADIAL_MAX_K: usize = 120;
const AXIAL_STATIONS: usize = 256;
const AXIAL_RAYS: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RadialPeriodicFit {
    pub tooth_count: u32,
    pub outer_d_mm: f64,
    pub root_d_mm: f64,
    pub pitch_d_mm: f64,
    pub module_mm: f64,
    pub confidence: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AxialThreadFit {
    pub major_d_mm: f64,
    pub minor_d_mm: f64,
    pub pitch_mm: f64,
    pub iso_designation: String,
    pub confidence: f64,
}

fn snap_nearest(value: f64, table: &[f64]) -> f64 {
    let mut best = table.first().copied().unwrap_or(value);
    let mut best_err = (value - best).abs();
    for &cand in table {
        let err = (value - cand).abs();
        if err < best_err {
            best = cand;
            best_err = err;
        }
    }
    best
}

fn fmt_pitch(v: f64) -> String {
    let text = format!("{v:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn mesh_bounds(triangles: &[Triangle]) -> Option<([f64; 3], [f64; 3])> {
    if triangles.is_empty() {
        return None;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for tri in triangles {
        for p in tri.v {
            for k in 0..3 {
                if let (Some(mn), Some(mx), Some(&val)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
                    *mn = mn.min(val);
                    *mx = mx.max(val);
                }
            }
        }
    }
    if !lo[0].is_finite() || !hi[0].is_finite() {
        return None;
    }
    Some((lo, hi))
}

fn fill_circular_gaps(bins: &mut [f64]) {
    let n = bins.len();
    let known: Vec<usize> = bins
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| (v > 1e-6).then_some(i))
        .collect();
    if known.is_empty() || known.len() == n {
        return;
    }
    let orig = bins.to_vec();
    for (idx, val) in bins.iter_mut().enumerate() {
        if *val > 1e-6 {
            continue;
        }
        let mut prev_i = known.last().copied().unwrap_or(0);
        let mut next_i = known.first().copied().unwrap_or(0);
        for pair in known.windows(2) {
            if let [a, b] = *pair
                && a < idx
                && idx < b
            {
                prev_i = a;
                next_i = b;
                break;
            }
        }
        let span = if next_i > prev_i {
            next_i - prev_i
        } else {
            (next_i + n) - prev_i
        };
        let step = if idx > prev_i {
            idx - prev_i
        } else {
            (idx + n) - prev_i
        };
        let t = if span == 0 {
            0.0
        } else {
            f64::from(u32::try_from(step).unwrap_or(0))
                / f64::from(u32::try_from(span).unwrap_or(1))
        };
        let a_val = orig.get(prev_i).copied().unwrap_or(0.0);
        let b_val = orig.get(next_i).copied().unwrap_or(a_val);
        *val = a_val + t * (b_val - a_val);
    }
}

fn fill_linear_gaps(vals: &mut [f64]) {
    let known: Vec<usize> = vals
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| (v > 1e-6).then_some(i))
        .collect();
    let (Some(&first_i), Some(&last_i)) = (known.first(), known.last()) else {
        return;
    };
    let first_v = vals.get(first_i).copied().unwrap_or(0.0);
    let last_v = vals.get(last_i).copied().unwrap_or(0.0);
    for slot in vals.iter_mut().take(first_i) {
        *slot = first_v;
    }
    for slot in vals.iter_mut().skip(last_i + 1) {
        *slot = last_v;
    }
    for pair in known.windows(2) {
        let [a, b] = *pair else {
            continue;
        };
        let va = vals.get(a).copied().unwrap_or(0.0);
        let vb = vals.get(b).copied().unwrap_or(va);
        let denom = f64::from(u32::try_from(b - a).unwrap_or(1));
        for k in (a + 1)..b {
            let t = f64::from(u32::try_from(k - a).unwrap_or(0)) / denom;
            if let Some(slot) = vals.get_mut(k) {
                *slot = va + t * (vb - va);
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum DftWindow {
    Rect,
    Hann,
}

fn dft_magnitudes(signal: &[f64], k_min: usize, k_max: usize, window: DftWindow) -> Vec<f64> {
    let n = signal.len();
    if n < 4 || k_max < k_min {
        return Vec::new();
    }
    let n_f = f64::from(u32::try_from(n).unwrap_or(1));
    let mean = signal.iter().sum::<f64>() / n_f;
    let windowed: Vec<f64> = signal
        .iter()
        .enumerate()
        .map(|(idx, &v)| {
            let c = v - mean;
            match window {
                DftWindow::Hann => {
                    let idx_f = f64::from(u32::try_from(idx).unwrap_or(0));
                    let w = 0.5 * (1.0 - (TAU * idx_f / (n_f - 1.0)).cos());
                    c * w
                }
                DftWindow::Rect => c,
            }
        })
        .collect();
    let scale = match window {
        DftWindow::Hann => 4.0 / n_f,
        DftWindow::Rect => 2.0 / n_f,
    };
    let mut mags = Vec::with_capacity(k_max - k_min + 1);
    for k in k_min..=k_max {
        let k_f = f64::from(u32::try_from(k).unwrap_or(0));
        let mut re = 0.0_f64;
        let mut im = 0.0_f64;
        for (idx, &x) in windowed.iter().enumerate() {
            let idx_f = f64::from(u32::try_from(idx).unwrap_or(0));
            let ang = TAU * k_f * idx_f / n_f;
            re += x * ang.cos();
            im -= x * ang.sin();
        }
        mags.push(re.hypot(im) * scale);
    }
    mags
}

fn sample_radial_slice(segs: &[Seg2], center: [f64; 2]) -> Option<Vec<f64>> {
    if segs.is_empty() {
        return None;
    }
    let mut bins = vec![0.0_f64; RADIAL_BINS];
    let n_f = f64::from(u32::try_from(RADIAL_BINS).unwrap_or(256));
    let mut populated = 0_usize;
    for s in segs {
        for step in 0..=8_usize {
            let t = f64::from(u32::try_from(step).unwrap_or(0)) / 8.0;
            let px = s.a[0] + t * (s.b[0] - s.a[0]) - center[0];
            let py = s.a[1] + t * (s.b[1] - s.a[1]) - center[1];
            let r = px.hypot(py);
            if r < 1e-4 {
                continue;
            }
            let ang = py.atan2(px).rem_euclid(TAU) / TAU;
            let scaled = (ang * n_f).floor();
            let raw = format!("{scaled:.0}").parse::<usize>().unwrap_or(0);
            let idx = raw.min(RADIAL_BINS - 1);
            if let Some(slot) = bins.get_mut(idx) {
                if *slot <= 1e-6 {
                    populated += 1;
                }
                *slot = slot.max(r);
            }
        }
    }
    if populated < RADIAL_BINS / 3 {
        return None;
    }
    fill_circular_gaps(&mut bins);
    Some(bins)
}

#[must_use]
pub fn detect_radial_periodic(triangles: &[Triangle], axis: ScanAxis) -> Option<RadialPeriodicFit> {
    let (min, max) = mesh_bounds(triangles)?;
    let bounds = super::ScanBounds { min, max };
    let (a_min, a_max) = axis_range(&bounds, axis);
    let span = a_max - a_min;
    if span < 0.2 {
        return None;
    }
    let (lo, hi) = transverse_extents(&bounds, axis);
    let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
    let spec_len = RADIAL_MAX_K - RADIAL_MIN_K + 1;
    let mut avg_mag = vec![0.0_f64; spec_len];
    let mut slice_count = 0_usize;
    let mut r_outer_samples = Vec::new();
    let mut r_root_samples = Vec::new();
    for frac in [0.35_f64, 0.50, 0.65] {
        let z = a_min + frac * span;
        let segs = slice_mesh(triangles, axis, z);
        let Some(mut profile) = sample_radial_slice(&segs, center) else {
            continue;
        };
        let mags = dft_magnitudes(&profile, RADIAL_MIN_K, RADIAL_MAX_K, DftWindow::Rect);
        for (dst, &val) in avg_mag.iter_mut().zip(mags.iter()) {
            *dst += val;
        }
        r_outer_samples.push(percentile(&mut profile, 0.98));
        r_root_samples.push(percentile(&mut profile, 0.02));
        slice_count += 1;
    }
    if slice_count == 0 {
        return None;
    }
    let sc_f = f64::from(u32::try_from(slice_count).unwrap_or(1));
    for v in &mut avg_mag {
        *v /= sc_f;
    }
    let (best_offset, &peak_amp) = avg_mag
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let total_energy: f64 = avg_mag.iter().map(|v| v * v).sum();
    if total_energy < 1e-12 || peak_amp < 0.08 {
        return None;
    }
    let energy_frac = (peak_amp * peak_amp) / total_energy;
    let r_outer = percentile(&mut r_outer_samples, 0.5);
    let r_root = percentile(&mut r_root_samples, 0.5);
    let depth = r_outer - r_root;
    if depth < 0.2 || r_outer < 1.0 {
        return None;
    }
    let confidence = (energy_frac * 1.15).clamp(0.0, 1.0);
    if confidence < 0.25 {
        return None;
    }
    let tooth_count = u32::try_from(RADIAL_MIN_K + best_offset).unwrap_or(0);
    let outer_d_mm = clean_mm(2.0 * r_outer);
    let root_d_mm = clean_mm(2.0 * r_root);
    let est_module = outer_d_mm / f64::from(tooth_count + 2);
    let module_mm = snap_nearest(est_module, &ISO54_MODULES);
    let pitch_d_mm = clean_mm(module_mm * f64::from(tooth_count));
    Some(RadialPeriodicFit {
        tooth_count,
        outer_d_mm,
        root_d_mm,
        pitch_d_mm,
        module_mm,
        confidence: clean_mm(confidence),
    })
}

fn ray_outer_radius(segs: &[Seg2], center: [f64; 2], angle: f64) -> f64 {
    let dir_x = angle.cos();
    let dir_y = angle.sin();
    let mut best = 0.0_f64;
    for s in segs {
        let ax = s.a[0] - center[0];
        let ay = s.a[1] - center[1];
        let bx = s.b[0] - center[0];
        let by = s.b[1] - center[1];
        let dx = bx - ax;
        let dy = by - ay;
        let denom = dir_x * dy - dir_y * dx;
        if denom.abs() < 1e-12 {
            continue;
        }
        let t = (ax * dy - ay * dx) / denom;
        let u = (ax * dir_y - ay * dir_x) / denom;
        if t > 1e-4 && (-1e-4..=1.0001).contains(&u) {
            best = best.max(t);
        }
    }
    best
}

fn refined_peak_k(mags: &[f64], peak_idx: usize) -> f64 {
    let base = f64::from(u32::try_from(peak_idx).unwrap_or(0));
    if peak_idx == 0 || peak_idx + 1 >= mags.len() {
        return base;
    }
    let y0 = mags.get(peak_idx - 1).copied().unwrap_or(0.0);
    let y1 = mags.get(peak_idx).copied().unwrap_or(0.0);
    let y2 = mags.get(peak_idx + 1).copied().unwrap_or(0.0);
    let denom = y0 - 2.0 * y1 + y2;
    if denom.abs() < 1e-12 {
        return base;
    }
    let delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5);
    base + delta
}

fn detect_thread_ray_profiles(
    triangles: &[Triangle],
    axis: ScanAxis,
    center: [f64; 2],
    z_start: f64,
    z_span: f64,
) -> (Vec<Vec<f64>>, Vec<f64>) {
    let mut ray_vals = vec![vec![0.0_f64; AXIAL_STATIONS]; AXIAL_RAYS];
    let mut all_r = Vec::new();
    let n_f = f64::from(u32::try_from(AXIAL_STATIONS - 1).unwrap_or(1));
    let rays_f = f64::from(u32::try_from(AXIAL_RAYS).unwrap_or(1));
    for st in 0..AXIAL_STATIONS {
        let z = z_start + z_span * f64::from(u32::try_from(st).unwrap_or(0)) / n_f;
        let segs = slice_mesh(triangles, axis, z);
        if segs.is_empty() {
            continue;
        }
        for (ri, ray) in ray_vals.iter_mut().enumerate() {
            let ang = TAU * f64::from(u32::try_from(ri).unwrap_or(0)) / rays_f;
            let r = ray_outer_radius(&segs, center, ang);
            if r > 1e-4 {
                if let Some(slot) = ray.get_mut(st) {
                    *slot = r;
                }
                all_r.push(r);
            }
        }
    }
    for ray in &mut ray_vals {
        fill_linear_gaps(ray);
    }
    (ray_vals, all_r)
}

#[must_use]
pub fn detect_axial_thread(triangles: &[Triangle], axis: ScanAxis) -> Option<AxialThreadFit> {
    let (min, max) = mesh_bounds(triangles)?;
    let bounds = super::ScanBounds { min, max };
    let (a_min, a_max) = axis_range(&bounds, axis);
    let full_span = a_max - a_min;
    if full_span < 1.5 {
        return None;
    }
    let z_start = a_min + 0.08 * full_span;
    let z_span = 0.84 * full_span;
    let (lo, hi) = transverse_extents(&bounds, axis);
    let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
    let (ray_vals, mut all_r) =
        detect_thread_ray_profiles(triangles, axis, center, z_start, z_span);
    if all_r.len() < AXIAL_STATIONS {
        return None;
    }
    let k_min = 2_usize;
    let k_max = AXIAL_STATIONS / 2 - 1;
    let mut avg_mag = vec![0.0_f64; k_max - k_min + 1];
    let mut valid_rays = 0_usize;
    for ray in &ray_vals {
        if ray.iter().all(|&v| v <= 1e-6) {
            continue;
        }
        let mags = dft_magnitudes(ray, k_min, k_max, DftWindow::Hann);
        for (dst, &val) in avg_mag.iter_mut().zip(mags.iter()) {
            *dst += val;
        }
        valid_rays += 1;
    }
    if valid_rays == 0 {
        return None;
    }
    let vr_f = f64::from(u32::try_from(valid_rays).unwrap_or(1));
    for v in &mut avg_mag {
        *v /= vr_f;
    }
    let (peak_off, &peak_amp) = avg_mag
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    let total_energy: f64 = avg_mag.iter().map(|v| v * v).sum();
    if total_energy < 1e-12 || peak_amp < 0.08 {
        return None;
    }
    let energy_frac = (peak_amp * peak_amp) / total_energy;
    let k_ref = f64::from(u32::try_from(k_min).unwrap_or(2)) + refined_peak_k(&avg_mag, peak_off);
    if k_ref <= 0.5 {
        return None;
    }
    let est_pitch = z_span / k_ref;
    let pitch_mm = snap_nearest(est_pitch, &ISO261_PITCHES);
    if (est_pitch - pitch_mm).abs() / pitch_mm > 0.25 {
        return None;
    }
    let r_major = percentile(&mut all_r, 0.98);
    let r_minor = percentile(&mut all_r, 0.02);
    let depth = r_major - r_minor;
    if depth < 0.15 || depth < 0.2 * pitch_mm || depth > 1.3 * pitch_mm {
        return None;
    }
    let confidence = (energy_frac * 1.25).clamp(0.0, 1.0);
    if confidence < 0.25 {
        return None;
    }
    let major_d_mm = clean_mm(2.0 * r_major);
    let minor_d_mm = clean_mm(2.0 * r_minor);
    let nom_str = format!("{major_d_mm:.0}");
    let iso_designation = format!("M{nom_str}x{}", fmt_pitch(pitch_mm));
    Some(AxialThreadFit {
        major_d_mm,
        minor_d_mm,
        pitch_mm,
        iso_designation,
        confidence: clean_mm(confidence),
    })
}
