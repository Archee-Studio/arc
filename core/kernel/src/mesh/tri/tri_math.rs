use crate::geom::Vec3;

const EPS: f64 = 1e-12;
const PLANE_EPS: f64 = 1e-11;

pub fn ray_triangle(origin: Vec3, dir: Vec3, tri: [Vec3; 3], max_t: f64) -> Option<f64> {
    let [v0, v1, v2] = tri;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    let scale = e1.norm() * e2.norm() * dir.norm();
    if !scale.is_finite() || scale == 0.0 || det.abs() <= EPS * scale {
        return None;
    }
    let inv_det = 1.0 / det;
    let tvec = origin - v0;
    let u = tvec.dot(p) * inv_det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tvec.cross(e1);
    let v = dir.dot(q) * inv_det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv_det;
    if t >= 0.0 && t <= max_t {
        Some(t)
    } else {
        None
    }
}

pub(crate) fn closest_point_on_triangle(p: Vec3, tri: [Vec3; 3]) -> Vec3 {
    let [a, b, c] = tri;
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denom = d1 - d3;
        let v = if denom.abs() > EPS { d1 / denom } else { 0.0 };
        return a + ab.scale(v);
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denom = d2 - d6;
        let w = if denom.abs() > EPS { d2 / denom } else { 0.0 };
        return a + ac.scale(w);
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        let w = if denom.abs() > EPS { (d4 - d3) / denom } else { 0.0 };
        return b + (c - b).scale(w);
    }

    let denom_sum = va + vb + vc;
    if denom_sum.abs() <= EPS {
        return a;
    }
    let denom = 1.0 / denom_sum;
    let v = vb * denom;
    let w = vc * denom;
    a + ab.scale(v) + ac.scale(w)
}

pub(crate) fn triangle_normal_raw(tri: [Vec3; 3]) -> Vec3 {
    (tri[1] - tri[0]).cross(tri[2] - tri[0])
}

pub fn triangle_unit_normal(tri: [Vec3; 3]) -> Option<Vec3> {
    let e1 = tri[1] - tri[0];
    let e2 = tri[2] - tri[0];
    let n = e1.cross(e2);
    let len = n.norm();
    let scale = e1.norm() * e2.norm();
    if !scale.is_finite() || scale == 0.0 || !len.is_finite() || len <= EPS * scale {
        return None;
    }
    Some(n.scale(1.0 / len))
}

pub fn triangle_area(tri: [Vec3; 3]) -> f64 {
    0.5 * triangle_normal_raw(tri).norm()
}

pub fn triangle_centroid(tri: [Vec3; 3]) -> Vec3 {
    (tri[0] + tri[1] + tri[2]).scale(1.0 / 3.0)
}

pub(crate) fn point_in_triangle_3d(p: Vec3, tri: [Vec3; 3], tol: f64) -> bool {
    let [a, b, c] = tri;
    let Some(n) = triangle_unit_normal(tri) else {
        return false;
    };
    if (p - a).dot(n).abs() > tol {
        return false;
    }
    let c0 = (b - a).cross(p - a).dot(n);
    let c1 = (c - b).cross(p - b).dot(n);
    let c2 = (a - c).cross(p - c).dot(n);
    let scale = (b - a).norm().max((c - b).norm()).max((a - c).norm()).max(1e-12);
    let edge_tol = tol * scale;
    (c0 >= -edge_tol && c1 >= -edge_tol && c2 >= -edge_tol)
        || (c0 <= edge_tol && c1 <= edge_tol && c2 <= edge_tol)
}

fn orient_2d(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}

fn segments_overlap_2d(
    a: (f64, f64),
    b: (f64, f64),
    c: (f64, f64),
    d: (f64, f64),
    tol: f64,
) -> bool {
    let o1 = orient_2d(a.0, a.1, b.0, b.1, c.0, c.1);
    let o2 = orient_2d(a.0, a.1, b.0, b.1, d.0, d.1);
    let o3 = orient_2d(c.0, c.1, d.0, d.1, a.0, a.1);
    let o4 = orient_2d(c.0, c.1, d.0, d.1, b.0, b.1);
    ((o1 > tol && o2 < -tol) || (o1 < -tol && o2 > tol))
        && ((o3 > tol && o4 < -tol) || (o3 < -tol && o4 > tol))
}

