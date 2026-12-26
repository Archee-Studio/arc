mod bvh;

use std::collections::HashMap;
use std::f64::consts::TAU;

use arc_solid::{Body, Shape};

use crate::camera::Camera;
use crate::flat::{Box2, P2, Path2, sampled};
use crate::section::Loop;
use crate::sheet::detail::sifted;
use crate::sheet::open::Piece;
use crate::sight::Plane;
use bvh::{ActiveBuf, EPS, MaskSet, StopsBuf};

const MIN_SEG: f64 = 0.05;
const BOW_STEPS: u32 = 32;
const SIDE_ON: f64 = 1e-3;

struct Group {
    depth: f64,
    polys: Vec<Vec<P2>>,
}

pub(in crate::sheet) struct Clip {
    set: MaskSet,
}

impl Clip {
    pub(in crate::sheet) const fn empty() -> Self {
        Self {
            set: MaskSet::empty(),
        }
    }

    pub(in crate::sheet) fn build(
        bodies: &[Body],
        keep: &[bool],
        cut: &[(usize, Vec<Loop>)],
        (main_plane, local): (Option<Plane>, &[(Plane, Piece)]),
        camera: &Camera,
    ) -> Self {
        if cut.is_empty() {
            return Self::empty();
        }
        let grouped = group_cuts(cut, (main_plane, local), camera);
        let mut set = MaskSet::empty();
        for group in grouped {
            if let Some(box2) = Box2::around(group.polys.iter().flatten().copied()) {
                set.push_mask(group.depth, None, box2, &group.polys);
            }
        }
        for (body, is_kept) in bodies.iter().zip(keep) {
            if !*is_kept {
                continue;
            }
            for leaf in body.leaves.iter().filter(|l| !l.cut && !l.fill) {
                if let Some((depth, axis, box2, poly)) = whole_mask(leaf, camera) {
                    set.push_mask(depth, axis, box2, &[poly]);
                }
            }
        }
        set.finalize();
        Self { set }
    }

    pub(super) fn clip_line(&self, a: P2, b: P2, depth: f64) -> Option<Vec<(P2, P2)>> {
        let len = a.to(b);
        if self.set.masks.is_empty() || len <= MIN_SEG {
            return None;
        }
        let query = Box2::around([a, b])?;
        let dir = P2::new((b.x - a.x) / len, (b.y - a.y) / len);
        let mut active = ActiveBuf::new();
        self.set.query_masks(query, depth, Some(dir), &mut active);
        if active.is_empty() {
            return None;
        }
        let pq = Box2 {
            low: query.low.shift(-EPS, -EPS),
            high: query.high.shift(EPS, EPS),
        };
        let mut stops = StopsBuf::new();
        let active_slice = active.as_slice();
        for &mi in active_slice {
            if let Some(mask) = self.set.masks.get(mi) {
                self.set.visit_line_edges(mask, a, b, pq, |e| {
                    if let Some(t) = seg_hit(a, b, e.a, e.b) {
                        stops.push(t);
                    }
                });
            }
        }
        if stops.len() == 2 {
            return self
                .set
                .any_contains(active_slice, a.mix(b, 0.5))
                .then(Vec::new);
        }
        let kept = self.collect_kept(&mut stops, active_slice, |t| a.mix(b, t))?;
        let spans = kept
            .into_iter()
            .map(|(t0, t1)| (a.mix(b, t0), a.mix(b, t1)))
            .filter(|(p, q)| p.to(*q) > MIN_SEG)
            .collect();
        Some(spans)
    }

