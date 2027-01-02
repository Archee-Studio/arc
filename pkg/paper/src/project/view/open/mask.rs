use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Outline, Shape, V3};

pub(crate) use crate::ink::flat::{Box2, P2, Path2, sampled};
use crate::project::view::camera::Camera;
use crate::project::view::section::{Loop, loops};
use crate::project::view::sight::Plane;

const ARC_STEPS: u32 = 24;
const RING_STEPS: u32 = 48;
const BOW_STEPS: u32 = 48;
const EPS_X: f64 = 1e-5;
const EPS_SEG: f64 = 1e-7;
const MIN_SEG: f64 = 1e-4;
const PROBE: f64 = 1e-3;
const DEDUP: f64 = 1e-3;

fn sample_outline(outline: &Outline) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for edge in outline.edges() {
        let count = if edge.bulge.abs() < 1e-9 {
            1
        } else {
            ARC_STEPS
        };
        for step in 0..count {
            out.push(edge.at(f64::from(step) / f64::from(count)));
        }
    }
    out
}

fn cross(a: P2, b: P2, c: P2) -> f64 {
    (b.x - a.x).mul_add(c.y - a.y, -((b.y - a.y) * (c.x - a.x)))
}

fn convex_hull(mut pts: Vec<P2>) -> Vec<P2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.to(*b) < EPS_X);
    if pts.len() < 3 {
        return Vec::new();
    }
    let mut lower: Vec<P2> = Vec::with_capacity(pts.len());
    for p in &pts {
        while lower.len() >= 2 {
            let (Some(a), Some(b)) = (lower.get(lower.len() - 2), lower.last()) else {
                break;
            };
            if cross(*a, *b, *p) <= EPS_SEG {
                lower.pop();
            } else {
                break;
            }
        }
        lower.push(*p);
    }
    let mut upper: Vec<P2> = Vec::with_capacity(pts.len());
    for p in pts.iter().rev() {
        while upper.len() >= 2 {
            let (Some(a), Some(b)) = (upper.get(upper.len() - 2), upper.last()) else {
                break;
            };
            if cross(*a, *b, *p) <= EPS_SEG {
                upper.pop();
            } else {
                break;
            }
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if lower.len() >= 3 { lower } else { Vec::new() }
}

pub(crate) fn is_convex_2d(pts: &[P2]) -> bool {
    let len = pts.len();
    if len < 3 {
        return false;
    }
    let mut sign = 0.0_f64;
    for i in 0..len {
        let (Some(a), Some(b), Some(c)) =
            (pts.get(i), pts.get((i + 1) % len), pts.get((i + 2) % len))
        else {
            return false;
        };
        let z = cross(*a, *b, *c);
        if z.abs() <= EPS_SEG {
            continue;
        }
        if sign == 0.0 {
            sign = z.signum();
        } else if z * sign < 0.0 {
            return false;
        }
    }
    true
}

fn push_unique(pts: &mut Vec<(f64, f64)>, p: (f64, f64)) {
    let same = pts
        .last()
        .is_some_and(|last| (last.0 - p.0).abs() < EPS_X && (last.1 - p.1).abs() < EPS_X);
    if !same {
        pts.push(p);
    }
}

fn turn_slabs(
    profile: &[(f64, f64)],
    origin: V3,
    axis: V3,
    side: V3,
    camera: &Camera,
) -> Vec<Vec<P2>> {
    let segs: Vec<((f64, f64), (f64, f64))> = profile
        .iter()
        .copied()
        .zip(profile.iter().copied().cycle().skip(1))
        .collect();
    let mut xs: Vec<f64> = profile.iter().map(|(x, _)| *x).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < EPS_X);
    let mut out = Vec::new();
    let mut upper: Vec<(f64, f64)> = Vec::new();
    let mut lower: Vec<(f64, f64)> = Vec::new();
    let flush =
        |upper: &mut Vec<(f64, f64)>, lower: &mut Vec<(f64, f64)>, out: &mut Vec<Vec<P2>>| {
            if upper.len() >= 2 && lower.len() >= 2 {
                let mut poly: Vec<P2> = upper
                    .drain(..)
                    .chain(lower.drain(..).rev())
                    .map(|(x, r)| camera.flat(origin + axis * x + side * r))
                    .collect();
                poly.dedup_by(|a, b| a.to(*b) < EPS_X);
                if poly.len() >= 3 {
                    out.push(poly);
                }
            } else {
                upper.clear();
                lower.clear();
            }
        };
    for pair in xs.windows(2) {
        let [x0, x1] = *pair else { continue };
        if x1 - x0 <= EPS_X {
            continue;
        }
        let xm = f64::midpoint(x0, x1);
        let mut r0 = 0.0_f64;
        let mut r1 = 0.0_f64;
        let mut hit = false;
        for &((ax, ar), (bx, br)) in &segs {
            let dx = bx - ax;
            if dx.abs() <= EPS_X {
                continue;
            }
            let (low, high) = if ax < bx { (ax, bx) } else { (bx, ax) };
            if xm < low || xm > high {
                continue;
            }
            hit = true;
            let s0 = ((x0 - ax) / dx).clamp(0.0, 1.0);
            let s1 = ((x1 - ax) / dx).clamp(0.0, 1.0);
            r0 = r0.max(s0.mul_add(br - ar, ar).abs());
            r1 = r1.max(s1.mul_add(br - ar, ar).abs());
        }
        if !hit || r0.max(r1) <= EPS_X {
            flush(&mut upper, &mut lower, &mut out);
            continue;
        }
        push_unique(&mut upper, (x0, r0));
        push_unique(&mut upper, (x1, r1));
        push_unique(&mut lower, (x0, -r0));
        push_unique(&mut lower, (x1, -r1));
    }
    flush(&mut upper, &mut lower, &mut out);
    out
}

