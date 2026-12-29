use std::f64::consts::PI;

use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::{evaluate_mesh_quality, Lbvh, MeshQualityPolicy, TriMesh};

use crate::mcad::error::{McadError, StepError};
use crate::mcad::num::{normalize_f64, parse_finite_f64};

const EPS: f64 = 1e-12;
const TIE: f64 = 1e-9;
const SEGS: u32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScanAxis { X, Y, Z }

impl ScanAxis {
    fn signed_dist(self, p: Vec3, c: f64) -> f64 {
        match self { Self::X => p.x - c, Self::Y => p.y - c, Self::Z => p.z - c }
    }
    fn proj(self, p: Vec3) -> [f64; 2] {
        match self { Self::X => [p.y, p.z], Self::Y => [p.x, p.z], Self::Z => [p.x, p.y] }
    }
    fn ax_rad(self, p: Vec3, c: Vec3) -> (f64, f64) {
        let d = p - c;
        match self { Self::X => (d.x.abs(), d.y.hypot(d.z)), Self::Y => (d.y.abs(), d.x.hypot(d.z)), Self::Z => (d.z.abs(), d.x.hypot(d.y)) }
    }
    fn extent(self, e: Vec3) -> f64 {
        match self { Self::X => e.x, Self::Y => e.y, Self::Z => e.z }
    }
    fn view(self) -> &'static str {
        match self { Self::X => "left", Self::Y => "front", Self::Z => "top" }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliceSegment2 { pub a: [f64; 2], pub b: [f64; 2] }

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScanDeviationReport {
    pub sample_count: usize,
    pub max_abs_mm: f64,
    pub rms_mm: f64,
    pub mean_mm: f64,
    pub p95_mm: f64,
    pub tolerance_mm: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FittedPrimitive {
    Box { center: Vec3, length: f64, width: f64, height: f64, rms_err: f64 },
    Cylinder { axis: ScanAxis, center: Vec3, diameter: f64, length: f64, rms_err: f64 },
    Sphere { center: Vec3, diameter: f64, rms_err: f64 },
}

impl FittedPrimitive {
    fn rms_err(self) -> f64 {
        match self { Self::Box { rms_err, .. } | Self::Cylinder { rms_err, .. } | Self::Sphere { rms_err, .. } => rms_err }
    }
}

fn to_f64(n: usize, context: &'static str) -> Result<f64, StepError> {
    u32::try_from(n).ok().map(f64::from).ok_or(StepError::IntegerOverflow { context })
}

fn rms(sq: f64, len: usize, ctx: &'static str) -> Result<f64, StepError> {
    normalize_f64((sq / to_f64(len, ctx)?).sqrt(), ctx)
}

fn push_uniq(pts: &mut Vec<[f64; 2]>, p: [f64; 2]) {
    let [x, y] = p;
    if x.is_finite() && y.is_finite() && !pts.iter().any(|&[qx, qy]| (x - qx).hypot(y - qy) <= EPS) { pts.push(p); }
}

fn edge_hit(ax: ScanAxis, a: Vec3, da: f64, b: Vec3, db: f64, out: &mut Vec<[f64; 2]>) {
    let (ao, bo) = (da.abs() <= EPS, db.abs() <= EPS);
    if ao { push_uniq(out, ax.proj(a)); }
    if bo { push_uniq(out, ax.proj(b)); }
    if !ao && !bo && (da < 0.0) != (db < 0.0) && (da - db).abs() > EPS {
        push_uniq(out, ax.proj(a + (b - a).scale((da / (da - db)).clamp(0.0, 1.0))));
    }
}

#[must_use]
pub fn probe_planar_slice(mesh: &TriMesh, axis: ScanAxis, coord: f64) -> Vec<SliceSegment2> {
    if !coord.is_finite() { return Vec::new(); }
    let (mut segs, mut hits) = (Vec::new(), Vec::with_capacity(3));
    for ti in 0..mesh.indices.len() {
        let Ok(([v0, v1, v2], _)) = mesh.triangle(ti) else { continue };
        if !v0.is_finite() || !v1.is_finite() || !v2.is_finite() { continue }
        let (d0, d1, d2) = (axis.signed_dist(v0, coord), axis.signed_dist(v1, coord), axis.signed_dist(v2, coord));
        if d0.abs() <= EPS && d1.abs() <= EPS && d2.abs() <= EPS { continue }
        hits.clear();
        edge_hit(axis, v0, d0, v1, d1, &mut hits);
        edge_hit(axis, v1, d1, v2, d2, &mut hits);
        edge_hit(axis, v2, d2, v0, d0, &mut hits);
        if hits.len() == 2 && let (Some(&a), Some(&b)) = (hits.first(), hits.get(1)) {
            let ([ax, ay], [bx, by]) = (a, b);
            if (ax - bx).hypot(ay - by) > EPS { segs.push(SliceSegment2 { a, b }); }
        }
    }
    segs
}

pub fn compute_scan_deviation(
    scan_points: &[Vec3], reference: &TriMesh, tolerance_mm: f64,
) -> Result<ScanDeviationReport, McadError> {
    if !tolerance_mm.is_finite() || tolerance_mm < 0.0 {
        return Err(StepError::InvalidParameter { name: "tolerance_mm", value: tolerance_mm }.into());
    }
    if scan_points.is_empty() || reference.triangle_count() == 0 {
        return Err(StepError::EmptyGeometry.into());
    }
    reference.validate_buffers().map_err(StepError::from)?;
    let bvh = Lbvh::from_mesh(reference).map_err(StepError::from)?;
    let (mut dists, mut max_abs_mm, mut sum, mut sq) = (Vec::with_capacity(scan_points.len()), 0.0_f64, 0.0_f64, 0.0_f64);
    for &pt in scan_points {
        if !pt.is_finite() { return Err(StepError::NonFiniteValue { context: "scan.point" }.into()); }
        let d = normalize_f64(bvh.min_distance_to_point(reference, pt).map_err(StepError::from)?.distance.abs(), "scan.dev")?;
        max_abs_mm = max_abs_mm.max(d);
        sum += d;
        sq += d * d;
        dists.push(d);
    }
    let n = to_f64(dists.len(), "scan.n")?;
    let (mean_mm, rms_mm) = (normalize_f64(sum / n, "scan.mean")?, rms(sq, dists.len(), "scan.rms")?);
    dists.sort_by(f64::total_cmp);
    let idx = (dists.len().saturating_mul(95).saturating_add(99) / 100).saturating_sub(1);
    let p95_mm = dists.get(idx).copied().ok_or(StepError::EmptyGeometry)?;
    Ok(ScanDeviationReport { sample_count: dists.len(), max_abs_mm, rms_mm, mean_mm, p95_mm, tolerance_mm, passed: max_abs_mm <= tolerance_mm })
}

fn fit_box(samples: &[Vec3], c: Vec3, e: Vec3) -> Result<FittedPrimitive, StepError> {
    let h = e.scale(0.5);
    let sq: f64 = samples.iter().map(|&p| {
        let (qx, qy, qz) = ((p.x - c.x).abs() - h.x, (p.y - c.y).abs() - h.y, (p.z - c.z).abs() - h.z);
        let d = Vec3::new(qx.max(0.0), qy.max(0.0), qz.max(0.0)).norm() + qx.max(qy).max(qz).min(0.0);
        d * d
    }).sum();
    Ok(FittedPrimitive::Box { center: c, length: e.x, width: e.y, height: e.z, rms_err: rms(sq, samples.len(), "scan.box")? })
}

fn fit_cyl(axis: ScanAxis, vs: &[Vec3], samples: &[Vec3], c: Vec3, e: Vec3) -> Result<FittedPrimitive, StepError> {
    let (len, half) = (axis.extent(e), axis.extent(e) * 0.5);
    let thr = vs.iter().fold(0.0_f64, |m, &p| m.max(axis.ax_rad(p, c).1)) * 0.25;
    let (mut rs, mut rc) = (0.0_f64, 0_usize);
    for &p in vs { let r = axis.ax_rad(p, c).1; if r > thr { rs += r; rc = rc.saturating_add(1); } }
    let rad = if rc > 0 { rs / to_f64(rc, "scan.cyl.v")? } else { 0.0 };
    let sq: f64 = samples.iter().map(|&p| {
        let (a, r) = axis.ax_rad(p, c);
        let (qr, qz) = (r - rad, a - half);
        let d = qr.max(0.0).hypot(qz.max(0.0)) + qr.max(qz).min(0.0);
        d * d
    }).sum();
    Ok(FittedPrimitive::Cylinder { axis, center: c, diameter: rad * 2.0, length: len, rms_err: rms(sq, samples.len(), "scan.cyl")? })
}

fn fit_sph(vs: &[Vec3], samples: &[Vec3], c: Vec3) -> Result<FittedPrimitive, StepError> {
    let rad = vs.iter().map(|&p| p.distance(c)).sum::<f64>() / to_f64(vs.len(), "scan.sph.v")?;
    let sq: f64 = samples.iter().map(|&p| { let d = p.distance(c) - rad; d * d }).sum();
    Ok(FittedPrimitive::Sphere { center: c, diameter: rad * 2.0, rms_err: rms(sq, samples.len(), "scan.sph")? })
}

pub fn fit_best_primitive(mesh: &TriMesh) -> Result<FittedPrimitive, McadError> {
    mesh.validate_buffers().map_err(StepError::from)?;
    if mesh.vertex_count() == 0 { return Err(StepError::EmptyGeometry.into()); }
    if mesh.triangle_count() > 0 {
        let pol = MeshQualityPolicy { require_watertight: false, max_aspect_ratio: f64::INFINITY, min_angle_deg: 0.0, min_triangle_area: 0.0 };
        let q = evaluate_mesh_quality(mesh, &pol);
        if q.triangle_count == 0 || q.degenerate_triangles == q.triangle_count { return Err(StepError::EmptyGeometry.into()); }
    }
    let mut vs = Vec::with_capacity(mesh.vertex_count());
    for ((&x, &y), &z) in mesh.xs.iter().zip(mesh.ys.iter()).zip(mesh.zs.iter()) {
        vs.push(Vec3::new(normalize_f64(x, "scan.x")?, normalize_f64(y, "scan.y")?, normalize_f64(z, "scan.z")?));
    }
    let aabb = Aabb3::from_points(&vs).map_err(StepError::from)?;
    let (c, e) = (aabb.center(), aabb.extents());
    let mut smp = Vec::with_capacity(vs.len().saturating_add(mesh.triangle_count()));
    smp.extend_from_slice(&vs);
    for ti in 0..mesh.indices.len() {
        if let Ok(([a, b, d], _)) = mesh.triangle(ti) && a.is_finite() && b.is_finite() && d.is_finite() {
            smp.push((a + b + d).scale(1.0 / 3.0));
        }
    }
    let mut best = fit_box(&smp, c, e)?;
    for cand in [fit_cyl(ScanAxis::X, &vs, &smp, c, e)?, fit_cyl(ScanAxis::Y, &vs, &smp, c, e)?, fit_cyl(ScanAxis::Z, &vs, &smp, c, e)?, fit_sph(&vs, &smp, c)?] {
        if cand.rms_err() + TIE < best.rms_err() { best = cand; }
    }
    Ok(best)
}

fn sanitize(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' { out.push(ch); }
        else if !out.is_empty() && !out.ends_with('_') { out.push('_'); }
    }
    let t = out.trim_matches('_');
    if t.is_empty() { "ScannedPart".to_owned() } else if t.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("Part_{t}") } else { t.to_owned() }
}