    fn collect_kept(
        &self,
        stops: &mut StopsBuf,
        active: &[usize],
        mut at: impl FnMut(f64) -> P2,
    ) -> Option<Vec<(f64, f64)>> {
        let s = stops.as_mut_slice();
        s.sort_unstable_by(f64::total_cmp);
        let &first = s.first()?;
        let mut prev = first;
        let mut kept: Vec<(f64, f64)> = Vec::new();
        let mut any_dropped = false;
        for &cur in s.iter().skip(1) {
            if (cur - prev).abs() < EPS {
                continue;
            }
            if cur - prev <= EPS {
                prev = cur;
                continue;
            }
            let mid = at(f64::midpoint(prev, cur));
            if self.set.any_contains(active, mid) {
                any_dropped = true;
            } else {
                match kept.last_mut() {
                    Some(last) if (prev - last.1).abs() < EPS => last.1 = cur,
                    _ => kept.push((prev, cur)),
                }
            }
            prev = cur;
        }
        any_dropped.then_some(kept)
    }

    pub(super) fn push(
        &self,
        center: super::Center,
        depth: f64,
        arms: Option<[f64; 4]>,
        out: &mut Vec<super::Center>,
    ) {
        use super::Center;
        match center {
            Center::Path(Path2::Line(p, q)) => match self.clip_line(p, q, depth) {
                None => out.push(Center::Path(Path2::Line(p, q))),
                Some(spans) => out.extend(
                    spans
                        .into_iter()
                        .map(|(u, v)| Center::Path(Path2::Poly(vec![u, v]))),
                ),
            },
            Center::Cross(p, base) => {
                let arms = arms.unwrap_or(base);
                let [right, up, left, down] = arms;
                let rays = [
                    (p, p.shift(right, 0.0)),
                    (p, p.shift(0.0, up)),
                    (p, p.shift(-left, 0.0)),
                    (p, p.shift(0.0, -down)),
                ];
                let clipped = rays.map(|(u, v)| self.clip_line(u, v, depth));
                if clipped.iter().all(Option::is_none) {
                    out.push(Center::Cross(p, arms));
                    return;
                }
                for ((u, v), hit) in rays.into_iter().zip(clipped) {
                    match hit {
                        None if u.to(v) > 1e-6 => {
                            out.push(Center::Path(Path2::Poly(vec![u, v])));
                        }
                        Some(spans) => out.extend(
                            spans
                                .into_iter()
                                .map(|(p0, p1)| Center::Path(Path2::Poly(vec![p0, p1]))),
                        ),
                        None => {}
                    }
                }
            }
            Center::Path(path) => {
                out.extend(self.clip_path(&path, depth).into_iter().map(Center::Path));
            }
            other => out.push(other),
        }
    }

    pub(super) fn clip_path(&self, path: &Path2, depth: f64) -> Vec<Path2> {
        if self.set.masks.is_empty() {
            return vec![path.clone()];
        }
        match path {
            Path2::Line(a, b) => match self.clip_line(*a, *b, depth) {
                None => vec![path.clone()],
                Some(spans) => spans
                    .into_iter()
                    .map(|(p, q)| Path2::Poly(vec![p, q]))
                    .collect(),
            },
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            } => self.clip_arc(*center, *radius, *from, *sweep, depth),
            _ => {
                let Some(query) = path_box(path) else {
                    return vec![path.clone()];
                };
                let mut active = ActiveBuf::new();
                self.set.query_masks(query, depth, None, &mut active);
                if active.is_empty() {
                    return vec![path.clone()];
                }
                let mut steps = 240_u32;
                let want = path.length() * 2.0;
                while f64::from(steps) < want && steps < 2048 {
                    steps += 120;
                }
                let active_slice = active.as_slice();
                let open = |p: P2| !self.set.any_contains(active_slice, p);
                sifted(path, steps, &open)
                    .into_iter()
                    .filter(|part| part.length() > MIN_SEG)
                    .collect()
            }
        }
    }

    fn clip_arc(&self, center: P2, radius: f64, from: f64, sweep: f64, depth: f64) -> Vec<Path2> {
        let full = Path2::Arc {
            center,
            radius,
            from,
            sweep,
        };
        if !radius.is_finite() || radius <= MIN_SEG || sweep.abs() <= EPS {
            return vec![full];
        }
        let query = Box2 {
            low: center.shift(-radius, -radius),
            high: center.shift(radius, radius),
        };
        let mut active = ActiveBuf::new();
        self.set.query_masks(query, depth, None, &mut active);
        if active.is_empty() {
            return vec![full];
        }
        let pq = Box2 {
            low: query.low.shift(-EPS, -EPS),
            high: query.high.shift(EPS, EPS),
        };
        let mut stops = StopsBuf::new();
        let active_slice = active.as_slice();
        for &mi in active_slice {
            if let Some(mask) = self.set.masks.get(mi) {
                self.set.visit_edges(mask, pq, |e| {
                    arc_seg_hits((center, radius, from, sweep), e.a, e.b, &mut stops);
                });
            }
        }
        let Some(kept) = self.collect_kept(&mut stops, active_slice, |t| full.at(t)) else {
            return vec![full];
        };
        kept.into_iter()
            .filter(|(t0, t1)| (t1 - t0) * sweep.abs() * radius > MIN_SEG)
            .map(|(t0, t1)| Path2::Arc {
                center,
                radius,
                from: sweep.mul_add(t0, from),
                sweep: sweep * (t1 - t0),
            })
            .collect()
    }
}

