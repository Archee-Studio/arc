use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::step::surfaces_tess::zip_closed_band_ordered;
use crate::mcad::step::tess_refine::{refine_band_tris, BandWrap};

fn unwrap_angle(mut a: f64, prev: f64) -> f64 {
    while a - prev > PI {
        a -= TAU;
    }
    while a - prev < -PI {
        a += TAU;
    }
    a
}

fn ang_dist(a: f64, b: f64) -> f64 {
    let mut d = (a - b).rem_euclid(TAU);
    if d > PI {
        d = TAU - d;
    }
    d
}

fn torus_u_of(p: V3, at: V3, axis: V3, ex: V3, ey: V3, major: f64, minor: f64) -> f64 {
    let d = p - at;
    let (x, y, z) = (d.dot(ex), d.dot(ey), d.dot(axis));
    if major < minor {
        let r3 = x.hypot(y);
        let err_out = ((r3 - major).hypot(z) - minor).abs();
        let err_in = ((-r3 - major).hypot(z) - minor).abs();
        if err_in < err_out {
            return (-y).atan2(-x);
        }
    }
    y.atan2(x)
}

fn map_band_tris(tris: Vec<[usize; 3]>, ids: &[usize]) -> Option<Vec<[usize; 3]>> {
    let out: Vec<_> = tris
        .into_iter()
        .filter_map(|[i0, i1, i2]| {
            let (a, b, c) = (*ids.get(i0)?, *ids.get(i1)?, *ids.get(i2)?);
            (a != b && b != c && c != a).then_some([a, b, c])
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

pub(crate) fn torus_v_band_tris(
    r0: &[usize],
    p0: &[(f64, f64)],
    r1: &[usize],
    p1: &[(f64, f64)],
    surface: Surface,
    seam_hints: &[V3],
    points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    let s0: Vec<(f64, f64)> = p0.iter().map(|&(u, v)| (v, u)).collect();
    let s1: Vec<(f64, f64)> = p1.iter().map(|&(u, v)| (v, u)).collect();
    let (tris, mut ids, suvs) = zip_closed_band_ordered(r0, &s0, r1, &s1, TAU)?;
    let mut uvs: Vec<(f64, f64)> = suvs.into_iter().map(|(v, u)| (u, v)).collect();
    if let Surface::Torus { at, axis, major, minor } = surface
        && !seam_hints.is_empty()
    {
        let ex = axis.normal();
        let ey = axis.cross(ex).unit();
        let n0 = r0.len();
        let u0 = uvs.iter().take(n0).map(|x| x.0).next().unwrap_or(0.0);
        let u1_raw = uvs.iter().skip(n0).map(|x| x.0).next().unwrap_or(0.0);
        let cw = (u1_raw - u0).rem_euclid(TAU);
        let ccw = TAU - cw;
        let mid_pos = u0 + cw * 0.5;
        let mid_neg = u0 - ccw * 0.5;
        let (mut score_pos, mut score_neg) = (0.0_f64, 0.0_f64);
        for &hp in seam_hints {
            let hu = torus_u_of(hp, at, axis, ex, ey, major, minor);
            score_pos += ang_dist(hu, mid_pos);
            score_neg += ang_dist(hu, mid_neg);
        }
        let target_u1 = if score_pos <= score_neg { u0 + cw } else { u0 - ccw };
        let du_fix = target_u1 - u1_raw;
        for uv in uvs.iter_mut().skip(n0) {
            uv.0 += du_fix;
        }
    }
    let refined = refine_band_tris(tris, &mut ids, &mut uvs, surface, points, BandWrap::V);
    map_band_tris(refined, &ids)
}

pub(crate) fn torus_u_band_tris(
    r0: &[usize],
    p0: &[(f64, f64)],
    r1: &[usize],
    p1: &[(f64, f64)],
    surface: Surface,
    seam_hints: &[V3],
    points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    let (tris, mut ids, mut uvs) = zip_closed_band_ordered(r0, p0, r1, p1, TAU)?;
    if let Surface::Torus { at, axis, major, .. } = surface {
        let ex = axis.normal();
        let ey = axis.cross(ex).unit();
        let n0 = r0.len();
        let v0 = uvs.iter().take(n0).map(|x| x.1).next().unwrap_or(0.0);
        let v1_raw = uvs.iter().skip(n0).map(|x| x.1).next().unwrap_or(0.0);
        for uv in uvs.iter_mut().take(n0) {
            uv.1 = unwrap_angle(uv.1, v0);
        }
        for uv in uvs.iter_mut().skip(n0) {
            uv.1 = unwrap_angle(uv.1, v1_raw);
        }
        let cw = (v1_raw - v0).rem_euclid(TAU);
        let ccw = TAU - cw;
        let mid_pos = v0 + cw * 0.5;
        let mid_neg = v0 - ccw * 0.5;
        let choose_pos = if !seam_hints.is_empty() {
            let (mut sp, mut sn) = (0.0_f64, 0.0_f64);
            for &hp in seam_hints {
                let d = hp - at;
                let (x, y, z) = (d.dot(ex), d.dot(ey), d.dot(axis));
                let hv = z.atan2(x.hypot(y) - major);
                sp += ang_dist(hv, mid_pos);
                sn += ang_dist(hv, mid_neg);
            }
            sp <= sn
        } else {
            cw <= ccw
        };
        let target_v1 = if choose_pos { v0 + cw } else { v0 - ccw };
        let dv_fix = target_v1 - v1_raw;
        for uv in uvs.iter_mut().skip(n0) {
            uv.1 += dv_fix;
        }
    }
    let refined = refine_band_tris(tris, &mut ids, &mut uvs, surface, points, BandWrap::U);
    map_band_tris(refined, &ids)
}
