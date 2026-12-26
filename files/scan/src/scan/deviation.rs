use std::fmt::Write as _;

use arc_design::{Library, design};
use arc_mesh::{Detail, Skin, skin, whole};
use arc_solid::Body;
use serde::{Deserialize, Serialize};

use super::analyze::{clean_mm, percentile};
use super::{ScanError, Triangle};

const MAX_DEVIATION_SAMPLES: usize = 1_500;
const SVG_W: f64 = 640.0;
const SVG_H: f64 = 480.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeviationReport {
    pub sample_count: usize,
    pub tol_mm: f64,
    pub rms_mm: f64,
    pub p50_mm: f64,
    pub p95_mm: f64,
    pub p99_mm: f64,
    pub max_mm: f64,
    pub within_tol_pct: f64,
    pub passed: bool,
    pub deviation_svg: String,
}

#[derive(Clone, Copy)]
struct RefTri {
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
    n: [f64; 3],
    bmin: [f64; 3],
    bmax: [f64; 3],
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale3(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn make_ref_tri(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> RefTri {
    let cr = cross3(sub3(b, a), sub3(c, a));
    let len = dot3(cr, cr).sqrt();
    let n = if len > 1e-12 {
        [cr[0] / len, cr[1] / len, cr[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    };
    let bmin = [
        a[0].min(b[0]).min(c[0]),
        a[1].min(b[1]).min(c[1]),
        a[2].min(b[2]).min(c[2]),
    ];
    let bmax = [
        a[0].max(b[0]).max(c[0]),
        a[1].max(b[1]).max(c[1]),
        a[2].max(b[2]).max(c[2]),
    ];
    RefTri {
        a,
        b,
        c,
        n,
        bmin,
        bmax,
    }
}

fn closest_point_on_tri(p: [f64; 3], t: &RefTri) -> [f64; 3] {
    let ab = sub3(t.b, t.a);
    let ac = sub3(t.c, t.a);
    let ap = sub3(p, t.a);
    let d1 = dot3(ab, ap);
    let d2 = dot3(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return t.a;
    }
    let bp = sub3(p, t.b);
    let d3 = dot3(ab, bp);
    let d4 = dot3(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return t.b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return add3(t.a, scale3(ab, v));
    }
    let cp = sub3(p, t.c);
    let d5 = dot3(ab, cp);
    let d6 = dot3(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return t.c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return add3(t.a, scale3(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add3(t.b, scale3(sub3(t.c, t.b), w));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    add3(t.a, add3(scale3(ab, v), scale3(ac, w)))
}

fn aabb_dist_sq(p: [f64; 3], bmin: [f64; 3], bmax: [f64; 3]) -> f64 {
    let mut d2 = 0.0;
    for k in 0..3 {
        let v = p.get(k).copied().unwrap_or(0.0);
        let lo = bmin.get(k).copied().unwrap_or(0.0);
        let hi = bmax.get(k).copied().unwrap_or(0.0);
        if v < lo {
            let d = lo - v;
            d2 += d * d;
        } else if v > hi {
            let d = v - hi;
            d2 += d * d;
        }
    }
    d2
}

fn signed_dist_to_mesh(p: [f64; 3], ref_tris: &[RefTri]) -> f64 {
    let mut best_sq = f64::INFINITY;
    let mut best_sign = 1.0_f64;
    for tri in ref_tris {
        if aabb_dist_sq(p, tri.bmin, tri.bmax) >= best_sq {
            continue;
        }
        let q = closest_point_on_tri(p, tri);
        let diff = sub3(p, q);
        let d2 = dot3(diff, diff);
        if d2 < best_sq {
            best_sq = d2;
            best_sign = if dot3(diff, tri.n) < 0.0 { -1.0 } else { 1.0 };
        }
    }
    best_sign * best_sq.sqrt()
}

fn bodies_to_ref_tris(bodies: &[Body]) -> Vec<RefTri> {
    let detail = Detail {
        sag: 0.08,
        fair: false,
    };
    let mut out = Vec::new();
    for body in bodies {
        let mesh_skin: Skin = match whole(body, detail) {
            Ok(s) => s,
            Err(_) => {
                let mut combined = Skin::default();
                for leaf in body.leaves.iter().filter(|l| !l.cut) {
                    let s = skin(leaf, 50.0, detail);
                    let base = combined.points.len();
                    combined.points.extend(s.points);
                    for [a, b, c] in s.faces {
                        combined.faces.push([a + base, b + base, c + base]);
                    }
                }
                combined
            }
        };
        for [ia, ib, ic] in mesh_skin.faces {
            let (Some(pa), Some(pb), Some(pc)) = (
                mesh_skin.points.get(ia),
                mesh_skin.points.get(ib),
                mesh_skin.points.get(ic),
            ) else {
                continue;
            };
            out.push(make_ref_tri(
                [pa.x, pa.y, pa.z],
                [pb.x, pb.y, pb.z],
                [pc.x, pc.y, pc.z],
            ));
        }
    }
    out
}

fn compile_arcl_ref_tris(arcl_source: &str) -> Result<Vec<RefTri>, ScanError> {
    let file = "reconstructed.arcl";
    let reader = |path: &str| (path == file).then(|| arcl_source.to_owned());
    let lib = Library::load(file, &reader)
        .map_err(|errs| ScanError::InvalidFormat(format!("arcl load error: {}", errs.len())))?;
    let (_built, bodies) = design(&lib, None)
        .map_err(|errs| ScanError::InvalidFormat(format!("arcl design error: {}", errs.len())))?;
    let tris = bodies_to_ref_tris(&bodies);
    if tris.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    Ok(tris)
}

fn bounds_center_and_span(pts: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in pts {
        for k in 0..3 {
            if let (Some(l), Some(h), Some(&v)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
                *l = l.min(v);
                *h = h.max(v);
            }
        }
    }
    let center = [
        0.5 * (lo[0] + hi[0]),
        0.5 * (lo[1] + hi[1]),
        0.5 * (lo[2] + hi[2]),
    ];
    let span = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    (center, span)
}

fn cube_rotations() -> Vec<[[f64; 3]; 3]> {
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
    let mut rots = Vec::with_capacity(24);
    for p in perms {
        for s in signs {
            let mut m = [[0.0_f64; 3]; 3];
            if let Some(slot) = m[0].get_mut(p[0]) {
                *slot = s[0];
            }
            if let Some(slot) = m[1].get_mut(p[1]) {
                *slot = s[1];
            }
            if let Some(slot) = m[2].get_mut(p[2]) {
                *slot = s[2];
            }
            let det = dot3(m[0], cross3(m[1], m[2]));
            if det > 0.5 {
                rots.push(m);
            }
        }
    }
    rots
}

fn apply_rot(r: &[[f64; 3]; 3], p: [f64; 3]) -> [f64; 3] {
    [dot3(r[0], p), dot3(r[1], p), dot3(r[2], p)]
}

fn best_aligned_samples(scan_pts: &[[f64; 3]], ref_tris: &[RefTri]) -> Vec<[f64; 3]> {
    let ref_pts: Vec<[f64; 3]> = ref_tris.iter().flat_map(|t| [t.a, t.b, t.c]).collect();
    let (scan_c, scan_s) = bounds_center_and_span(scan_pts);
    let (ref_c, ref_s) = bounds_center_and_span(&ref_pts);
    let probe_step = (scan_pts.len() / 64).max(1);
    let probe: Vec<[f64; 3]> = scan_pts.iter().step_by(probe_step).copied().collect();
    let mut best_err = probe
        .iter()
        .map(|&p| signed_dist_to_mesh(p, ref_tris).powi(2))
        .sum::<f64>();
    let mut best_choice: Option<[[f64; 3]; 3]> = None;
    let span_max = scan_s[0].max(scan_s[1]).max(scan_s[2]).max(1.0);
    for r in cube_rotations() {
        let rot_s = apply_rot(&r, scan_s).map(f64::abs);
        let span_diff = (rot_s[0] - ref_s[0])
            .abs()
            .max((rot_s[1] - ref_s[1]).abs())
            .max((rot_s[2] - ref_s[2]).abs());
        if span_diff > 0.35 * span_max + 2.0 {
            continue;
        }
        let err = probe
            .iter()
            .map(|&p| {
                let q = add3(apply_rot(&r, sub3(p, scan_c)), ref_c);
                signed_dist_to_mesh(q, ref_tris).powi(2)
            })
            .sum::<f64>();
        if err + 1e-6 < best_err {
            best_err = err;
            best_choice = Some(r);
        }
    }
    match best_choice {
        None => scan_pts.to_vec(),
        Some(r) => scan_pts
            .iter()
            .map(|&p| add3(apply_rot(&r, sub3(p, scan_c)), ref_c))
            .collect(),
    }
}

fn sample_scan_points(scan_tris: &[Triangle]) -> Vec<[f64; 3]> {
    let mut raw = Vec::with_capacity(scan_tris.len());
    for tri in scan_tris {
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        raw.push(mid);
    }
    if raw.len() <= MAX_DEVIATION_SAMPLES {
        return raw;
    }
    let step = (raw.len() / MAX_DEVIATION_SAMPLES).max(1);
    raw.into_iter()
        .step_by(step)
        .take(MAX_DEVIATION_SAMPLES)
        .collect()
}

fn nice_scale_bar_mm(span_mm: f64) -> f64 {
    let target = (0.22 * span_mm).max(1.0);
    let steps = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 500.0];
    steps
        .iter()
        .copied()
        .min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs()))
        .unwrap_or(10.0)
}

struct SvgStats<'a> {
    tol_mm: f64,
    rms_mm: f64,
    p95_mm: f64,
    max_mm: f64,
    within_pct: f64,
    status: &'a str,
}

fn render_deviation_svg(pts: &[[f64; 3]], signed_errs: &[f64], stats: &SvgStats<'_>) -> String {
    let SvgStats {
        tol_mm,
        rms_mm,
        p95_mm,
        max_mm,
        within_pct,
        status,
    } = *stats;
    let (_, span) = bounds_center_and_span(pts);
    let mut axes = [(0_usize, span[0]), (1, span[1]), (2, span[2])];
    axes.sort_by(|a, b| b.1.total_cmp(&a.1));
    let iu = axes[0].0;
    let iv = axes[1].0;
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    for p in pts {
        let u = p.get(iu).copied().unwrap_or(0.0);
        let v = p.get(iv).copied().unwrap_or(0.0);
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        v_min = v_min.min(v);
        v_max = v_max.max(v);
    }
    let du = (u_max - u_min).max(1.0);
    let dv = (v_max - v_min).max(1.0);
    let plot_x = 40.0;
    let plot_y = 56.0;
    let plot_w = SVG_W - 80.0;
    let plot_h = SVG_H - 130.0;
    let scale = (plot_w / du).min(plot_h / dv);
    let off_x = plot_x + 0.5 * (plot_w - du * scale);
    let off_y = plot_y + 0.5 * (plot_h - dv * scale);
    let mut svg = String::new();
    let _w = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{SVG_W:.0}\" height=\"{SVG_H:.0}\" viewBox=\"0 0 {SVG_W:.0} {SVG_H:.0}\">"
    );
    let _w = writeln!(
        svg,
        "  <rect width=\"100%\" height=\"100%\" fill=\"#ffffff\" stroke=\"#d4d4d8\" stroke-width=\"1\"/>"
    );
    let _w = writeln!(
        svg,
        "  <text x=\"20\" y=\"30\" font-family=\"monospace\" font-size=\"14\" fill=\"#18181b\">Scan Deviation Heatmap ({status}) | RMS {rms_mm:.3} mm | P95 {p95_mm:.3} mm | Max {max_mm:.3} mm | {within_pct:.1}% &lt;= {tol_mm:.2} mm</text>"
    );
    let _w = writeln!(
        svg,
        "  <rect x=\"{plot_x:.1}\" y=\"{plot_y:.1}\" width=\"{plot_w:.1}\" height=\"{plot_h:.1}\" fill=\"#fafafa\" stroke=\"#e4e4e7\"/>"
    );
    for (p, &d) in pts.iter().zip(signed_errs) {
        let u = p.get(iu).copied().unwrap_or(0.0);
        let v = p.get(iv).copied().unwrap_or(0.0);
        let sx = off_x + (u - u_min) * scale;
        let sy = off_y + (v_max - v) * scale;
        let ad = d.abs();
        let color = if ad <= tol_mm {
            "#22c55e"
        } else if ad <= 2.0 * tol_mm {
            "#f59e0b"
        } else {
            "#ef4444"
        };
        let _w = writeln!(
            svg,
            "  <circle cx=\"{sx:.1}\" cy=\"{sy:.1}\" r=\"2.5\" fill=\"{color}\" fill-opacity=\"0.85\"/>"
        );
    }
    let bar_mm = nice_scale_bar_mm(du.max(dv));
    let bar_px = (bar_mm * scale).clamp(24.0, 200.0);
    let ly = SVG_H - 42.0;
    let _w = writeln!(
        svg,
        "  <line x1=\"40\" y1=\"{ly:.1}\" x2=\"{:.1}\" y2=\"{ly:.1}\" stroke=\"#18181b\" stroke-width=\"2.5\"/>",
        40.0 + bar_px
    );
    let _w = writeln!(
        svg,
        "  <text x=\"40\" y=\"{:.1}\" font-family=\"monospace\" font-size=\"12\" fill=\"#18181b\">{bar_mm:.0} mm</text>",
        ly + 18.0
    );
    let lx = 280.0;
    let _w = writeln!(
        svg,
        "  <circle cx=\"{lx:.1}\" cy=\"{ly:.1}\" r=\"5\" fill=\"#22c55e\"/><text x=\"{:.1}\" y=\"{:.1}\" font-family=\"monospace\" font-size=\"12\" fill=\"#18181b\">&lt;= {tol_mm:.2} mm</text>",
        lx + 10.0,
        ly + 4.0
    );
    let lx2 = lx + 110.0;
    let _w = writeln!(
        svg,
        "  <circle cx=\"{lx2:.1}\" cy=\"{ly:.1}\" r=\"5\" fill=\"#f59e0b\"/><text x=\"{:.1}\" y=\"{:.1}\" font-family=\"monospace\" font-size=\"12\" fill=\"#18181b\">&lt;= {:.2} mm</text>",
        lx2 + 10.0,
        ly + 4.0,
        2.0 * tol_mm
    );
    let lx3 = lx2 + 115.0;
    let _w = writeln!(
        svg,
        "  <circle cx=\"{lx3:.1}\" cy=\"{ly:.1}\" r=\"5\" fill=\"#ef4444\"/><text x=\"{:.1}\" y=\"{:.1}\" font-family=\"monospace\" font-size=\"12\" fill=\"#18181b\">&gt; {:.2} mm</text>",
        lx3 + 10.0,
        ly + 4.0,
        2.0 * tol_mm
    );
    let _w = writeln!(svg, "</svg>");
    svg
}

pub fn compute_deviation(
    scan_tris: &[Triangle],
    reconstructed_arcl_source: &str,
    tol_mm: f64,
) -> Result<DeviationReport, ScanError> {
    if scan_tris.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    let tol = if tol_mm.is_finite() && tol_mm > 0.0 {
        tol_mm
    } else {
        0.25
    };
    let ref_tris = compile_arcl_ref_tris(reconstructed_arcl_source)?;
    let raw_samples = sample_scan_points(scan_tris);
    let aligned = best_aligned_samples(&raw_samples, &ref_tris);
    let signed_errs: Vec<f64> = aligned
        .iter()
        .map(|&p| signed_dist_to_mesh(p, &ref_tris))
        .collect();
    let mut abs_errs: Vec<f64> = signed_errs.iter().map(|d| d.abs()).collect();
    let sample_count = abs_errs.len();
    let n_f = f64::from(u32::try_from(sample_count).unwrap_or(1));
    let sum_sq: f64 = abs_errs.iter().map(|d| d * d).sum();
    let rms_mm = clean_mm((sum_sq / n_f).sqrt());
    let p50_mm = clean_mm(percentile(&mut abs_errs, 0.50));
    let p95_mm = clean_mm(percentile(&mut abs_errs, 0.95));
    let p99_mm = clean_mm(percentile(&mut abs_errs, 0.99));
    let max_mm = clean_mm(abs_errs.iter().copied().fold(0.0_f64, f64::max));
    let within = abs_errs.iter().filter(|&&d| d <= tol).count();
    let within_f = f64::from(u32::try_from(within).unwrap_or(0));
    let within_tol_pct = clean_mm(100.0 * within_f / n_f);
    let passed = rms_mm <= tol && within_tol_pct >= 90.0;
    let status = if passed { "PASS" } else { "FAIL" };
    let deviation_svg = render_deviation_svg(
        &aligned,
        &signed_errs,
        &SvgStats {
            tol_mm: tol,
            rms_mm,
            p95_mm,
            max_mm,
            within_pct: within_tol_pct,
            status,
        },
    );
    Ok(DeviationReport {
        sample_count,
        tol_mm: clean_mm(tol),
        rms_mm,
        p50_mm,
        p95_mm,
        p99_mm,
        max_mm,
        within_tol_pct,
        passed,
        deviation_svg,
    })
}
