use std::f64::consts::TAU;
use arc_kernel::geom::TopoId;
use arc_kernel::geom::analytic_curves::{
    AnalyticSolid, CurveKind, ProjectedCurve2D::{Arc2D, Ellipse2D, Line2D},
    ProjectedCurve2D, extract_analytic_curves, project_curve_ortho,
};
use crate::mcad::error::StepError;
use crate::mcad::lift_verify::{
    DrawingFeature2D::{Arc, Circle, LineSeg}, InputDrawingView, LiftVerifyReport,
    OrthoViewId, verify_lifted_solid_against_views,
};

const DEGEN: f64 = 1e-12;
const FULL_EPS: f64 = 1e-6;
const SAMPLES: usize = 32;
const DUP_TOL: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chamfer2DMetrics { pub mean_chamfer_m: f64, pub hausdorff_m: f64, pub iou_approx: f64, pub sample_count: usize }
#[derive(Debug, Clone, PartialEq)]
pub struct RefinementReport {
    pub initial_chamfer_m: f64, pub final_chamfer_m: f64, pub initial_iou: f64, pub final_iou: f64,
    pub params: Vec<f64>, pub iterations: usize, pub final_verify: LiftVerifyReport,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutKind { DiameterFit, SurfaceFinish, LengthDim }
#[derive(Debug, Clone, PartialEq)]
pub struct Callout2D { pub text: String, pub view: OrthoViewId, pub nominal_d_m: Option<f64>, pub anchor_2d: [f64; 2], pub kind: CalloutKind }
#[derive(Debug, Clone, PartialEq)]
pub struct FeatureCandidate3D { pub part_id: String, pub face_label: String, pub topo_id: TopoId, pub axis_radius_m: Option<f64>, pub projected_center_2d: [f64; 2] }
#[derive(Debug, Clone, PartialEq)]
pub struct AnnotationBinding { pub callout_text: String, pub bound_face: Option<(String, TopoId)>, pub confidence: f64, pub ambiguous_candidates: Vec<String> }

fn fnum(n: usize) -> f64 { match u32::try_from(n) { Ok(v) => f64::from(v), Err(_) => f64::from(u32::MAX) } }
fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 { let ([x, y], [u, v]) = (a, b); (x - u).hypot(y - v) }
fn fin2(p: [f64; 2]) -> bool { let [x, y] = p; x.is_finite() && y.is_finite() }
fn arc_pt(c: [f64; 2], r: f64, a: f64) -> [f64; 2] { let ([x, y], (s, o)) = (c, a.sin_cos()); [x + r * o, y + r * s] }
fn sample_line(a: [f64; 2], b: [f64; 2], n: usize, out: &mut Vec<[f64; 2]>) {
    let ([x, y], [u, v]) = (a, b);
    if n <= 1 { out.push([0.5 * (x + u), 0.5 * (y + v)]); return; }
    let d = fnum(n - 1);
    for i in 0..n { let t = fnum(i) / d; out.push([x + (u - x) * t, y + (v - y) * t]); }
}
fn sample_arc(c: [f64; 2], r: f64, s: f64, w: f64, n: usize, out: &mut Vec<[f64; 2]>) {
    let full = (w.abs() - TAU).abs() <= FULL_EPS;
    let (span, d) = if full { (TAU, fnum(n)) } else if n <= 1 { out.push(arc_pt(c, r, s + 0.5 * w)); return; } else { (w, fnum(n - 1)) };
    for i in 0..n { out.push(arc_pt(c, r, s + span * fnum(i) / d)); }
}
fn sample_ellipse(p: ProjectedCurve2D, n: usize, out: &mut Vec<[f64; 2]>) {
    let Ellipse2D { center: (cx, cy), semi_major: mj, semi_minor: mn, major_angle_rad: ang, start_rad: s, sweep_rad: w, .. } = p else { return };
    if mj <= DEGEN { return; }
    let ((sa, ca), full) = (ang.sin_cos(), (w.abs() - TAU).abs() <= FULL_EPS);
    if mn <= DEGEN && full { sample_line([cx - mj * ca, cy - mj * sa], [cx + mj * ca, cy + mj * sa], n, out); return; }
    let pt = |t: f64| { let (st, ct) = t.sin_cos(); [cx + mj * ct * ca - mn * st * sa, cy + mj * ct * sa + mn * st * ca] };
    let (span, d) = if full { (TAU, fnum(n)) } else if n <= 1 { out.push(pt(s + 0.5 * w)); return; } else { (w, fnum(n - 1)) };
    for i in 0..n { out.push(pt(s + span * fnum(i) / d)); }
}
fn nf(context: &'static str) -> StepError { StepError::NonFiniteValue { context } }
fn ip(name: &'static str, value: f64) -> StepError { StepError::InvalidParameter { name, value } }
fn check_views(views: &[InputDrawingView]) -> Result<(), StepError> {
    for v in views { for f in &v.features { match f {
        LineSeg { a, b, .. } => if !fin2(*a) || !fin2(*b) { return Err(nf("line")); },
        Circle { center: c, radius: r, .. } => if !fin2(*c) || !r.is_finite() { return Err(nf("circle")); } else if *r <= 0.0 { return Err(ip("radius", *r)); },
        Arc { center: c, radius: r, start_rad: s, sweep_rad: w, .. } => if !fin2(*c) || !r.is_finite() || !s.is_finite() || !w.is_finite() { return Err(nf("arc")); } else if *r <= 0.0 { return Err(ip("radius", *r)); },
    } } }
    Ok(())
}
fn cdup_arc(a: ((f64, f64), f64, f64, f64), b: ((f64, f64), f64, f64, f64)) -> bool {
    let ((c1, r1, s1, w1), (c2, r2, s2, w2)) = (a, b);
    let full = (w1.abs() - TAU).abs() <= FULL_EPS && (w2.abs() - TAU).abs() <= FULL_EPS;
    dist2([c1.0, c1.1], [c2.0, c2.1]) <= DUP_TOL && (r1 - r2).abs() <= DUP_TOL && (full || ((s1 - s2).abs() <= FULL_EPS && (w1 - w2).abs() <= FULL_EPS))
}
fn curve_dup(a: &ProjectedCurve2D, b: &ProjectedCurve2D) -> bool {
    match (*a, *b) {
        (Line2D { start: a1, end: b1, .. }, Line2D { start: a2, end: b2, .. }) => {
            let (p1, q1, p2, q2) = ([a1.0, a1.1], [b1.0, b1.1], [a2.0, a2.1], [b2.0, b2.1]);
            dist2(p1, p2).max(dist2(q1, q2)).min(dist2(p1, q2).max(dist2(q1, p2))) <= DUP_TOL
        }
        (Arc2D { center: c1, radius: r1, start_rad: s1, sweep_rad: w1, .. }, Arc2D { center: c2, radius: r2, start_rad: s2, sweep_rad: w2, .. }) => cdup_arc((c1, r1, s1, w1), (c2, r2, s2, w2)),
        (Ellipse2D { center: c1, semi_major: m1, semi_minor: n1, major_angle_rad: a1, start_rad: s1, sweep_rad: w1, .. },
         Ellipse2D { center: c2, semi_major: m2, semi_minor: n2, major_angle_rad: a2, start_rad: s2, sweep_rad: w2, .. }) =>
            cdup_arc((c1, m1, s1, w1), (c2, m2, s2, w2)) && (n1 - n2).abs() <= DUP_TOL && (a1 - a2).abs() <= FULL_EPS,
        _ => false,
    }
}
fn sample_projected(solids: &[AnalyticSolid], view: OrthoViewId, n: usize) -> Result<Vec<[f64; 2]>, StepError> {
    let ((vd, u, v), mut cs) = (view.basis(), Vec::new());
    for s in solids { for c in &extract_analytic_curves(s, vd, 5.0)? {
        let p = project_curve_ortho(c, u, v, vd);
        let ax = matches!(p, Line2D { kind: CurveKind::CenterAxis, .. } | Arc2D { kind: CurveKind::CenterAxis, .. } | Ellipse2D { kind: CurveKind::CenterAxis, .. });
        if !ax && !cs.iter().any(|e| curve_dup(e, &p)) { cs.push(p); }
    } }
    let mut pts = Vec::with_capacity(cs.len().saturating_mul(n));
    for p in cs { match p {
        Line2D { start: a, end: b, .. } => { let (p, q) = ([a.0, a.1], [b.0, b.1]); if dist2(p, q) > DEGEN { sample_line(p, q, n, &mut pts); } }
        Arc2D { center: c, radius: r, start_rad: s, sweep_rad: w, .. } => if r > DEGEN { sample_arc([c.0, c.1], r, s, w, n, &mut pts); }
        Ellipse2D { .. } => sample_ellipse(p, n, &mut pts),
    } }
    Ok(pts)
}
fn diag(pts: &[[f64; 2]]) -> f64 {
    let Some(&[fx, fy]) = pts.first() else { return 0.0 };
    let (mut x0, mut x1, mut y0, mut y1) = (fx, fx, fy, fy);
    for &[x, y] in pts.iter().skip(1) { x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y); }
    (x1 - x0).hypot(y1 - y0)
}
fn nearest(p: [f64; 2], set: &[[f64; 2]]) -> f64 { set.iter().fold(f64::INFINITY, |b, &q| b.min(dist2(p, q))) }

pub fn compute_2d_view_chamfer(solids: &[AnalyticSolid], target_views: &[InputDrawingView], samples_per_curve: usize) -> Result<Chamfer2DMetrics, StepError> {
    if samples_per_curve == 0 { return Err(ip("samples_per_curve", 0.0)); }
    check_views(target_views)?;
    let (mut fs, mut bs, mut fc, mut bc, mut fh, mut bh, mut hd) = (0.0, 0.0, 0_usize, 0_usize, 0_usize, 0_usize, 0.0_f64);
    for v in target_views {
        let mut tp = Vec::with_capacity(v.features.len().saturating_mul(samples_per_curve));
        for f in &v.features { match f {
            LineSeg { a, b, .. } => sample_line(*a, *b, samples_per_curve, &mut tp),
            Circle { center: c, radius: r, .. } => sample_arc(*c, *r, 0.0, TAU, samples_per_curve, &mut tp),
            Arc { center: c, radius: r, start_rad: s, sweep_rad: w, .. } => sample_arc(*c, *r, *s, *w, samples_per_curve, &mut tp),
        } }
        let pp = sample_projected(solids, v.view, samples_per_curve)?;
        if tp.is_empty() && pp.is_empty() { continue; }
        if tp.is_empty() || pp.is_empty() { return Err(StepError::EmptyGeometry); }
        let band = (0.005 * diag(&tp)).max(1e-4);
        for (src, dst, sum, hits) in [(&tp, &pp, &mut fs, &mut fh), (&pp, &tp, &mut bs, &mut bh)] {
            for &p in src { let d = nearest(p, dst); *sum += d; hd = hd.max(d); if d <= band { *hits += 1; } }
        }
        fc = fc.saturating_add(tp.len()); bc = bc.saturating_add(pp.len());
    }
    let sample_count = fc.saturating_add(bc);
    if sample_count == 0 { return Ok(Chamfer2DMetrics { mean_chamfer_m: 0.0, hausdorff_m: 0.0, iou_approx: 1.0, sample_count: 0 }); }
    let (rec, pre) = (fnum(fh) / fnum(fc), fnum(bh) / fnum(bc));
    let iou_approx = if pre <= 0.0 || rec <= 0.0 { 0.0 } else { (1.0 / (1.0 / pre + 1.0 / rec - 1.0)).clamp(0.0, 1.0) };
    Ok(Chamfer2DMetrics { mean_chamfer_m: 0.5 * (fs / fnum(fc) + bs / fnum(bc)), hausdorff_m: hd, iou_approx, sample_count })
}

fn obj(m: Chamfer2DMetrics) -> f64 { m.mean_chamfer_m + 0.5 * m.hausdorff_m }

pub fn refine_solid_to_2d_views<F>(
    initial_params: &[f64], bounds: &[(f64, f64)], build_solids: F,
    target_views: &[InputDrawingView], tol_m: f64, max_iters: usize,
) -> Result<RefinementReport, StepError>
where F: Fn(&[f64]) -> Vec<AnalyticSolid> {
    if initial_params.is_empty() { return Err(StepError::EmptyGeometry); }
    if initial_params.len() != bounds.len() { return Err(ip("bounds_len", fnum(bounds.len()))); }
    if !tol_m.is_finite() || tol_m <= 0.0 { return Err(ip("tol_m", tol_m)); }
    if initial_params.iter().any(|p| !p.is_finite()) { return Err(nf("initial_params")); }
    for &(lo, hi) in bounds {
        if !lo.is_finite() || !hi.is_finite() { return Err(nf("bounds")); }
        if lo > hi { return Err(ip("bound_lo", lo)); }
    }
    check_views(target_views)?;
    let p0: Vec<f64> = initial_params.iter().zip(bounds).map(|(&x, &(lo, hi))| x.clamp(lo, hi)).collect();
    let init_s = build_solids(&p0);
    let mut best_m = compute_2d_view_chamfer(&init_s, target_views, SAMPLES)?;
    let (ic, ii, mut best_sc) = (best_m.mean_chamfer_m, best_m.iou_approx, obj(best_m));
    let done = |params, m: Chamfer2DMetrics, iterations, final_verify| RefinementReport {
        initial_chamfer_m: ic, final_chamfer_m: m.mean_chamfer_m, initial_iou: ii, final_iou: m.iou_approx, params, iterations, final_verify,
    };
    let (mut p, mut v) = (p0, verify_lifted_solid_against_views(&init_s, target_views, tol_m)?);
    let mut steps: Vec<f64> = bounds.iter().map(|&(lo, hi)| 0.1 * (hi - lo)).collect();
    let (min_step, mut cand, mut iters) = ((tol_m * 1e-3).max(1e-9), p.clone(), 0_usize);
    if !(v.verified && best_m.mean_chamfer_m < tol_m) {
        while iters < max_iters && steps.iter().copied().fold(0.0_f64, f64::max) >= min_step {
            iters += 1;
            let (prev, mut imp) = (p.clone(), false);
            for i in 0..p.len() {
                let (Some(&step), Some(&(lo, hi)), Some(&cur)) = (steps.get(i), bounds.get(i), p.get(i)) else { continue };
                if step <= 0.0 || lo >= hi { continue; }
                for dir in [1.0_f64, -1.0_f64] {
                    cand.copy_from_slice(&p);
                    let next = (cur + dir * step).clamp(lo, hi);
                    if (next - cur).abs() <= DEGEN { continue; }
                    if let Some(s) = cand.get_mut(i) { *s = next; }
                    if let Ok(m) = compute_2d_view_chamfer(&build_solids(&cand), target_views, SAMPLES) && obj(m) < best_sc {
                        (best_sc, best_m, imp) = (obj(m), m, true); p.copy_from_slice(&cand); break;
                    }
                }
            }
            if imp {
                cand.clear();
                cand.extend(p.iter().zip(&prev).zip(bounds).map(|((&c, &pr), &(lo, hi))| (c + c - pr).clamp(lo, hi)));
                if let Ok(m) = compute_2d_view_chamfer(&build_solids(&cand), target_views, SAMPLES) && obj(m) < best_sc {
                    (best_sc, best_m) = (obj(m), m); p.copy_from_slice(&cand);
                }
                if best_m.mean_chamfer_m < tol_m && best_m.hausdorff_m <= tol_m {
                    v = verify_lifted_solid_against_views(&build_solids(&p), target_views, tol_m)?;
                    if v.verified { return Ok(done(p, best_m, iters, v)); }
                }
            } else { for s in &mut steps { *s *= 0.5; } }
        }
        v = verify_lifted_solid_against_views(&build_solids(&p), target_views, tol_m)?;
    }
    Ok(done(p, best_m, iters, v))
}

fn parse_diam_m(t: &str) -> Option<f64> {
    let r = ['Ø', 'ø'].into_iter().find_map(|ch| t.find(ch).and_then(|i| t.get(i + ch.len_utf8()..)))?;
    let v = r.trim_start().chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse::<f64>().ok()?;
    (v.is_finite() && v > 0.0).then_some(v * 0.001)
}
fn d_score(nom_d: f64, axis_r: Option<f64>) -> f64 {
    let Some(r) = axis_r.filter(|x| x.is_finite() && *x > 0.0) else { return 0.0 };
    let e = (2.0 * r - nom_d).abs() / nom_d;
    if e <= 0.005 { 1.0 - 0.1 * (e / 0.005) } else if e <= 0.05 { 0.5 * (1.0 - (e - 0.005) / 0.045) } else { 0.0 }
}
fn score_cand(c: &Callout2D, f: &FeatureCandidate3D) -> f64 {
    let nd = c.nominal_d_m.or_else(|| (c.kind == CalloutKind::DiameterFit).then(|| parse_diam_m(&c.text)).flatten()).filter(|d| d.is_finite() && *d > 0.0);
    let prox = 1.0 / (1.0 + (dist2(c.anchor_2d, f.projected_center_2d) / nd.map_or(0.05, |d| (2.5 * d).max(0.05))).powi(2));
    use CalloutKind::{DiameterFit as D, LengthDim as L, SurfaceFinish as S};
    match (c.kind, nd) {
        (D, Some(d)) => 0.85 * d_score(d, f.axis_radius_m) + 0.15 * prox,
        (D, None) => if f.axis_radius_m.is_some() { 0.425 + 0.15 * prox } else { 0.15 * prox },
        (S, Some(d)) => 0.80 * d_score(d, f.axis_radius_m) + 0.20 * prox,
        (S, None) => 0.25 + 0.75 * prox,
        (L, Some(d)) => 0.60 * d_score(d, f.axis_radius_m) + 0.40 * prox,
        (L, None) => (if f.axis_radius_m.is_none() { 0.25 } else { 0.20 }) + 0.75 * prox,
    }
}

#[must_use]
pub fn map_2d_annotations_to_3d(callouts: &[Callout2D], candidates: &[FeatureCandidate3D]) -> Vec<AnnotationBinding> {
    callouts.iter().map(|c| {
        let mut sc: Vec<(usize, f64)> = candidates.iter().enumerate().map(|(i, f)| (i, score_cand(c, f))).collect();
        sc.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mk = |bound_face, confidence, ambiguous_candidates| AnnotationBinding { callout_text: c.text.clone(), bound_face, confidence, ambiguous_candidates };
        let (Some(&(_, bs)), Some(bf)) = (sc.first(), sc.first().and_then(|&(i, _)| candidates.get(i))) else { return mk(None, 0.0, Vec::new()); };
        let tied: Vec<usize> = sc.iter().filter(|&&(_, s)| s >= 0.5 && bs - s <= 0.05).map(|&(i, _)| i).collect();
        if tied.len() > 1 {
            let amb = tied.iter().filter_map(|&idx| {
                let fc = candidates.get(idx)?;
                let dup = tied.iter().any(|&o| o != idx && candidates.get(o).is_some_and(|oc| oc.face_label == fc.face_label));
                Some(if dup { format!("{}::{}", fc.part_id, fc.face_label) } else { fc.face_label.clone() })
            }).collect();
            mk(None, (bs / fnum(tied.len())).clamp(0.0, 1.0), amb)
        } else { mk((bs >= 0.85).then(|| (bf.part_id.clone(), bf.topo_id)), bs.clamp(0.0, 1.0), Vec::new()) }
    }).collect()
}
