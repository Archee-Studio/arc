use arc_kernel::solid::{Body, Curve, V3, slice};

use crate::ink::flat::{P2, Path2, sampled};
use crate::project::view::section;

use super::Octant;

const EPS: f64 = 1e-6;
const LOOP_STEPS: u32 = 24;
const SNAP: f64 = 1e-2;
const MIN_AREA: f64 = 1e-4;

fn project_uv(curve: &Curve, origin: V3, u_axis: V3) -> Option<Path2> {
    let flat = |p: V3| {
        let d = p - origin;
        P2::new(d.dot(u_axis), d.dot(V3::Z))
    };
    if let Curve::Line { .. } = curve {
        let (a, b) = (flat(curve.at(0.0)), flat(curve.at(1.0)));
        return (a.to(b) > 1e-4).then_some(Path2::Line(a, b));
    }
    let pts: Vec<P2> = curve.stops(0.0, 1.0).into_iter().map(|t| flat(curve.at(t))).collect();
    if pts.len() < 2 {
        return None;
    }
    let reach = pts
        .first()
        .map_or(0.0, |f| pts.iter().map(|p| f.to(*p)).fold(0.0, f64::max));
    (reach > 1e-4).then_some(Path2::Poly(pts))
}

fn signed_area(poly: &[P2]) -> f64 {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| a.x.mul_add(b.y, -(b.x * a.y)))
        .sum::<f64>()
        * 0.5
}

fn in_poly(poly: &[P2], p: P2) -> bool {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y)
                && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
        })
        .count()
        % 2
        == 1
}

fn in_loops(polys: &[Vec<P2>], p: P2) -> bool {
    polys.iter().filter(|poly| in_poly(poly, p)).count() % 2 == 1
}

