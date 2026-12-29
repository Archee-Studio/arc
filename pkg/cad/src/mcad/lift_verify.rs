use std::collections::BTreeSet;
use std::f64::consts::TAU;
use arc_kernel::geom::analytic_curves::{
    AnalyticSolid, CurveKind, ProjectedCurve2D::{Arc2D, Ellipse2D, Line2D}, ProjectedCurve2D,
    extract_analytic_curves, project_curve_ortho,
};
use crate::mcad::error::StepError;
use DrawingFeature2D::{Arc, Circle, LineSeg};
use MismatchKind::{ExtraIn3D, MissingIn3D, PositionMismatch, RadiusMismatch};

use arc_kernel::geom::Vec3;
const DEGEN: f64 = 1e-12;
const FULL_EPS: f64 = 1e-6;
const CORNER_TOL: f64 = 1e-5;
const DEPTH_TOL: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OrthoViewId { Front, Top, Right, Section }
impl OrthoViewId {
    #[must_use]
    pub const fn basis(self) -> (Vec3, Vec3, Vec3) {
        match self {
            Self::Front => (Vec3::UNIT_Z, Vec3::UNIT_X, Vec3::UNIT_Y),
            Self::Top => (Vec3::UNIT_Y, Vec3::UNIT_X, Vec3::new(0.0, 0.0, -1.0)),
            Self::Right => (Vec3::UNIT_X, Vec3::new(0.0, 0.0, -1.0), Vec3::UNIT_Y),
            Self::Section => (Vec3::new(-1.0, 0.0, 0.0), Vec3::UNIT_Z, Vec3::UNIT_Y),
        }
    }
    #[must_use] pub const fn view_dir(self) -> Vec3 { self.basis().0 }
    #[must_use] pub const fn u_axis(self) -> Vec3 { self.basis().1 }
    #[must_use] pub const fn v_axis(self) -> Vec3 { self.basis().2 }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DrawingFeature2D {
    LineSeg { a: [f64; 2], b: [f64; 2], hidden: bool, label: String },
    Circle { center: [f64; 2], radius: f64, hidden: bool, label: String },
    Arc { center: [f64; 2], radius: f64, start_rad: f64, sweep_rad: f64, label: String },
}
#[derive(Debug, Clone, PartialEq)]
pub struct InputDrawingView { pub view: OrthoViewId, pub features: Vec<DrawingFeature2D>, pub notes: Vec<String> }
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MismatchKind { MissingIn3D, ExtraIn3D, RadiusMismatch { expected_m: f64, actual_m: f64 }, PositionMismatch { deviation_m: f64 } }
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectionMismatch { pub view: OrthoViewId, pub kind: MismatchKind, pub feature_label: String, pub location_2d: [f64; 2] }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmbiguityQuestion { pub feature_label: String, pub view: OrthoViewId, pub question: String, pub candidates: Vec<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct LiftVerifyReport {
    pub matched_count: usize, pub missing_count: usize, pub extra_count: usize,
    pub max_deviation_m: f64, pub match_score_pct: f64,
    pub mismatches: Vec<ProjectionMismatch>, pub ambiguities: Vec<AmbiguityQuestion>, pub verified: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct A2 { c: [f64; 2], r: f64, s: f64, w: f64 }
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pf { Ln([f64; 2], [f64; 2]), Ci([f64; 2], f64), Ar(A2) }

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 { let ([x, y], [u, v]) = (a, b); (x - u).hypot(y - v) }
fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] { let ([x, y], [u, v]) = (a, b); [0.5 * (x + u), 0.5 * (y + v)] }
fn apt(c: [f64; 2], r: f64, a: f64) -> [f64; 2] { let ([x, y], (s, o)) = (c, a.sin_cos()); [x + r * o, y + r * s] }
fn fin2(p: [f64; 2]) -> bool { let [x, y] = p; x.is_finite() && y.is_finite() }
fn lerr(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 { dist(a, c).max(dist(b, d)).min(dist(a, d).max(dist(b, c))) }
fn aerr(x: A2, y: A2) -> f64 {
    let (p0, pm, p1) = (apt(x.c, x.r, x.s), apt(x.c, x.r, x.s + 0.5 * x.w), apt(x.c, x.r, x.s + x.w));
    let (q0, qm, q1) = (apt(y.c, y.r, y.s), apt(y.c, y.r, y.s + 0.5 * y.w), apt(y.c, y.r, y.s + y.w));
    dist(p0, q0).max(dist(pm, qm)).max(dist(p1, q1)).min(dist(p0, q1).max(dist(pm, qm)).max(dist(p1, q0)))
}
fn meta(f: &DrawingFeature2D) -> (&str, [f64; 2]) {
    match f { LineSeg { a, b, label, .. } => (label.as_str(), mid(*a, *b)), Circle { center, label, .. } | Arc { center, label, .. } => (label.as_str(), *center) }
}
fn check_views(views: &[InputDrawingView]) -> Result<(), StepError> {
    let nf = |context| Err(StepError::NonFiniteValue { context });
    for v in views { for f in &v.features { match f {
        LineSeg { a, b, .. } => if !fin2(*a) || !fin2(*b) { return nf("line"); },
        Circle { center: c, radius: r, .. } => { if !fin2(*c) || !r.is_finite() { return nf("circle"); } else if *r <= 0.0 { return Err(StepError::InvalidParameter { name: "radius", value: *r }); } }
        Arc { center: c, radius: r, start_rad: s, sweep_rad: w, .. } => { if !fin2(*c) || !r.is_finite() || !s.is_finite() || !w.is_finite() { return nf("arc"); } else if *r <= 0.0 { return Err(StepError::InvalidParameter { name: "radius", value: *r }); } }
    } } } Ok(())
}
fn dup(a: Pf, b: Pf, t: f64) -> bool {
    match (a, b) {
        (Pf::Ci(c1, r1), Pf::Ci(c2, r2)) => dist(c1, c2) <= t && (r1 - r2).abs() <= t,
        (Pf::Ar(x), Pf::Ar(y)) => dist(x.c, y.c) <= t && (x.r - y.r).abs() <= t && aerr(x, y) <= t,
        (Pf::Ln(a1, b1), Pf::Ln(a2, b2)) => lerr(a1, b1, a2, b2) <= t,
        _ => false,
    }
}
fn map_pc(p: ProjectedCurve2D, tol: f64) -> Option<Pf> {
    match p {
        Line2D { kind: CurveKind::CenterAxis, .. } | Arc2D { kind: CurveKind::CenterAxis, .. } | Ellipse2D { kind: CurveKind::CenterAxis, .. } => None,
        Line2D { start, end, .. } => { let (a, b) = ([start.0, start.1], [end.0, end.1]); (dist(a, b) > DEGEN).then_some(Pf::Ln(a, b)) }
        Arc2D { center, radius: r, start_rad: s, sweep_rad: w, .. } if r > DEGEN => { let c = [center.0, center.1]; Some(if (w.abs() - TAU).abs() <= FULL_EPS { Pf::Ci(c, r) } else { Pf::Ar(A2 { c, r, s, w }) }) }
        Ellipse2D { center, semi_major: mj, semi_minor: mn, major_angle_rad, sweep_rad, .. } if mj > DEGEN => {
            if mn <= DEGEN { let (sn, co) = major_angle_rad.sin_cos(); Some(Pf::Ln([center.0 - mj * co, center.1 - mj * sn], [center.0 + mj * co, center.1 + mj * sn])) }
            else if (mj - mn).abs() <= tol && (sweep_rad.abs() - TAU).abs() <= FULL_EPS { Some(Pf::Ci([center.0, center.1], 0.5 * (mj + mn))) } else { None }
        }
        _ => None,
    }
}
fn project(solids: &[AnalyticSolid], view: OrthoViewId, tol: f64) -> Result<Vec<Pf>, StepError> {
    let ((vd, u, v), dt, mut out) = (view.basis(), tol.max(DEGEN), Vec::new());
    for s in solids { for c in &extract_analytic_curves(s, vd, 5.0)? { if let Some(f) = map_pc(project_curve_ortho(c, u, v, vd), tol) && !out.iter().any(|&e| dup(e, f, dt)) { out.push(f); } } }
    Ok(out)
}
fn exact(t: &DrawingFeature2D, a: Pf, tol: f64) -> Option<f64> {
    match (t, a) {
        (Circle { center: tc, radius: tr, .. }, Pf::Ci(ac, ar)) => { let (ce, re) = (dist(*tc, ac), (tr - ar).abs()); (ce <= tol && re <= tol).then_some(ce.max(re)) }
        (Arc { center: tc, radius: tr, start_rad: s, sweep_rad: w, .. }, Pf::Ar(pa)) => { let ta = A2 { c: *tc, r: *tr, s: *s, w: *w }; let (ce, re, se) = (dist(ta.c, pa.c), (ta.r - pa.r).abs(), aerr(ta, pa)); (ce <= tol && re <= tol && se <= tol).then_some(ce.max(re).max(se)) }
        (LineSeg { a: ta, b: tb, .. }, Pf::Ln(aa, ab)) => { let e = lerr(*ta, *tb, aa, ab); (e <= tol).then_some(e) }
        _ => None,
    }
}
fn near(t: &DrawingFeature2D, a: Pf, tol: f64) -> Option<(MismatchKind, f64)> {
    let rp = |tc, tr: f64, ac, ar: f64| { let (ce, re) = (dist(tc, ac), (tr - ar).abs()); if ce <= tol { Some((RadiusMismatch { expected_m: tr, actual_m: ar }, re)) } else if re <= tol && ce <= tr.max(0.1) * 5.0 { Some((PositionMismatch { deviation_m: ce }, ce)) } else { None } };
    match (t, a) {
        (Circle { center: tc, radius: tr, .. }, Pf::Ci(ac, ar)) => rp(*tc, *tr, ac, ar),
        (Arc { center: tc, radius: tr, .. }, Pf::Ar(pa)) => rp(*tc, *tr, pa.c, pa.r),
        (LineSeg { a: ta, b: tb, .. }, Pf::Ln(aa, ab)) => {
            let ([ax, ay], [bx, by], [cx, cy], [dx, dy]) = (*ta, *tb, aa, ab);
            let (tx, ty, ex, ey) = (bx - ax, by - ay, dx - cx, dy - cy);
            let (tl, al) = (tx.hypot(ty), ex.hypot(ey));
            if tl <= DEGEN || al <= DEGEN { return None; }
            let me = dist(mid(*ta, *tb), mid(aa, ab));
            (((tx * ex + ty * ey) / (tl * al)).abs() >= 0.999 && (tl - al).abs() <= tol && me <= tl.max(0.1) * 5.0).then_some((PositionMismatch { deviation_m: me }, me))
        }
        _ => None,
    }
}
fn fnum(n: usize) -> f64 { match u32::try_from(n) { Ok(v) => f64::from(v), Err(_) => f64::from(u32::MAX) } }
fn mark(f: &mut [bool], i: usize) { if let Some(s) = f.get_mut(i) { *s = true; } }

pub fn verify_lifted_solid_against_views(
    solids: &[AnalyticSolid], target_views: &[InputDrawingView], tol_m: f64,
) -> Result<LiftVerifyReport, StepError> {
    if !tol_m.is_finite() || tol_m < 0.0 { return Err(StepError::InvalidParameter { name: "tol_m", value: tol_m }); }
    check_views(target_views)?;
    let (mut matched_count, mut missing_count, mut extra_count, mut max_dev) = (0_usize, 0_usize, 0_usize, 0.0_f64);
    let mut mismatches = Vec::new();
    for v in target_views {
        let proj = project(solids, v.view, tol_m)?;
        let (mut tu, mut au) = (vec![false; v.features.len()], vec![false; proj.len()]);
        for (ti, t) in v.features.iter().enumerate() {
            if let Some((ai, e)) = proj.iter().enumerate().filter(|(i, _)| au.get(*i) == Some(&false))
                .filter_map(|(i, &a)| exact(t, a, tol_m).map(|e| (i, e))).min_by(|x, y| x.1.total_cmp(&y.1))
            { mark(&mut tu, ti); mark(&mut au, ai); matched_count += 1; max_dev = max_dev.max(e); }
        }
        for (ti, t) in v.features.iter().enumerate() {
            if tu.get(ti) != Some(&false) { continue; }
            let (lbl, loc) = meta(t);
            missing_count += 1;
            let kind = if let Some((ai, k, d)) = proj.iter().enumerate().filter(|(i, _)| au.get(*i) == Some(&false))
                .filter_map(|(i, &a)| near(t, a, tol_m).map(|(k, d)| (i, k, d))).min_by(|x, y| x.2.total_cmp(&y.2))
            { mark(&mut au, ai); max_dev = max_dev.max(d); k } else { MissingIn3D };
            mismatches.push(ProjectionMismatch { view: v.view, kind, feature_label: lbl.to_owned(), location_2d: loc });
        }
        for (ai, &a) in proj.iter().enumerate().filter(|(i, _)| au.get(*i) == Some(&false)) {
            let (tag, loc) = match a { Pf::Ci(c, _) => ("circle", c), Pf::Ar(x) => ("arc", x.c), Pf::Ln(p, q) => ("line", mid(p, q)) };
            extra_count += 1;
            mismatches.push(ProjectionMismatch { view: v.view, kind: ExtraIn3D, feature_label: format!("{tag}_{ai}"), location_2d: loc });
        }
    }
    let tot = matched_count + missing_count + extra_count;
    let match_score_pct = if tot == 0 { 100.0 } else { 100.0 * fnum(matched_count) / fnum(tot) };
    let ambiguities = detect_drawing_ambiguities(target_views);
    let verified = mismatches.is_empty();
    Ok(LiftVerifyReport { matched_count, missing_count, extra_count, max_deviation_m: max_dev, match_score_pct, mismatches, ambiguities, verified })
}

fn noted(views: &[InputDrawingView], kws: &[&str]) -> bool {
    views.iter().flat_map(|v| &v.notes).any(|n| { let l = n.to_ascii_lowercase(); kws.iter().any(|k| l.contains(k)) })
}
fn perp_depth(src: OrthoViewId, c: [f64; 2], r: f64, views: &[InputDrawingView]) -> bool {
    let ([cx, cy], (sn, su, sv)) = (c, src.basis());
    let cw = su.scale(cx) + sv.scale(cy);
    views.iter().any(|pv| {
        let (pn, pu, pva) = pv.view.basis();
        if pv.view == src || sn.dot(pn).abs() > 0.1 { return false; }
        let sh = if su.dot(pu).abs() > 0.9 || sv.dot(pu).abs() > 0.9 { Some((true, pu.dot(cw))) }
            else if su.dot(pva).abs() > 0.9 || sv.dot(pva).abs() > 0.9 { Some((false, pva.dot(cw))) } else { None };
        let Some((on_u, coord)) = sh else { return false };
        let (mut lo, mut hi) = (false, false);
        for f in &pv.features {
            if let LineSeg { a, b, hidden, .. } = f && (*hidden || pv.view == OrthoViewId::Section) {
                let ([ax, ay], [bx, by]) = (*a, *b);
                let (sa, sb, da, db) = if on_u { (ax, bx, ay, by) } else { (ay, by, ax, bx) };
                if (sa - sb).abs() <= DEPTH_TOL && (da - db).abs() > CORNER_TOL {
                    let sm = 0.5 * (sa + sb);
                    lo |= (sm - (coord - r)).abs() <= DEPTH_TOL;
                    hi |= (sm - (coord + r)).abs() <= DEPTH_TOL;
                }
            }
        }
        lo && hi
    })
}
fn corners(view: &InputDrawingView, out: &mut Vec<AmbiguityQuestion>) {
    let segs: Vec<_> = view.features.iter().filter_map(|f| match f {
        LineSeg { a, b, hidden: false, label } if dist(*a, *b) > 1e-9 => Some((*a, *b, label.as_str())),
        _ => None,
    }).collect();
    let mut seen: Vec<[f64; 2]> = Vec::new();
    for (i, &(a1, b1, l1)) in segs.iter().enumerate() { for &(a2, b2, l2) in segs.iter().skip(i + 1) {
        let Some((v, q1, _, q2)) = [(a1, b1, a2, b2), (a1, b1, b2, a2), (b1, a1, a2, b2), (b1, a1, b2, a2)].into_iter().find(|&(p1, _, p2, _)| dist(p1, p2) <= CORNER_TOL) else { continue };
        let ([vx, vy], [x1, y1], [x2, y2]) = (v, q1, q2);
        let (dx1, dy1, dx2, dy2) = (x1 - vx, y1 - vy, x2 - vx, y2 - vy);
        let (n1, n2) = (dx1.hypot(dy1), dx2.hypot(dy2));
        let fil = view.features.iter().any(|f| matches!(f, Arc { center, radius, start_rad, sweep_rad, .. } if dist(v, apt(*center, *radius, *start_rad)) <= CORNER_TOL || dist(v, apt(*center, *radius, *start_rad + *sweep_rad)) <= CORNER_TOL));
        if n1 <= 1e-9 || n2 <= 1e-9 || ((dx1 * dx2 + dy1 * dy2) / (n1 * n2)).abs() >= 0.99 || fil || seen.iter().any(|&p| dist(p, v) <= CORNER_TOL) { continue; }
        seen.push(v);
        let lbl = match (l1.is_empty(), l2.is_empty()) { (false, false) => format!("{l1}_{l2}"), (false, true) => l1.to_owned(), (true, false) => l2.to_owned(), _ => "corner".to_owned() };
        out.push(AmbiguityQuestion { question: format!("Unspecified edge break on '{lbl}': keep sharp, chamfer (e.g. 1x45 deg), or fillet?"), feature_label: lbl, view: view.view, candidates: vec!["sharp".to_owned(), "chamfer".to_owned(), "fillet".to_owned()] });
    } }
}

#[must_use]
pub fn detect_drawing_ambiguities(views: &[InputDrawingView]) -> Vec<AmbiguityQuestion> {
    let (mut qs, h_ok, t_ok, e_ok) = (Vec::new(), noted(views, &["thru", "through", "depth", "blind", "boss"]), noted(views, &["thick", "thickness", "extrud", "extrusion", "depth", "height", "face", "thk"]), noted(views, &["fillet", "chamfer", "sharp", "break", "deburr"]));
    if views.iter().map(|v| v.view).collect::<BTreeSet<_>>().len() == 1 && !t_ok && let Some(f) = views.first() {
        qs.push(AmbiguityQuestion { feature_label: "part_thickness".to_owned(), view: f.view, question: "Part thickness / extrusion depth is unspecified across the provided single view; specify depth in mm.".to_owned(), candidates: vec!["specify_thickness_mm".to_owned()] });
    }
    if !h_ok { for v in views { for f in &v.features { if let Circle { center, radius, label, .. } = f && !perp_depth(v.view, *center, *radius, views) {
        let mm = *radius * 2000.0;
        let d = if (mm - mm.round()).abs() <= 1e-6 { format!("{:.0}", mm.round()) } else { format!("{mm:.2}") };
        qs.push(AmbiguityQuestion { feature_label: label.clone(), view: v.view, question: format!("Is feature '{label}' (Ø{d} mm) a through hole, blind hole (specify depth), or raised boss?"), candidates: vec!["through_hole".to_owned(), "blind_hole".to_owned(), "raised_boss".to_owned()] });
    } } } }
    if !e_ok { for v in views { corners(v, &mut qs); } }
    qs
}