fn turn_polys(
    outline: &Outline,
    sweep: f64,
    origin: V3,
    axis: V3,
    (y, z): (V3, V3),
    camera: &Camera,
) -> Vec<Vec<P2>> {
    let profile = sample_outline(outline);
    if profile.is_empty() {
        return Vec::new();
    }
    let align = axis.dot(camera.toward).abs();
    if align > 1.0 - 1e-3 && sweep >= TAU - 1e-3 {
        let r = profile.iter().map(|(_, r)| r.abs()).fold(0.0_f64, f64::max);
        if r <= EPS_X {
            return Vec::new();
        }
        let center = camera.flat(origin);
        let ring = (0..RING_STEPS)
            .map(|step| center.polar(r, TAU * f64::from(step) / f64::from(RING_STEPS)))
            .collect();
        return vec![ring];
    }
    if align < 1e-3 && sweep >= TAU - 1e-3 {
        let side = camera.toward.cross(axis).unit();
        return turn_slabs(&profile, origin, axis, side, camera);
    }
    let mut pts = Vec::new();
    let count = RING_STEPS;
    for &(x, r) in &profile {
        for step in 0..=count {
            let angle = sweep * f64::from(step) / f64::from(count);
            let (sin, cos) = angle.sin_cos();
            let p = origin + axis * x + (y * cos + z * sin) * r;
            pts.push(camera.flat(p));
        }
    }
    let hull = convex_hull(pts);
    if hull.is_empty() {
        Vec::new()
    } else {
        vec![hull]
    }
}

fn extrude_polys(
    outline: &Outline,
    length: f64,
    origin: V3,
    (x, y, z): (V3, V3, V3),
    camera: &Camera,
) -> Vec<Vec<P2>> {
    let profile = sample_outline(outline);
    if profile.len() < 3 {
        return Vec::new();
    }
    let project = |along: f64, (u, v): (f64, f64)| camera.flat(origin + x * along + y * u + z * v);
    let front: Vec<P2> = profile.iter().copied().map(|p| project(0.0, p)).collect();
    let back: Vec<P2> = profile
        .iter()
        .copied()
        .map(|p| project(length, p))
        .collect();
    let plain_2d: Vec<P2> = profile.iter().map(|(u, v)| P2::new(*u, *v)).collect();
    if is_convex_2d(&plain_2d) {
        let mut pts = front;
        pts.extend(back);
        let hull = convex_hull(pts);
        return if hull.is_empty() {
            Vec::new()
        } else {
            vec![hull]
        };
    }
    let mut out = vec![front.clone(), back.clone()];
    let len = front.len();
    for i in 0..len {
        let j = (i + 1) % len;
        if let (Some(a0), Some(b0), Some(b1), Some(a1)) =
            (front.get(i), front.get(j), back.get(j), back.get(i))
        {
            let quad = vec![*a0, *b0, *b1, *a1];
            let area = quad
                .iter()
                .zip(quad.iter().cycle().skip(1))
                .map(|(a, b)| a.x.mul_add(b.y, -(a.y * b.x)))
                .sum::<f64>()
                .abs();
            if area > EPS_SEG {
                out.push(quad);
            }
        }
    }
    out
}