fn clip_loops_half_plane(polys: &[Vec<P2>]) -> Vec<Vec<P2>> {
    let mut segs: Vec<(P2, P2)> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for poly in polys {
        for (a, b) in poly.iter().copied().zip(poly.iter().copied().cycle().skip(1)) {
            let ax = a.x >= -EPS;
            let bx = b.x >= -EPS;
            if ax && bx {
                if a.to(b) > 1e-5 {
                    segs.push((a, b));
                }
                if a.x.abs() <= EPS {
                    ys.push(a.y);
                }
                if b.x.abs() <= EPS {
                    ys.push(b.y);
                }
            } else if ax != bx && (a.x - b.x).abs() > 1e-12 {
                let t = (a.x / (a.x - b.x)).clamp(0.0, 1.0);
                let hit = P2::new(0.0, (b.y - a.y).mul_add(t, a.y));
                ys.push(hit.y);
                let seg = if ax { (a, hit) } else { (hit, b) };
                if seg.0.to(seg.1) > 1e-5 {
                    segs.push(seg);
                }
            }
        }
    }
    if segs.is_empty() {
        return Vec::new();
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    for pair in ys.windows(2) {
        let [y0, y1] = *pair else { continue };
        if y1 - y0 > 1e-4 && in_loops(polys, P2::new(0.0, f64::midpoint(y0, y1))) {
            segs.push((P2::new(0.0, y0), P2::new(0.0, y1)));
        }
    }
    chain_segments(segs)
}

fn chain_segments(mut segs: Vec<(P2, P2)>) -> Vec<Vec<P2>> {
    let mut loops = Vec::new();
    while let Some((start, mut cur)) = segs.pop() {
        let mut ring = vec![start];
        let mut guard = segs.len() + 2;
        while cur.to(start) > SNAP && guard > 0 {
            guard -= 1;
            ring.push(cur);
            let next = segs.iter().enumerate().min_by(|(_, (a0, b0)), (_, (a1, b1))| {
                a0.to(cur).min(b0.to(cur)).total_cmp(&a1.to(cur).min(b1.to(cur)))
            });
            let Some((idx, (a, b))) = next.map(|(i, s)| (i, *s)) else {
                break;
            };
            if a.to(cur).min(b.to(cur)) > SNAP * 5.0 {
                break;
            }
            segs.swap_remove(idx);
            cur = if a.to(cur) <= b.to(cur) { b } else { a };
        }
        ring.dedup_by(|a, b| a.to(*b) < 1e-4);
        if ring.len() >= 3 && signed_area(&ring).abs() > MIN_AREA {
            loops.push(ring);
        }
    }
    loops
}

fn cross2(o: P2, a: P2, b: P2) -> f64 {
    (a.x - o.x).mul_add(b.y - o.y, -((a.y - o.y) * (b.x - o.x)))
}

fn point_in_tri(p: P2, a: P2, b: P2, c: P2) -> bool {
    let c1 = cross2(a, b, p);
    let c2 = cross2(b, c, p);
    let c3 = cross2(c, a, p);
    c1 >= -EPS && c2 >= -EPS && c3 >= -EPS
}

fn ear_clip(mut poly: Vec<P2>) -> Vec<[P2; 3]> {
    if signed_area(&poly) < 0.0 {
        poly.reverse();
    }
    let mut tris = Vec::new();
    let mut guard = poly.len() * poly.len() + 8;
    while poly.len() > 3 && guard > 0 {
        guard -= 1;
        let n = poly.len();
        let mut clipped = false;
        for i in 0..n {
            let prev = (i + n - 1) % n;
            let next = (i + 1) % n;
            let (Some(&a), Some(&b), Some(&c)) = (poly.get(prev), poly.get(i), poly.get(next))
            else {
                continue;
            };
            if cross2(a, b, c) <= EPS {
                continue;
            }
            let clear = poly.iter().enumerate().all(|(j, &p)| {
                j == prev || j == i || j == next || p.to(a) < 1e-5 || p.to(b) < 1e-5 || p.to(c) < 1e-5 || !point_in_tri(p, a, b, c)
            });
            if clear {
                tris.push([a, b, c]);
                poly.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if let [a, b, c] = *poly.as_slice()
        && cross2(a, b, c).abs() > EPS
    {
        tris.push([a, b, c]);
    }
    tris
}

fn bridge_hole(outer: &mut Vec<P2>, hole: &[P2]) {
    let Some((h_idx, &m)) = hole
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.x.total_cmp(&b.x))
    else {
        return;
    };
    let mut best_x = f64::INFINITY;
    let mut hit_edge: Option<(usize, usize, P2)> = None;
    let n = outer.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let (Some(&a), Some(&b)) = (outer.get(i), outer.get(j)) else {
            continue;
        };
        if (a.y > m.y) == (b.y > m.y) || (b.y - a.y).abs() < 1e-12 {
            continue;
        }
        let t = (m.y - a.y) / (b.y - a.y);
        let ix = (b.x - a.x).mul_add(t, a.x);
        if ix >= m.x - EPS && ix < best_x {
            best_x = ix;
            hit_edge = Some((i, j, P2::new(ix, m.y)));
        }
    }
    let Some((i, j, hit)) = hit_edge else {
        return;
    };
    let (Some(&a), Some(&b)) = (outer.get(i), outer.get(j)) else {
        return;
    };
    let mut pick = if a.x >= b.x { i } else { j };
    let p = if a.x >= b.x { a } else { b };
    if p.to(hit) > 1e-5 {
        let mut best_ang = f64::INFINITY;
        for (k, &r) in outer.iter().enumerate() {
            if k == i || k == j || r.x < m.x - EPS {
                continue;
            }
            let prev = outer.get((k + n - 1) % n).copied().unwrap_or(r);
            let next = outer.get((k + 1) % n).copied().unwrap_or(r);
            let reflex = cross2(prev, r, next) < -EPS;
            if reflex && (point_in_tri(r, m, hit, p) || point_in_tri(r, m, p, hit)) {
                let ang = (r.y - m.y).abs().atan2((r.x - m.x).max(1e-9));
                if ang < best_ang {
                    best_ang = ang;
                    pick = k;
                }
            }
        }
    }
    let Some(&v) = outer.get(pick) else {
        return;
    };
    let mut splice = Vec::with_capacity(hole.len() + 2);
    for step in 0..=hole.len() {
        if let Some(&pt) = hole.get((h_idx + step) % hole.len()) {
            splice.push(pt);
        }
    }
    splice.push(v);
    outer.splice(pick + 1..pick + 1, splice);
}

fn triangulate_loops(mut rings: Vec<Vec<P2>>) -> Vec<[P2; 3]> {
    if rings.is_empty() {
        return Vec::new();
    }
    let probes: Vec<P2> = rings
        .iter()
        .map(|r| {
            r.iter().copied().next().unwrap_or_default()
        })
        .collect();
    let depths: Vec<usize> = probes
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            rings
                .iter()
                .enumerate()
                .filter(|(j, other)| *j != i && in_poly(other, p))
                .count()
        })
        .collect();
    for (ring, &depth) in rings.iter_mut().zip(&depths) {
        let area = signed_area(ring);
        if depth % 2 == 0 && area < 0.0 || depth % 2 == 1 && area > 0.0 {
            ring.reverse();
        }
    }
    let mut tris = Vec::new();
    for (oi, &odepth) in depths.iter().enumerate() {
        if odepth % 2 != 0 {
            continue;
        }
        let Some(mut outer) = rings.get(oi).cloned() else {
            continue;
        };
        let mut holes: Vec<(f64, &Vec<P2>)> = rings
            .iter()
            .zip(&depths)
            .zip(&probes)
            .filter(|&((_, &d), &p)| d == odepth + 1 && in_poly(&outer, p))
            .map(|((h, _), _)| {
                let max_x = h.iter().map(|pt| pt.x).fold(f64::NEG_INFINITY, f64::max);
                (max_x, h)
            })
            .collect();
        holes.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, hole) in holes {
            bridge_hole(&mut outer, hole);
        }
        tris.extend(ear_clip(outer));
    }
    tris
}