fn point_in_tri_2d(p: (f64, f64), t: [(f64, f64); 3], tol: f64) -> bool {
    let o0 = orient_2d(t[0].0, t[0].1, t[1].0, t[1].1, p.0, p.1);
    let o1 = orient_2d(t[1].0, t[1].1, t[2].0, t[2].1, p.0, p.1);
    let o2 = orient_2d(t[2].0, t[2].1, t[0].0, t[0].1, p.0, p.1);
    (o0 >= -tol && o1 >= -tol && o2 >= -tol) || (o0 <= tol && o1 <= tol && o2 <= tol)
}

pub(crate) fn coplanar_triangles_overlap(
    t1: [Vec3; 3],
    t2: [Vec3; 3],
    normal: Vec3,
    tol: f64,
) -> bool {
    let Ok((u, v)) = Vec3::orthonormal_basis(normal) else {
        return false;
    };
    let origin = t1[0];
    let p1 = [
        ((t1[0] - origin).dot(u), (t1[0] - origin).dot(v)),
        ((t1[1] - origin).dot(u), (t1[1] - origin).dot(v)),
        ((t1[2] - origin).dot(u), (t1[2] - origin).dot(v)),
    ];
    let p2 = [
        ((t2[0] - origin).dot(u), (t2[0] - origin).dot(v)),
        ((t2[1] - origin).dot(u), (t2[1] - origin).dot(v)),
        ((t2[2] - origin).dot(u), (t2[2] - origin).dot(v)),
    ];
    let c1 = ((p1[0].0 + p1[1].0 + p1[2].0) / 3.0, (p1[0].1 + p1[1].1 + p1[2].1) / 3.0);
    let c2 = ((p2[0].0 + p2[1].0 + p2[2].0) / 3.0, (p2[0].1 + p2[1].1 + p2[2].1) / 3.0);
    if point_in_tri_2d(c1, p2, tol) || point_in_tri_2d(c2, p1, tol) {
        return true;
    }
    let edges_1 = [(p1[0], p1[1]), (p1[1], p1[2]), (p1[2], p1[0])];
    let edges_2 = [(p2[0], p2[1]), (p2[1], p2[2]), (p2[2], p2[0])];
    for (a, b) in edges_1 {
        if point_in_tri_2d(((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5), p2, -tol) {
            return true;
        }
        for (c, d) in edges_2 {
            if segments_overlap_2d(a, b, c, d, tol) {
                return true;
            }
        }
    }
    for (c, d) in edges_2 {
        if point_in_tri_2d(((c.0 + d.0) * 0.5, (c.1 + d.1) * 0.5), p1, -tol) {
            return true;
        }
    }
    false
}

fn plane_segment(tri: [Vec3; 3], dists: [f64; 3], tol: f64) -> Option<(Vec3, Vec3)> {
    let mut pts: Vec<Vec3> = Vec::with_capacity(4);
    for (pi, pj, di, dj) in [
        (tri[0], tri[1], dists[0], dists[1]),
        (tri[1], tri[2], dists[1], dists[2]),
        (tri[2], tri[0], dists[2], dists[0]),
    ] {
        if di.abs() <= tol {
            pts.push(pi);
        }
        if (di > tol && dj < -tol) || (di < -tol && dj > tol) {
            let denom = di - dj;
            if denom.abs() > EPS {
                let t = di / denom;
                pts.push(pi + (pj - pi).scale(t));
            }
        }
    }
    let first = *pts.first()?;
    let mut best_a = first;
    let mut best_b = first;
    let mut best_d = -1.0_f64;
    for (i, &pa) in pts.iter().enumerate() {
        for &pb in pts.iter().skip(i) {
            let d = pa.distance_sq(pb);
            if d > best_d {
                best_d = d;
                best_a = pa;
                best_b = pb;
            }
        }
    }
    Some((best_a, best_b))
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum TriTriHit {
    Segment(Vec3, Vec3),
    Coplanar,
}

pub(crate) fn moller_tri_tri(t1: [Vec3; 3], t2: [Vec3; 3], tol: f64) -> Option<TriTriHit> {
    let n1 = triangle_unit_normal(t1)?;
    let n2 = triangle_unit_normal(t2)?;
    let db = [
        n1.dot(t2[0] - t1[0]),
        n1.dot(t2[1] - t1[0]),
        n1.dot(t2[2] - t1[0]),
    ];
    if (db[0] > tol && db[1] > tol && db[2] > tol)
        || (db[0] < -tol && db[1] < -tol && db[2] < -tol)
    {
        return None;
    }
    let da = [
        n2.dot(t1[0] - t2[0]),
        n2.dot(t1[1] - t2[0]),
        n2.dot(t1[2] - t2[0]),
    ];
    if (da[0] > tol && da[1] > tol && da[2] > tol)
        || (da[0] < -tol && da[1] < -tol && da[2] < -tol)
    {
        return None;
    }
    let line_dir = n1.cross(n2);
    if line_dir.norm_sq() <= PLANE_EPS {
        if da[0].abs() <= tol && coplanar_triangles_overlap(t1, t2, n1, tol) {
            return Some(TriTriHit::Coplanar);
        }
        return None;
    }
    let d = line_dir.try_normalize().ok()?;
    let (a0, a1) = plane_segment(t1, da, tol)?;
    let (b0, b1) = plane_segment(t2, db, tol)?;
    let (sa0, pa0, sa1, pa1) = {
        let s0 = a0.dot(d);
        let s1 = a1.dot(d);
        if s0 <= s1 { (s0, a0, s1, a1) } else { (s1, a1, s0, a0) }
    };
    let (sb0, pb0, sb1, pb1) = {
        let s0 = b0.dot(d);
        let s1 = b1.dot(d);
        if s0 <= s1 { (s0, b0, s1, b1) } else { (s1, b1, s0, b0) }
    };
    let (lo, p_lo) = if sa0 >= sb0 { (sa0, pa0) } else { (sb0, pb0) };
    let (hi, p_hi) = if sa1 <= sb1 { (sa1, pa1) } else { (sb1, pb1) };
    if hi < lo - tol {
        return None;
    }
    Some(TriTriHit::Segment(p_lo, p_hi))
}

pub(crate) fn triangles_intersect(t1: [Vec3; 3], t2: [Vec3; 3]) -> bool {
    let edges_1 = [(t1[0], t1[1]), (t1[1], t1[2]), (t1[2], t1[0])];
    let edges_2 = [(t2[0], t2[1]), (t2[1], t2[2]), (t2[2], t2[0])];
    for (a, b) in edges_1 {
        let d = b - a;
        if d.norm_sq() > 0.0 && ray_triangle(a, d, t2, 1.0).is_some() {
            return true;
        }
    }
    for (a, b) in edges_2 {
        let d = b - a;
        if d.norm_sq() > 0.0 && ray_triangle(a, d, t1, 1.0).is_some() {
            return true;
        }
    }
    false
}

pub(crate) fn triangle_aabb_of(tri: [Vec3; 3]) -> (Vec3, Vec3) {
    let min = tri[0].min_components(tri[1]).min_components(tri[2]);
    let max = tri[0].max_components(tri[1]).max_components(tri[2]);
    (min, max)
}

pub(crate) fn aabb_pair_overlap(a: (Vec3, Vec3), b: (Vec3, Vec3), pad: f64) -> bool {
    a.0.x <= b.1.x + pad
        && a.1.x + pad >= b.0.x
        && a.0.y <= b.1.y + pad
        && a.1.y + pad >= b.0.y
        && a.0.z <= b.1.z + pad
        && a.1.z + pad >= b.0.z
}

pub(crate) fn solid_angle_triangle(p: Vec3, tri: [Vec3; 3]) -> f64 {
    let a = tri[0] - p;
    let b = tri[1] - p;
    let c = tri[2] - p;
    let la = a.norm();
    let lb = b.norm();
    let lc = c.norm();
    let num = a.dot(b.cross(c));
    let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
    2.0 * num.atan2(den)
}