pub(crate) fn silhouettes(
    bodies: &[Body],
    kept: &[bool],
    ring_box: Option<Box2>,
    plane: Plane,
    camera: &Camera,
) -> Vec<Vec<P2>> {
    let mut out = Vec::new();
    for (body, flag) in bodies.iter().zip(kept) {
        if !*flag {
            continue;
        }
        let Some(bounds) = body.bounds() else {
            continue;
        };
        if !plane.holds(&bounds) {
            continue;
        }
        if let Some(window) = ring_box
            && !Box2::around(bounds.corners().map(|p| camera.flat(p)))
                .is_some_and(|flat| flat.meets(window))
        {
            continue;
        }
        for leaf in body.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill) {
            let pose = &leaf.pose;
            match &leaf.shape {
                Shape::Turn { outline, sweep } => {
                    out.extend(turn_polys(
                        outline,
                        *sweep,
                        pose.at,
                        pose.x,
                        (pose.y, pose.z),
                        camera,
                    ));
                }
                Shape::Extrude { outline, length } => {
                    out.extend(extrude_polys(
                        outline,
                        *length,
                        pose.at,
                        (pose.x, pose.y, pose.z),
                        camera,
                    ));
                }
                Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => {
                    if let Some((pts, faces, _)) = leaf.shape.skin_mesh(0.25) {
                        for f in faces {
                            let (Some(&a), Some(&b), Some(&c)) =
                                (pts.get(f[0]), pts.get(f[1]), pts.get(f[2]))
                            else {
                                continue;
                            };
                            out.push(vec![
                                camera.flat(pose.apply(a)),
                                camera.flat(pose.apply(b)),
                                camera.flat(pose.apply(c)),
                            ]);
                        }
                    }
                }
            }
        }
    }
    out
}

pub(crate) fn in_poly(poly: &[P2], p: P2) -> bool {
    let next = poly.iter().cycle().skip(1);
    let crossed = poly.iter().zip(next).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
    });
    crossed.count() % 2 == 1
}

pub(crate) fn covers(masks: &[Vec<P2>], p: P2) -> bool {
    masks.iter().any(|poly| in_poly(poly, p))
}

fn in_even_odd(polys: &[Vec<P2>], p: P2) -> bool {
    polys.iter().filter(|poly| in_poly(poly, p)).count() % 2 == 1
}

fn seg_splits(a: P2, b: P2, c: P2, d: P2, out: &mut Vec<f64>) {
    let (rx, ry) = (b.x - a.x, b.y - a.y);
    let (sx, sy) = (d.x - c.x, d.y - c.y);
    let denom = rx.mul_add(sy, -(ry * sx));
    let (qx, qy) = (c.x - a.x, c.y - a.y);
    if denom.abs() <= EPS_SEG {
        let r_len = rx.hypot(ry);
        if r_len <= EPS_X {
            return;
        }
        let perp = qx.mul_add(ry, -(qy * rx)).abs() / r_len;
        if perp > PROBE {
            return;
        }
        let r_sq = r_len * r_len;
        for p in [c, d] {
            let t = (p.x - a.x).mul_add(rx, (p.y - a.y) * ry) / r_sq;
            if t > EPS_X && t < 1.0 - EPS_X {
                out.push(t);
            }
        }
        return;
    }
    let t = qx.mul_add(sy, -(qy * sx)) / denom;
    let u = qx.mul_add(ry, -(qy * rx)) / denom;
    if t > EPS_X && t < 1.0 - EPS_X && (-PROBE..=1.0 + PROBE).contains(&u) {
        out.push(t);
    }
}

fn poly_segs(poly: &[P2]) -> Vec<(P2, P2)> {
    poly.iter()
        .copied()
        .zip(poly.iter().copied().cycle().skip(1))
        .filter(|(a, b)| a.to(*b) > MIN_SEG)
        .collect()
}

fn segs_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    let (rx, ry) = (b.x - a.x, b.y - a.y);
    let (sx, sy) = (d.x - c.x, d.y - c.y);
    let denom = rx.mul_add(sy, -(ry * sx));
    let (qx, qy) = (c.x - a.x, c.y - a.y);
    if denom.abs() <= EPS_SEG {
        return false;
    }
    let t = qx.mul_add(sy, -(qy * sx)) / denom;
    let u = qx.mul_add(ry, -(qy * rx)) / denom;
    (-PROBE..=1.0 + PROBE).contains(&t) && (-PROBE..=1.0 + PROBE).contains(&u)
}

fn interacts(cur: &[Vec<P2>], mask: &[P2]) -> bool {
    let Some(mb) = Box2::around(mask.iter().copied()) else {
        return false;
    };
    let overlap = cur
        .iter()
        .any(|poly| Box2::around(poly.iter().copied()).is_some_and(|fb| fb.meets(mb)));
    if !overlap {
        return false;
    }
    if mask.iter().any(|p| in_even_odd(cur, *p)) || cur.iter().flatten().any(|p| in_poly(mask, *p))
    {
        return true;
    }
    let m_segs = poly_segs(mask);
    cur.iter().any(|poly| {
        poly_segs(poly)
            .into_iter()
            .any(|(a, b)| m_segs.iter().any(|&(c, d)| segs_cross(a, b, c, d)))
    })
}