pub(crate) fn caps(body: &Body, octant: &Octant) -> Vec<([V3; 3], V3)> {
    let Some(bounds) = body.bounds() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (normal, u_axis) in [(octant.n1, octant.n2), (octant.n2, octant.n1)] {
        let (lo_n, hi_n) = bounds
            .corners()
            .iter()
            .map(|p| (*p - octant.origin).dot(normal))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| (a.min(d), b.max(d)));
        let hi_u = bounds
            .corners()
            .iter()
            .map(|p| (*p - octant.origin).dot(u_axis))
            .fold(f64::NEG_INFINITY, f64::max);
        if lo_n > -1e-4 || hi_n < 1e-4 || hi_u < 1e-4 {
            continue;
        }
        let paths: Vec<Path2> = body
            .leaves
            .iter()
            .filter(|leaf| !leaf.path.is_empty())
            .flat_map(|leaf| std::iter::once(leaf.clone()).chain(leaf.shells()))
            .flat_map(|leaf| slice(&leaf, octant.origin, normal))
            .filter_map(|curve| project_uv(&curve, octant.origin, u_axis))
            .collect();
        if paths.is_empty() {
            continue;
        }
        let solid_uv = |p: P2| body.contains(octant.origin + u_axis * p.x + V3::Z * p.y);
        let boundary = section::rims(&paths, &[], &solid_uv);
        let polys: Vec<Vec<P2>> = section::loops(&boundary)
            .iter()
            .map(|lp| sampled(lp, LOOP_STEPS))
            .filter(|p| p.len() >= 3 && signed_area(p).abs() > MIN_AREA)
            .collect();
        let clipped = clip_loops_half_plane(&polys);
        for [a, b, c] in triangulate_loops(clipped) {
            let a3 = octant.origin + u_axis * a.x + V3::Z * a.y;
            let mut b3 = octant.origin + u_axis * b.x + V3::Z * b.y;
            let mut c3 = octant.origin + u_axis * c.x + V3::Z * c.y;
            let n = (b3 - a3).cross(c3 - a3);
            if n.size() < 1e-6 {
                continue;
            }
            if n.dot(normal) < 0.0 {
                std::mem::swap(&mut b3, &mut c3);
            }
            out.push(([a3, b3, c3], normal));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{caps, clip_loops_half_plane, triangulate_loops};
    use crate::ink::flat::P2;
    use super::super::Octant;
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

    #[test]
    fn triangulates_square_with_hole() {
        let outer = vec![
            P2::new(0.0, 0.0),
            P2::new(10.0, 0.0),
            P2::new(10.0, 10.0),
            P2::new(0.0, 10.0),
        ];
        let hole = vec![
            P2::new(3.0, 3.0),
            P2::new(7.0, 3.0),
            P2::new(7.0, 7.0),
            P2::new(3.0, 7.0),
        ];
        let tris = triangulate_loops(vec![outer, hole]);
        let area: f64 = tris
            .iter()
            .map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() * 0.5)
            .sum();
        assert!((area - 84.0).abs() < 1e-3, "expected area 84, got {area}");
    }

    #[test]
    fn clips_box_and_emits_watertight_caps_on_both_planes() {
        let block = Body {
            path: "stand".to_owned(),
            leaves: vec![Leaf::new(
                "slab",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (-20.0, -20.0),
                        (20.0, -20.0),
                        (20.0, 20.0),
                        (-20.0, 20.0),
                    ]),
                    length: 10.0,
                },
                Pose::new(V3::default(), V3::Z, V3::X),
            )],
        };
        let oct = Octant {
            origin: V3::default(),
            n1: V3::X,
            n2: V3::Y,
        };
        let found = caps(&block, &oct);
        let n1_area: f64 = found
            .iter()
            .filter(|(_, n)| n.dot(oct.n1) > 0.99)
            .map(|([a, b, c], _)| (*b - *a).cross(*c - *a).size() * 0.5)
            .sum();
        let n2_area: f64 = found
            .iter()
            .filter(|(_, n)| n.dot(oct.n2) > 0.99)
            .map(|([a, b, c], _)| (*b - *a).cross(*c - *a).size() * 0.5)
            .sum();
        assert!((n1_area - 200.0).abs() < 1.0, "expected n1 cap area 200, got {n1_area}");
        assert!((n2_area - 200.0).abs() < 1.0, "expected n2 cap area 200, got {n2_area}");
        for ([a, b, c], n) in &found {
            assert!((*b - *a).cross(*c - *a).dot(*n) > 0.0);
        }
    }

    #[test]
    fn half_plane_clip_keeps_positive_side() {
        let sq = vec![
            P2::new(-10.0, -5.0),
            P2::new(10.0, -5.0),
            P2::new(10.0, 5.0),
            P2::new(-10.0, 5.0),
        ];
        let clipped = clip_loops_half_plane(&[sq]);
        assert_eq!(clipped.len(), 1);
        let area: f64 = triangulate_loops(clipped)
            .iter()
            .map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() * 0.5)
            .sum();
        assert!((area - 100.0).abs() < 1e-3);
    }
}