fn fmt_mm(v: f64, pos: bool) -> String {
    let val = if !v.is_finite() || (pos && v <= 0.0) { if pos { 0.001 } else { 0.0 } } else { v };
    let mut s = format!("{val:.4}");
    if s.contains('.') { while s.ends_with('0') { let _ = s.pop(); } if s.ends_with('.') { let _ = s.pop(); } }
    if s == "-0" || s.is_empty() || (pos && s == "0") { if pos { "0.001" } else { "0" }.to_owned() } else { s }
}

#[must_use]
pub fn lift_primitive_to_arcl(part_name: &str, prim: &FittedPrimitive) -> String {
    let id = sanitize(part_name);
    let (imp, body) = match *prim {
        FittedPrimitive::Box { length, width, height, .. } => ("block", format!("block(length: {} mm, width: {} mm, height: {} mm)", fmt_mm(length, true), fmt_mm(width, true), fmt_mm(height, true))),
        FittedPrimitive::Cylinder { axis, diameter, length, .. } => ("cylinder", format!("cylinder(view: \"{}\", d: {} mm, length: {} mm)", axis.view(), fmt_mm(diameter, true), fmt_mm(length, true))),
        FittedPrimitive::Sphere { diameter, .. } => {
            let r = if diameter.is_finite() && diameter > 0.0 { diameter * 0.5 } else { 0.001 };
            let pts: Vec<String> = (0..=SEGS).map(|k| {
                let t = PI * f64::from(k) / f64::from(SEGS);
                format!("[{} mm, {} mm]", fmt_mm(-r * t.cos(), false), fmt_mm((r * t.sin()).max(0.0), false))
            }).collect();
            ("revolve", format!("revolve(outline: [{}])", pts.join(", ")))
        }
    };
    format!("arcl 0.1.0\n\nuse std.mcad.shape.{{{imp}}}\n\npub part {id}() {{\n    body = {body}\n}}\n")
}