fn boxes_touch(a: Box2, b: Box2) -> bool {
    a.low.x <= b.high.x + PROBE
        && b.low.x <= a.high.x + PROBE
        && a.low.y <= b.high.y + PROBE
        && b.low.y <= a.high.y + PROBE
}

fn split_against(segs: &[(P2, P2)], other: &[(P2, P2)]) -> Vec<(P2, P2)> {
    let mut out = Vec::new();
    let mut splits = Vec::new();
    for &(a, b) in segs {
        let Some(sb) = Box2::around([a, b]) else {
            continue;
        };
        splits.clear();
        splits.push(0.0);
        splits.push(1.0);
        for &(c, d) in other {
            if Box2::around([c, d]).is_some_and(|ob| boxes_touch(sb, ob)) {
                seg_splits(a, b, c, d, &mut splits);
            }
        }
        splits.sort_by(f64::total_cmp);
        splits.dedup_by(|s, t| (*s - *t).abs() < EPS_X);
        for pair in splits.windows(2) {
            let [t0, t1] = *pair else { continue };
            let (p0, p1) = (a.mix(b, t0), a.mix(b, t1));
            if p0.to(p1) > MIN_SEG {
                out.push((p0, p1));
            }
        }
    }
    out
}

fn same_seg((a, b): (P2, P2), (c, d): (P2, P2)) -> bool {
    (a.to(c) < DEDUP && b.to(d) < DEDUP) || (a.to(d) < DEDUP && b.to(c) < DEDUP)
}

fn subtract_one(cur: &[Vec<P2>], mask: &[P2]) -> Vec<Vec<P2>> {
    let f_segs: Vec<(P2, P2)> = cur.iter().flat_map(|poly| poly_segs(poly)).collect();
    let m_segs = poly_segs(mask);
    let mut kept: Vec<(P2, P2)> = Vec::new();
    let inside = |p: P2| in_even_odd(cur, p) && !in_poly(mask, p);
    for (a, b) in split_against(&f_segs, &m_segs)
        .into_iter()
        .chain(split_against(&m_segs, &f_segs))
    {
        let mid = a.mix(b, 0.5);
        let normal = a.way(b).left();
        let left = inside(mid.along(normal, PROBE));
        let right = inside(mid.along(normal, -PROBE));
        if left != right && !kept.iter().any(|&known| same_seg(known, (a, b))) {
            kept.push((a, b));
        }
    }
    let paths: Vec<Path2> = kept.into_iter().map(|(a, b)| Path2::Line(a, b)).collect();
    loops(&paths)
        .into_iter()
        .map(|ring| sampled(&ring, BOW_STEPS))
        .collect()
}

pub(crate) fn ring_segments(rings: &[Vec<P2>]) -> Vec<(P2, P2)> {
    rings.iter().flat_map(|poly| poly_segs(poly)).collect()
}

pub(crate) fn signed_area(poly: &[P2]) -> f64 {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| a.x.mul_add(b.y, -(a.y * b.x)))
        .sum::<f64>()
        * 0.5
}

pub(crate) fn solid_spans(
    a: P2,
    b: P2,
    inward: P2,
    rings: &[Vec<P2>],
    r_segs: &[(P2, P2)],
) -> Vec<(P2, P2)> {
    split_against(&[(a, b)], r_segs)
        .into_iter()
        .filter(|(p0, p1)| in_even_odd(rings, p0.mix(*p1, 0.5).along(inward, PROBE)))
        .collect()
}

pub(crate) fn inside_spans(a: P2, b: P2, clip: &[P2], clip_segs: &[(P2, P2)]) -> Vec<(P2, P2)> {
    split_against(&[(a, b)], clip_segs)
        .into_iter()
        .filter(|(p0, p1)| {
            let mid = p0.mix(*p1, 0.5);
            let n = p0.way(*p1).left();
            in_poly(clip, mid.along(n, PROBE)) && in_poly(clip, mid.along(n, -PROBE))
        })
        .collect()
}

pub(crate) fn subtract(found: &[Loop], masks: &[Vec<P2>]) -> Vec<Loop> {
    if found.is_empty() || masks.is_empty() {
        return found.to_vec();
    }
    let mut cur: Vec<Vec<P2>> = found.iter().map(|ring| sampled(ring, BOW_STEPS)).collect();
    let mut changed = false;
    for mask in masks {
        if !interacts(&cur, mask) {
            continue;
        }
        changed = true;
        cur = subtract_one(&cur, mask);
        if cur.is_empty() {
            return Vec::new();
        }
    }
    if !changed {
        return found.to_vec();
    }
    cur.into_iter()
        .map(|poly| poly.into_iter().map(|p| (p, 0.0)).collect())
        .collect()
}
