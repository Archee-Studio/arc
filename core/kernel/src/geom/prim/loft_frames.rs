use crate::geom::error::GeomError;
use crate::geom::math::Vec3;
use crate::geom::profile::{polygon_signed_area, usize_to_f64};
use crate::geom::prim::solid_mesh::triangulate_polygon_with_holes;

const EPS: f64 = 1e-12;

pub(crate) struct BishopFrames {
    pub(crate) us: Vec<Vec3>,
    pub(crate) vs: Vec<Vec3>,
}

pub(crate) fn compute_bishop_frames(path: &[Vec3]) -> Result<BishopFrames, GeomError> {
    let n = path.len();
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            let a = path.first().copied().ok_or(GeomError::IndexOverflow)?;
            let b = path.get(1).copied().ok_or(GeomError::IndexOverflow)?;
            (b - a).try_normalize()?
        } else if i + 1 == n {
            let a = path.get(n - 2).copied().ok_or(GeomError::IndexOverflow)?;
            let b = path.get(n - 1).copied().ok_or(GeomError::IndexOverflow)?;
            (b - a).try_normalize()?
        } else {
            let p_prev = path.get(i - 1).copied().ok_or(GeomError::IndexOverflow)?;
            let p_curr = path.get(i).copied().ok_or(GeomError::IndexOverflow)?;
            let p_next = path.get(i + 1).copied().ok_or(GeomError::IndexOverflow)?;
            let d0 = (p_curr - p_prev).try_normalize()?;
            let d1 = (p_next - p_curr).try_normalize()?;
            let sum = d0 + d1;
            if sum.norm() > EPS { sum.try_normalize()? } else { d1 }
        };
        tangents.push(t);
    }

    let t0 = tangents.first().copied().ok_or(GeomError::IndexOverflow)?;
    let (u0, v0) = Vec3::orthonormal_basis(t0)?;
    let mut us = Vec::with_capacity(n);
    let mut vs = Vec::with_capacity(n);
    us.push(u0);
    vs.push(v0);

    for i in 0..(n - 1) {
        let p0 = path.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let p1 = path.get(i + 1).copied().ok_or(GeomError::IndexOverflow)?;
        let ti = tangents.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let t_next = tangents.get(i + 1).copied().ok_or(GeomError::IndexOverflow)?;
        let ui = us.get(i).copied().ok_or(GeomError::IndexOverflow)?;

        let v1 = p1 - p0;
        let c1 = v1.dot(v1);
        let r_l = ui - v1.scale(2.0 / c1 * v1.dot(ui));
        let t_l = ti - v1.scale(2.0 / c1 * v1.dot(ti));
        let v2 = t_next - t_l;
        let c2 = v2.dot(v2);
        let reflected = if c2 > 1e-24 {
            r_l - v2.scale(2.0 / c2 * v2.dot(r_l))
        } else {
            r_l
        };
        let u_next = (reflected - t_next.scale(reflected.dot(t_next))).try_normalize()?;
        let v_next = t_next.cross(u_next).try_normalize()?;
        us.push(u_next);
        vs.push(v_next);
    }

    Ok(BishopFrames { us, vs })
}