fn group_cuts(
    cut: &[(usize, Vec<Loop>)],
    (main_plane, local): (Option<Plane>, &[(Plane, Piece)]),
    camera: &Camera,
) -> Vec<Group> {
    let mut grouped: Vec<Group> = Vec::new();
    let mut index: HashMap<(usize, i64), usize> = HashMap::new();
    for (body_idx, found) in cut {
        for ring in found {
            let poly = sampled(ring, BOW_STEPS);
            if poly.len() < 3 {
                continue;
            }
            let Some(depth) = cut_depth(&poly, main_plane, local, camera) else {
                continue;
            };
            let key = (*body_idx, bucket(depth));
            if let Some(group) = index.get(&key).and_then(|&slot| grouped.get_mut(slot)) {
                group.polys.push(poly);
                continue;
            }
            index.insert(key, grouped.len());
            grouped.push(Group {
                depth,
                polys: vec![poly],
            });
        }
    }
    grouped
}

fn bucket(depth: f64) -> i64 {
    let scaled = (depth * 100.0).round();
    if !scaled.is_finite() {
        return 0;
    }
    let bits = scaled.clamp(-9e18, 9e18).to_bits();
    let neg = (bits >> 63) != 0;
    let exp_bits = (bits >> 52) & 0x7ff;
    if exp_bits < 1023 {
        return 0;
    }
    let Ok(exp) = u32::try_from(exp_bits) else {
        return 0;
    };
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let mag = if exp <= 1075 {
        mant >> (1075 - exp)
    } else if exp < 1086 {
        mant << (exp - 1075)
    } else {
        return if neg { i64::MIN } else { i64::MAX };
    };
    let Ok(val) = i64::try_from(mag) else {
        return if neg { i64::MIN } else { i64::MAX };
    };
    if neg { -val } else { val }
}

fn cut_depth(
    poly: &[P2],
    main_plane: Option<Plane>,
    local: &[(Plane, Piece)],
    camera: &Camera,
) -> Option<f64> {
    if !local.is_empty() {
        let count = u32::try_from(poly.len()).ok()?;
        let (sx, sy) = poly
            .iter()
            .fold((0.0, 0.0), |(ax, ay), p| (ax + p.x, ay + p.y));
        let centroid = P2::new(sx / f64::from(count), sy / f64::from(count));
        if let Some((plane, _)) = local.iter().find(|(_, piece)| piece.holds(centroid)) {
            return Some(camera.toward.dot(plane.at));
        }
        if let Some((plane, _)) = local
            .iter()
            .find(|(_, piece)| poly.iter().any(|p| piece.holds(*p)))
        {
            return Some(camera.toward.dot(plane.at));
        }
        if let Some((plane, _)) = local.iter().find(|(_, piece)| {
            piece.reach().is_some_and(|b| {
                centroid.x >= b.low.x - 5.0
                    && centroid.x <= b.high.x + 5.0
                    && centroid.y >= b.low.y - 5.0
                    && centroid.y <= b.high.y + 5.0
            })
        }) {
            return Some(camera.toward.dot(plane.at));
        }
    }
    main_plane.map(|plane| camera.toward.dot(plane.at))
}

