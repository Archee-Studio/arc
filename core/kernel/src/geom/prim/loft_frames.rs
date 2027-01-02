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
    let reversed = polygon_signed_area(&pts_2d) < 0.0;
    let work: Vec<(f64, f64)> = if reversed {
        pts_2d.into_iter().rev().collect()
    } else {
        pts_2d
    };
    let mut reduced_pts: Vec<(f64, f64)> = Vec::with_capacity(n);
    let mut orig_idx: Vec<usize> = Vec::with_capacity(n);
    for i in 0..n {
        let prev = work.get((i + n - 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        let curr = work.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let next = work.get((i + 1) % n).copied().ok_or(GeomError::IndexOverflow)?;
        let dx1 = curr.0 - prev.0;
        let dy1 = curr.1 - prev.1;
        let dx2 = next.0 - curr.0;
        let dy2 = next.1 - curr.1;
        let cross = (dx1 * dy2 - dy1 * dx2).abs();
        let scale = dx1.hypot(dy1) * dx2.hypot(dy2);
        if scale > EPS && cross > 1e-10 * scale {
            reduced_pts.push(curr);
            orig_idx.push(i);
        }
    }
    let (use_pts, use_map): (&[(f64, f64)], Option<&[usize]>) = if reduced_pts.len() >= 3 {
        (&reduced_pts, Some(&orig_idx))
    } else {
        (&work, None)
    };
    let tris = triangulate_polygon_with_holes(use_pts, &[])?;
    let map_idx = |k: usize| -> Result<usize, GeomError> {
        let wi = match use_map {
            Some(m) => m.get(k).copied().ok_or(GeomError::IndexOverflow)?,
            None => k,
        };
        Ok(wi)
    };
    let mut work_tris: Vec<[usize; 3]> = Vec::with_capacity(tris.len());
    for [a, b, c] in tris {
        work_tris.push([map_idx(a)?, map_idx(b)?, map_idx(c)?]);
    }
    if let Some(m) = use_map
        && m.len() < n
    {
        for k in 0..m.len() {
            let u = m.get(k).copied().ok_or(GeomError::IndexOverflow)?;
            let v = m.get((k + 1) % m.len()).copied().ok_or(GeomError::IndexOverflow)?;
            let mut chain: Vec<usize> = Vec::new();
            let mut cur = (u + 1) % n;
            while cur != v {
                chain.push(cur);
                cur = (cur + 1) % n;
            }
            if chain.is_empty() {
                continue;
            }
            let pos = work_tris.iter().position(|tri| {
                (tri[0] == u && tri[1] == v)
                    || (tri[1] == u && tri[2] == v)
                    || (tri[2] == u && tri[0] == v)
            });
            if let Some(ti) = pos {
                let tri = work_tris.swap_remove(ti);
                let opp = if tri[0] == u && tri[1] == v {
                    tri[2]
                } else if tri[1] == u && tri[2] == v {
                    tri[0]
                } else {
                    tri[1]
                };
                let mut prev = u;
                for c in chain {
                    work_tris.push([prev, c, opp]);
                    prev = c;
                }
                work_tris.push([prev, v, opp]);
            }
        }
    }
    let mut out = Vec::with_capacity(work_tris.len());
    for [a, b, c] in work_tris {
        if reversed {
            out.push([n - 1 - a, n - 1 - c, n - 1 - b]);
        } else {
            out.push([a, b, c]);
        }
    }
    Ok(out)
}

pub(crate) fn qef_inward_offset(raw_normals: &[Vec3], thickness: f64) -> Vec3 {
    let mut unique: Vec<Vec3> = Vec::with_capacity(raw_normals.len());
    for &n in raw_normals {
        if !n.is_finite() || n.norm() <= EPS {
            continue;
        }
        if !unique.iter().any(|u| u.dot(n) > 1.0 - 1e-6) {
            unique.push(n);
        }
    }
    let Some(&n0) = unique.first() else {
        return Vec3::ZERO;
    };
    if unique.len() == 1 {
        return n0.scale(-thickness);
    }

    let mut ata = [[0.0_f64; 3]; 3];
    let mut atb = [0.0_f64; 3];
    for n in &unique {
        let c = [n.x, n.y, n.z];
        for r in 0..3 {
            let cr = c.get(r).copied().unwrap_or(0.0);
            if let Some(slot) = atb.get_mut(r) {
                *slot -= cr * thickness;
            }
            for col in 0..3 {
                let cc = c.get(col).copied().unwrap_or(0.0);
                if let Some(row) = ata.get_mut(r)
                    && let Some(cell) = row.get_mut(col)
                {
                    *cell += cr * cc;
                }
            }
        }
    }

    let (evals, evecs) = jacobi_eigen_3x3(ata);
    let max_eig = evals[0].max(evals[1]).max(evals[2]);
    if !max_eig.is_finite() || max_eig <= 1e-12 {
        return n0.scale(-thickness);
    }
    let atb_v = Vec3::new(atb[0], atb[1], atb[2]);
    let mut d = Vec3::ZERO;
    for k in 0..3 {
        let ev = evals.get(k).copied().unwrap_or(0.0);
        if ev > max_eig * 1e-6 {
            let vk = evecs.get(k).copied().unwrap_or(Vec3::UNIT_X);
            d = d + vk.scale(vk.dot(atb_v) / ev);
        }
    }
    let max_len = 4.0 * thickness;
    let len = d.norm();
    if !len.is_finite() || len <= EPS {
        n0.scale(-thickness)
    } else if len > max_len {
        d.scale(max_len / len)
    } else {
        d
    }
}

fn jacobi_eigen_3x3(mut a: [[f64; 3]; 3]) -> ([f64; 3], [Vec3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..32 {
        let pairs = [(0_usize, 1_usize), (0, 2), (1, 2)];
        let mut p = 0_usize;
        let mut q = 1_usize;
        let mut max_off = 0.0_f64;
        for &(i, j) in &pairs {
            let val = mat_get(&a, i, j).abs();
            if val > max_off {
                max_off = val;
                p = i;
                q = j;
            }
        }
        if max_off <= 1e-15 {
            break;
        }
        let app = mat_get(&a, p, p);
        let aqq = mat_get(&a, q, q);
        let apq = mat_get(&a, p, q);
        let tau = (aqq - app) / (2.0 * apq);
        let t = if tau >= 0.0 {
            1.0 / (tau + tau.hypot(1.0))
        } else {
            -1.0 / (-tau + tau.hypot(1.0))
        };
        let c = 1.0 / t.hypot(1.0);
        let s = t * c;

        mat_set(&mut a, p, p, app - t * apq);
        mat_set(&mut a, q, q, aqq + t * apq);
        mat_set(&mut a, p, q, 0.0);
        mat_set(&mut a, q, p, 0.0);
        for r in 0..3 {
            if r != p && r != q {
                let arp = mat_get(&a, r, p);
                let arq = mat_get(&a, r, q);
                mat_set(&mut a, r, p, c * arp - s * arq);
                mat_set(&mut a, p, r, c * arp - s * arq);
                mat_set(&mut a, r, q, s * arp + c * arq);
                mat_set(&mut a, q, r, s * arp + c * arq);
            }
        }
        for r in 0..3 {
            let vrp = mat_get(&v, r, p);
            let vrq = mat_get(&v, r, q);
            mat_set(&mut v, r, p, c * vrp - s * vrq);
            mat_set(&mut v, r, q, s * vrp + c * vrq);
        }
    }
    let evals = [a[0][0], a[1][1], a[2][2]];
    let evecs = [
        Vec3::new(v[0][0], v[1][0], v[2][0]),
        Vec3::new(v[0][1], v[1][1], v[2][1]),
        Vec3::new(v[0][2], v[1][2], v[2][2]),
    ];
    (evals, evecs)
}

fn mat_get(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

fn mat_set(m: &mut [[f64; 3]; 3], r: usize, c: usize, val: f64) {
    if let Some(row) = m.get_mut(r)
        && let Some(cell) = row.get_mut(c)
    {
        *cell = val;
    }
}

pub fn sample_arc_spine(
    center: Vec3,
    axis: Vec3,
    start: Vec3,
    sweep_angle_rad: f64,
    segs: usize,
) -> Result<Vec<Vec3>, GeomError> {
    if !center.is_finite() || !axis.is_finite() || !start.is_finite() {
        return Err(GeomError::NonFiniteValue);
    }
    if !sweep_angle_rad.is_finite() || sweep_angle_rad.abs() <= EPS {
        return Err(GeomError::InvalidAngle { name: "sweep_angle_rad", value: sweep_angle_rad });
    }
    if segs == 0 {
        return Err(GeomError::InvalidSegmentCount { name: "segs", value: segs });
    }
    let k = axis.try_normalize()?;
    let rel = start - center;
    let radial = rel - k.scale(rel.dot(k));
    if radial.norm() <= EPS {
        return Err(GeomError::InvalidGeometry { detail: "arc start point lies on axis" });
    }
    let segs_f = usize_to_f64(segs)?;
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let theta = sweep_angle_rad * (usize_to_f64(i)? / segs_f);
        let (st, ct) = theta.sin_cos();
        let rotated = radial.scale(ct) + k.cross(radial).scale(st) + k.scale(rel.dot(k));
        pts.push(center + rotated);
    }
    Ok(pts)
}

pub fn sample_filleted_path(
    corners: &[Vec3],
    bend_radius: f64,
    arc_segs: usize,
) -> Result<Vec<Vec3>, GeomError> {
    if corners.len() < 2 {
        return Err(GeomError::InsufficientPathPoints { count: corners.len() });
    }
    if !bend_radius.is_finite() || bend_radius < 0.0 {
        return Err(GeomError::NegativeDimension { name: "bend_radius", value: bend_radius });
    }
    if arc_segs == 0 {
        return Err(GeomError::InvalidSegmentCount { name: "arc_segs", value: arc_segs });
    }
    for p in corners {
        if !p.is_finite() {
            return Err(GeomError::NonFiniteValue);
        }
    }
    if bend_radius <= EPS || corners.len() < 3 {
        return Ok(corners.to_vec());
    }
    let mut out = Vec::with_capacity(corners.len() * (arc_segs + 1));
    if let Some(&first) = corners.first() {
        out.push(first);
    }
    for i in 1..(corners.len() - 1) {
        let p_prev = corners.get(i - 1).copied().ok_or(GeomError::IndexOverflow)?;
        let p_curr = corners.get(i).copied().ok_or(GeomError::IndexOverflow)?;
        let p_next = corners.get(i + 1).copied().ok_or(GeomError::IndexOverflow)?;
        let v_in = p_prev - p_curr;
        let v_out = p_next - p_curr;
        let len_in = v_in.norm();
        let len_out = v_out.norm();
        if len_in <= EPS || len_out <= EPS {
            return Err(GeomError::InvalidGeometry { detail: "path contains duplicate points" });
        }
        let u_in = v_in.scale(1.0 / len_in);
        let u_out = v_out.scale(1.0 / len_out);
        let dot = u_in.dot(u_out).clamp(-1.0, 1.0);
        let theta = dot.acos();
        if theta <= 1e-5 || (std::f64::consts::PI - theta).abs() <= 1e-5 {
            out.push(p_curr);
            continue;
        }
        let half = 0.5 * theta;
        let max_t = 0.49 * len_in.min(len_out);
        let t = (bend_radius / half.tan()).min(max_t);
        let r_eff = t * half.tan();
        let t_in = p_curr + u_in.scale(t);
        let t_out = p_curr + u_out.scale(t);
        let bis = (u_in + u_out).try_normalize()?;
        let center = p_curr + bis.scale(r_eff / half.sin());
        let axis = (t_in - center).cross(t_out - center);
        if axis.norm() <= EPS {
            out.push(p_curr);
            continue;
        }
        let arc_angle = std::f64::consts::PI - theta;
        let arc = sample_arc_spine(center, axis, t_in, arc_angle, arc_segs)?;
        for pt in arc {
            if out.last().is_none_or(|prev| prev.distance(pt) > EPS) {
                out.push(pt);
            }
        }
    }
    if let Some(&last) = corners.last()
        && out.last().is_none_or(|prev| prev.distance(last) > EPS)
    {
        out.push(last);
    }
    Ok(out)
}