pub(crate) fn resample_closed_loop(pts: &[Vec3], count: usize) -> Result<Vec<Vec3>, GeomError> {
    let n = pts.len();
    let mut arc = Vec::with_capacity(n + 1);
    arc.push(0.0_f64);
    for i in 0..n {
        let a = pts.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let b = pts.get((i + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        let prev = arc.last().copied().ok_or(GeomError::IndexOverflow)?;
        arc.push(prev + a.distance(b));
    }
    let total = arc.last().copied().ok_or(GeomError::IndexOverflow)?;
    if total <= EPS {
        return Err(GeomError::DegenerateProfile);
    }

    let count_f = usize_to_f64(count)?;
    let mut out = Vec::with_capacity(count);
    let mut seg = 0_usize;
    for k in 0..count {
        let target = total * (usize_to_f64(k)? / count_f);
        while seg + 1 < n {
            let next_arc = arc.get(seg + 1).copied().ok_or(GeomError::IndexOverflow)?;
            if next_arc >= target {
                break;
            }
            seg += 1;
        }
        let s0 = arc.get(seg).copied().ok_or(GeomError::IndexOverflow)?;
        let s1 = arc.get(seg + 1).copied().ok_or(GeomError::IndexOverflow)?;
        let span = s1 - s0;
        let t = if span > EPS { ((target - s0) / span).clamp(0.0, 1.0) } else { 0.0 };
        let a = pts.get(seg).copied().ok_or(GeomError::IndexOverflow)?;
        let b = pts.get((seg + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        out.push(a.scale(1.0 - t) + b.scale(t));
    }
    Ok(out)
}

pub(crate) fn align_loop_to_reference(curr: &mut [Vec3], reference: &[Vec3]) {
    let m = curr.len();
    let mut best_shift = 0_usize;
    let mut best_rev = false;
    let mut best_cost = f64::INFINITY;
    for rev in [false, true] {
        for shift in 0..m {
            let mut cost = 0.0_f64;
            for j in 0..m {
                let idx = if rev { (m + shift - j) % m } else { (shift + j) % m };
                if let (Some(&a), Some(&b)) = (curr.get(idx), reference.get(j)) {
                    cost += a.distance_sq(b);
                }
            }
            if cost < best_cost {
                best_cost = cost;
                best_shift = shift;
                best_rev = rev;
            }
        }
    }
    let mut aligned = Vec::with_capacity(m);
    for j in 0..m {
        let idx = if best_rev { (m + best_shift - j) % m } else { (best_shift + j) % m };
        if let Some(&p) = curr.get(idx) {
            aligned.push(p);
        }
    }
    curr.clone_from_slice(&aligned);
}

pub(crate) fn compute_hermite_tangents(sections: &[Vec<Vec3>]) -> Result<Vec<Vec<Vec3>>, GeomError> {
    let n = sections.len();
    let m = sections.first().ok_or(GeomError::IndexOverflow)?.len();
    let mut out = Vec::with_capacity(n);
    for s in 0..n {
        let mut tangs = Vec::with_capacity(m);
        let (p0, p1, scale) = if s == 0 {
            (
                sections.first().ok_or(GeomError::IndexOverflow)?,
                sections.get(1).ok_or(GeomError::IndexOverflow)?,
                1.0,
            )
        } else if s + 1 == n {
            (
                sections.get(n - 2).ok_or(GeomError::IndexOverflow)?,
                sections.get(n - 1).ok_or(GeomError::IndexOverflow)?,
                1.0,
            )
        } else {
            (
                sections.get(s - 1).ok_or(GeomError::IndexOverflow)?,
                sections.get(s + 1).ok_or(GeomError::IndexOverflow)?,
                0.5,
            )
        };
        for j in 0..m {
            let a = p0.get(j).copied().ok_or(GeomError::IndexOverflow)?;
            let b = p1.get(j).copied().ok_or(GeomError::IndexOverflow)?;
            tangs.push((b - a).scale(scale));
        }
        out.push(tangs);
    }
    Ok(out)
}

pub(crate) fn triangulate_ring_3d(ring: &[Vec3]) -> Result<Vec<[usize; 3]>, GeomError> {
    let n = ring.len();
    let mut normal = Vec3::ZERO;
    let mut centroid = Vec3::ZERO;
    for i in 0..n {
        let a = ring.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let b = ring.get((i + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        centroid = centroid + a;
        normal = normal + Vec3::new(
            (a.y - b.y) * (a.z + b.z),
            (a.z - b.z) * (a.x + b.x),
            (a.x - b.x) * (a.y + b.y),
        );
    }
    let nf = usize_to_f64(n)?;
    centroid = centroid.scale(1.0 / nf);
    let unit_n = normal.try_normalize()?;
    let (u, v) = Vec3::orthonormal_basis(unit_n)?;
    let mut pts_2d: Vec<(f64, f64)> = Vec::with_capacity(n);
    for &p in ring {
        let d = p - centroid;
        pts_2d.push((d.dot(u), d.dot(v)));
    }
    if polygon_signed_area(&pts_2d) < 0.0 {
        let mut rev_2d = pts_2d;
        rev_2d.reverse();
        let tris = triangulate_polygon_with_holes(&rev_2d, &[])?;
        return Ok(tris
            .into_iter()
            .map(|[a, b, c]| [n - 1 - a, n - 1 - c, n - 1 - b])
            .collect());
    }
    triangulate_polygon_with_holes(&pts_2d, &[])
}