fn whole_mask(leaf: &arc_solid::Leaf, camera: &Camera) -> Option<(f64, Option<P2>, Box2, Vec<P2>)> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    if *sweep < TAU - SIDE_ON {
        return None;
    }
    let axis = leaf.pose.x.unit();
    if axis.dot(camera.toward).abs() >= SIDE_ON {
        return None;
    }
    let (low, high) = outline.bounds();
    let r = high.1;
    if !(low.0.is_finite() && high.0.is_finite() && r.is_finite() && r > MIN_SEG) {
        return None;
    }
    let side = camera.toward.cross(axis).unit();
    let origin = leaf.pose.at;
    let p00 = camera.flat(origin + axis * low.0 - side * r);
    let p10 = camera.flat(origin + axis * high.0 - side * r);
    let p11 = camera.flat(origin + axis * high.0 + side * r);
    let p01 = camera.flat(origin + axis * low.0 + side * r);
    let poly = vec![p00, p10, p11, p01];
    let box2 = Box2::around(poly.iter().copied())?;
    let a2 = camera.flat(origin + axis * low.0);
    let b2 = camera.flat(origin + axis * high.0);
    let axis_2d = (a2.to(b2) > EPS).then(|| a2.way(b2));
    Some((camera.toward.dot(origin) - r, axis_2d, box2, poly))
}

fn path_box(path: &Path2) -> Option<Box2> {
    Box2::around((0..=24).map(|i| path.at(f64::from(i) / 24.0)))
}

fn seg_hit(a: P2, b: P2, c: P2, d: P2) -> Option<f64> {
    let (rx, ry) = (b.x - a.x, b.y - a.y);
    let (sx, sy) = (d.x - c.x, d.y - c.y);
    let denom = rx.mul_add(sy, -(ry * sx));
    if denom.abs() <= 1e-12 {
        return None;
    }
    let (qx, qy) = (c.x - a.x, c.y - a.y);
    let t = qx.mul_add(sy, -(qy * sx)) / denom;
    let u = qx.mul_add(ry, -(qy * rx)) / denom;
    (t > EPS && t < 1.0 - EPS && (-EPS..=1.0 + EPS).contains(&u)).then_some(t)
}

fn arc_seg_hits(arc: (P2, f64, f64, f64), a: P2, b: P2, stops: &mut StopsBuf) {
    let (center, radius, from, sweep) = arc;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (fx, fy) = (a.x - center.x, a.y - center.y);
    let qa = dx.mul_add(dx, dy * dy);
    if qa <= 1e-12 {
        return;
    }
    let qb = 2.0 * fx.mul_add(dx, fy * dy);
    let qc = fx.mul_add(fx, fy * fy) - radius * radius;
    let disc = qb.mul_add(qb, -(4.0 * qa * qc));
    if disc < 0.0 {
        return;
    }
    let sqrt_d = disc.sqrt();
    let sign = sweep.signum();
    let span = sweep.abs();
    for u in [(-qb - sqrt_d) / (2.0 * qa), (-qb + sqrt_d) / (2.0 * qa)] {
        if !(-EPS..=1.0 + EPS).contains(&u) {
            continue;
        }
        let p = a.mix(b, u);
        let ang = (p.y - center.y).atan2(p.x - center.x);
        let rel = ((ang - from) * sign).rem_euclid(TAU);
        let t = rel / span;
        if t > EPS && t < 1.0 - EPS {
            stops.push(t);
        }
    }
}

#[cfg(test)]
#[path = "clip.test.rs"]
mod tests;