pub fn parse_xyz_point_cloud(text: &str) -> Result<Vec<Vec3>, McadError> {
    let mut pts = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue }
        let c: Vec<&str> = line.split(|ch: char| ch == ',' || ch.is_ascii_whitespace()).filter(|t| !t.is_empty()).collect();
        let (Some(&x), Some(&y), Some(&z)) = (c.first(), c.get(1), c.get(2)) else {
            return Err(StepError::MalformedXyz { line: idx.saturating_add(1), reason: format!("need 3 coords, got {}", c.len()) }.into());
        };
        pts.push(Vec3::new(parse_finite_f64(x, "scan.x")?, parse_finite_f64(y, "scan.y")?, parse_finite_f64(z, "scan.z")?));
    }
    if pts.is_empty() { return Err(StepError::EmptyGeometry.into()); }
    Ok(pts)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;
    use arc_kernel::geom::{TopoId, Vec3};
    use arc_kernel::mesh::TriMesh;
    use super::{compute_scan_deviation, fit_best_primitive, lift_primitive_to_arcl, parse_xyz_point_cloud, probe_planar_slice, FittedPrimitive, ScanAxis};
    use crate::mcad::error::StepError;

    fn cube() -> Result<TriMesh, StepError> {
        let (mut m, tag) = (TriMesh::default(), TopoId::derive("test.scan", "face", "cube")?);
        for v in [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]] {
            let [x, y, z] = v; let _ = m.push_vertex(Vec3::new(x, y, z))?;
        }
        for t in [[0_u32, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [3, 7, 6], [3, 6, 2], [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5]] {
            m.push_triangle(t, tag)?;
        }
        Ok(m)
    }

    fn cyl(r: f64, h: f64, segs: u32) -> Result<TriMesh, StepError> {
        let (mut m, hh, tag) = (TriMesh::default(), h * 0.5, TopoId::derive("test.scan", "face", "cyl")?);
        for i in 0..segs {
            let (s, c) = (TAU * f64::from(i) / f64::from(segs)).sin_cos();
            let _ = m.push_vertex(Vec3::new(r * c, r * s, -hh))?;
            let _ = m.push_vertex(Vec3::new(r * c, r * s, hh))?;
        }
        let (bc, tc) = (m.push_vertex(Vec3::new(0., 0., -hh))?, m.push_vertex(Vec3::new(0., 0., hh))?);
        for i in 0..segs {
            let (b0, t0, b1, t1) = (i * 2, i * 2 + 1, ((i + 1) % segs) * 2, ((i + 1) % segs) * 2 + 1);
            for t in [[b0, b1, t1], [b0, t1, t0], [bc, b1, b0], [tc, t0, t1]] { m.push_triangle(t, tag)?; }
        }
        Ok(m)
    }

    #[test]
    fn cube_fit_slice_and_deviation() {
        let m = cube(); assert!(m.is_ok(), "{m:?}"); let Ok(m) = m else { return };
        let f = fit_best_primitive(&m); assert!(matches!(f, Ok(FittedPrimitive::Box { .. })), "{f:?}");
        if let Ok(p @ FittedPrimitive::Box { center, length, width, height, rms_err }) = f {
            assert!((center.x - 0.5).abs() < 1e-9 && (center.y - 0.5).abs() < 1e-9 && (center.z - 0.5).abs() < 1e-9);
            assert!((length - 1.).abs() < 1e-9 && (width - 1.).abs() < 1e-9 && (height - 1.).abs() < 1e-9 && rms_err < 1e-9);
            assert!(lift_primitive_to_arcl("unit cube", &p).contains("block(length: 1 mm, width: 1 mm, height: 1 mm)"));
        }
        assert!(probe_planar_slice(&m, ScanAxis::Z, 0.5).len() >= 4);
        let ok = compute_scan_deviation(&[Vec3::new(0.5, 0.5, 0.), Vec3::new(0.25, 0.75, 1.), Vec3::new(0., 0.5, 0.5), Vec3::new(1., 0.2, 0.8)], &m, 0.05);
        assert!(ok.is_ok(), "{ok:?}");
        if let Ok(r) = ok { assert!(r.passed && r.sample_count == 4 && r.max_abs_mm < 1e-9 && r.rms_mm < 1e-9 && r.p95_mm < 1e-9); }
        let bad = compute_scan_deviation(&[Vec3::new(0.5, 0.5, 0.), Vec3::new(0.5, 0.5, 3.)], &m, 0.5);
        assert!(bad.is_ok(), "{bad:?}");
        if let Ok(r) = bad { assert!(!r.passed && (r.max_abs_mm - 2.).abs() < 1e-9); }
    }

    #[test]
    fn cylinder_fit_and_arcl_lift() {
        let m = cyl(10., 40., 24); assert!(m.is_ok(), "{m:?}"); let Ok(m) = m else { return };
        let f = fit_best_primitive(&m); assert!(matches!(f, Ok(FittedPrimitive::Cylinder { axis: ScanAxis::Z, .. })), "{f:?}");
        if let Ok(p @ FittedPrimitive::Cylinder { diameter, length, rms_err, .. }) = f {
            assert!((diameter - 20.).abs() < 1e-6 && (length - 40.).abs() < 1e-6 && rms_err < 0.25);
            let s = lift_primitive_to_arcl("pin shaft", &p);
            assert!(s.starts_with("arcl 0.1.0\n") && s.contains("cylinder(view: \"top\", d: 20 mm, length: 40 mm)"));
        }
    }

    #[test]
    fn parse_xyz_and_sphere_lift() {
        let ok = parse_xyz_point_cloud("# hdr\n1.0 2.0 3.0\n4.5, 5.5, 6.5\n");
        assert!(ok.is_ok(), "{ok:?}");
        if let Ok(pts) = ok { assert_eq!(pts, vec![Vec3::new(1., 2., 3.), Vec3::new(4.5, 5.5, 6.5)]); }
        assert!(parse_xyz_point_cloud("1.0 NaN 3.0\n").is_err() && parse_xyz_point_cloud("1.0 2.0\n").is_err() && parse_xyz_point_cloud(" \n# e\n").is_err());
        let s = lift_primitive_to_arcl("ball", &FittedPrimitive::Sphere { center: Vec3::ZERO, diameter: 20., rms_err: 0. });
        assert!(s.contains("use std.mcad.shape.{revolve}") && s.contains("[-10 mm, 0 mm]"));
    }
}
