mod extrude;

use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Shape};

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, sampled};
use crate::project::view::camera::Camera;
use crate::project::view::detail::sifted;
use crate::project::view::open::Piece;
use crate::project::view::section::Loop;
use crate::project::view::sight::{Plane, Trace};

const DEPTH_EPS: f64 = 0.5;
const EPS: f64 = 1e-6;
const MIN_SEG: f64 = 0.05;
const BOW_STEPS: u32 = 32;
const PARALLEL_AXIS: f64 = 0.99;
const SIDE_ON: f64 = 1e-3;

struct Group {
    body: usize,
    bucket: i64,
    depth: f64,
    polys: Vec<Vec<P2>>,
}

struct Mask {
    depth: f64,
    polys: Vec<Vec<P2>>,
    axis: Option<P2>,
    box2: Box2,
    front: bool,
    solid: bool,
}

impl Mask {
    fn hides(&self, depth: f64) -> bool {
        if self.front {
            depth > self.depth + DEPTH_EPS
        } else {
            self.depth > depth + DEPTH_EPS
        }
    }
}

pub(crate) struct Clip {
    masks: Vec<Mask>,
    traces: Vec<Trace>,
    cut: Vec<usize>,
    strict: bool,
}

impl Clip {
    pub(crate) const fn empty() -> Self {
        Self {
            masks: Vec::new(),
            traces: Vec::new(),
            cut: Vec::new(),
            strict: false,
        }
    }

    pub(crate) const fn strict_holes(&self) -> bool {
        self.strict
    }

    pub(crate) fn knowing(self, traces: &[Trace], cut: &[(usize, Vec<Loop>)]) -> Self {
        Self {
            traces: traces.to_vec(),
            cut: cut.iter().map(|(index, _)| *index).collect(),
            ..self
        }
    }

    pub(crate) fn is_cut(&self, index: usize) -> bool {
        self.cut.contains(&index)
    }

    pub(crate) fn in_cut_mask(&self, p: P2) -> bool {
        self.masks
            .iter()
            .any(|m| !m.front && !m.solid && m.axis.is_none() && in_mask(m, p))
    }

    pub(crate) fn drawn_of(&self, index: usize, body: &Body) -> Option<Vec<Stroke>> {
        if self.traces.is_empty() || self.cut.contains(&index) {
            return None;
        }
        let own = self.traces.iter().filter(|(name, _)| **name == *body.path);
        let stroke = |(_, path): &Trace| Stroke {
            ink: Ink::Outline,
            path: path.clone(),
        };
        Some(own.map(stroke).collect())
    }

    pub(crate) fn build(
        bodies: &[Body],
        keep: &[bool],
        cut: &[(usize, Vec<Loop>)],
        (main_plane, local): (Option<Plane>, &[(Plane, Piece)]),
        camera: &Camera,
    ) -> Self {
        Self::build_styled(bodies, keep, cut, (main_plane, local), camera, false)
    }

    pub(crate) fn build_styled(
        bodies: &[Body],
        keep: &[bool],
        cut: &[(usize, Vec<Loop>)],
        (main_plane, local): (Option<Plane>, &[(Plane, Piece)]),
        camera: &Camera,
        with_extrude: bool,
    ) -> Self {
        if cut.is_empty() {
            return Self::empty();
        }
        let mut masks = Vec::new();
        let mut grouped: Vec<Group> = Vec::new();
        for (body_idx, found) in cut {
            for ring in found {
                let poly = sampled(ring, BOW_STEPS);
                if poly.len() < 3 {
                    continue;
                }
                let Some(depth) = cut_depth(&poly, main_plane, local, camera) else {
                    continue;
                };
                let mark = bucket(depth);
                if let Some(group) = grouped
                    .iter_mut()
                    .find(|g| g.body == *body_idx && g.bucket == mark)
                {
                    group.polys.push(poly);
                } else {
                    grouped.push(Group {
                        body: *body_idx,
                        bucket: mark,
                        depth,
                        polys: vec![poly],
                    });
                }
            }
        }
        for group in grouped {
            if let Some(box2) = Box2::around(group.polys.iter().flatten().copied()) {
                let own = |plane: Plane| (camera.toward.dot(plane.at) - group.depth).abs() < EPS;
                if !main_plane.is_some_and(own) {
                    masks.push(Mask {
                        depth: group.depth,
                        polys: group.polys.clone(),
                        axis: None,
                        box2,
                        front: true,
                        solid: false,
                    });
                }
                masks.push(Mask {
                    depth: group.depth,
                    polys: group.polys,
                    axis: None,
                    box2,
                    front: false,
                    solid: false,
                });
            }
        }
        for (body, is_kept) in bodies.iter().zip(keep) {
            if !*is_kept {
                continue;
            }
            for leaf in body.leaves.iter().filter(|l| !l.cut && !l.fill) {
                if let Some(mask) = whole_mask(leaf, camera, with_extrude) {
                    masks.push(mask);
                }
            }
        }
        Self {
            masks,
            strict: with_extrude,
            ..Self::empty()
        }
    }

    pub(crate) fn clip_line(&self, a: P2, b: P2, depth: f64) -> Option<Vec<(P2, P2)>> {
        self.clip_line_by(a, b, depth, false)
    }

    fn clip_line_by(&self, a: P2, b: P2, depth: f64, through: bool) -> Option<Vec<(P2, P2)>> {
        if self.masks.is_empty() || a.to(b) <= MIN_SEG {
            return None;
        }
        let query = Box2::around([a, b])?;
        let dir = a.way(b);
        let active: Vec<&Mask> = self
            .masks
            .iter()
            .filter(|m| {
                m.hides(depth)
                    && m.box2.meets(query)
                    && (!through || m.front || m.axis.is_some() || m.solid)
                    && m.axis.is_none_or(|ax| ax.dot(dir).abs() < PARALLEL_AXIS)
            })
            .collect();
        if active.is_empty() {
            return None;
        }
        let mut stops = vec![0.0, 1.0];
        for mask in &active {
            for poly in &mask.polys {
                for (c, d) in poly_edges(poly) {
                    if let Some(t) = seg_hit(a, b, c, d) {
                        stops.push(t);
                    }
                }
            }
        }
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|s, t| (*s - *t).abs() < EPS);
        let mut kept: Vec<(f64, f64)> = Vec::new();
        let mut any_dropped = false;
        for pair in stops.windows(2) {
            let [t0, t1] = *pair else { continue };
            if t1 - t0 <= EPS {
                continue;
            }
            let mid = a.mix(b, f64::midpoint(t0, t1));
            if active.iter().any(|mask| in_mask(mask, mid)) {
                any_dropped = true;
                continue;
            }
            match kept.last_mut() {
                Some(last) if (t0 - last.1).abs() < EPS => last.1 = t1,
                _ => kept.push((t0, t1)),
            }
        }
        if !any_dropped {
            return None;
        }
        let spans = kept
            .into_iter()
            .map(|(t0, t1)| (a.mix(b, t0), a.mix(b, t1)))
            .filter(|(p, q)| p.to(*q) > MIN_SEG)
            .collect();
        Some(spans)
    }

    pub(crate) fn through(
        &self,
        center: crate::project::view::lines::Center,
        depth: f64,
        out: &mut Vec<crate::project::view::lines::Center>,
    ) {
        use crate::project::view::lines::Center;
        match center {
            Center::Path(Path2::Line(p, q)) => match self.clip_line_by(p, q, depth, true) {
                None => out.push(Center::Path(Path2::Line(p, q))),
                Some(spans) => out.extend(
                    spans
                        .into_iter()
                        .map(|(u, v)| Center::Path(Path2::Poly(vec![u, v]))),
                ),
            },
            other => self.push(other, depth, None, out),
        }
    }

    pub(crate) fn push(
        &self,
        center: crate::project::view::lines::Center,
        depth: f64,
        arms: Option<[f64; 4]>,
        out: &mut Vec<crate::project::view::lines::Center>,
    ) {
        use crate::project::view::lines::Center;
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
                let any_cut = rays
                    .iter()
                    .any(|(u, v)| self.clip_line(*u, *v, depth).is_some());
                if !any_cut {
                    out.push(Center::Cross(p, arms));
                    return;
                }
                for (u, v) in rays {
                    match self.clip_line(u, v, depth) {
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
            Center::Thin(p, q) => match self.clip_line(p, q, depth) {
                None => out.push(Center::Thin(p, q)),
                Some(spans) => out.extend(spans.into_iter().map(|(u, v)| Center::Thin(u, v))),
            },
            Center::Path(path) => {
                out.extend(self.clip_path(&path, depth).into_iter().map(Center::Path));
            }
            Center::Hidden(path) => {
                out.extend(self.clip_path(&path, depth).into_iter().map(Center::Hidden));
            }
            other => out.push(other),
        }
    }

    pub(crate) fn clip_path(&self, path: &Path2, depth: f64) -> Vec<Path2> {
        if self.masks.is_empty() {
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
                let active: Vec<&Mask> = self
                    .masks
                    .iter()
                    .filter(|m| m.hides(depth) && m.box2.meets(query))
                    .collect();
                if active.is_empty() {
                    return vec![path.clone()];
                }
                let mut steps = 240_u32;
                let want = path.length() * 2.0;
                while f64::from(steps) < want && steps < 2048 {
                    steps += 120;
                }
                let open = |p: P2| !active.iter().any(|mask| in_mask(mask, p));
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
        let active: Vec<&Mask> = self
            .masks
            .iter()
            .filter(|m| m.hides(depth) && m.box2.meets(query))
            .collect();
        if active.is_empty() {
            return vec![full];
        }
        let mut stops = vec![0.0, 1.0];
        for mask in &active {
            for poly in &mask.polys {
                for (a, b) in poly_edges(poly) {
                    arc_seg_hits(center, radius, from, sweep, a, b, &mut stops);
                }
            }
        }
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|s, t| (*s - *t).abs() < EPS);
        let mut kept: Vec<(f64, f64)> = Vec::new();
        let mut any_dropped = false;
        for pair in stops.windows(2) {
            let [t0, t1] = *pair else { continue };
            if t1 - t0 <= EPS {
                continue;
            }
            let mid = full.at(f64::midpoint(t0, t1));
            if active.iter().any(|mask| in_mask(mask, mid)) {
                any_dropped = true;
                continue;
            }
            match kept.last_mut() {
                Some(last) if (t0 - last.1).abs() < EPS => last.1 = t1,
                _ => kept.push((t0, t1)),
            }
        }
        if !any_dropped {
            return vec![full];
        }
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

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "depth key is a finite millimeter coordinate scaled by 100"
)]
fn bucket(depth: f64) -> i64 {
    (depth * 100.0).round() as i64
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

fn whole_mask(leaf: &arc_kernel::solid::Leaf, camera: &Camera, with_extrude: bool) -> Option<Mask> {
    if with_extrude && let Some(ext) = extrude::build(leaf, camera) {
        return Some(Mask {
            depth: ext.depth,
            polys: ext.polys,
            axis: None,
            box2: ext.box2,
            front: false,
            solid: true,
        });
    }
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
    Some(Mask {
        depth: camera.toward.dot(origin) - r,
        polys: vec![poly],
        axis: axis_2d,
        box2,
        front: false,
        solid: false,
    })
}

fn path_box(path: &Path2) -> Option<Box2> {
    Box2::around((0..=24).map(|i| path.at(f64::from(i) / 24.0)))
}

fn poly_edges(poly: &[P2]) -> impl Iterator<Item = (P2, P2)> + '_ {
    poly.iter()
        .copied()
        .zip(poly.iter().copied().cycle().skip(1))
}

fn in_poly(poly: &[P2], p: P2) -> bool {
    let crossed = poly_edges(poly).filter(|(a, b)| {
        (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
    });
    crossed.count() % 2 == 1
}

fn in_mask(mask: &Mask, p: P2) -> bool {
    p.x >= mask.box2.low.x
        && p.x <= mask.box2.high.x
        && p.y >= mask.box2.low.y
        && p.y <= mask.box2.high.y
        && mask.polys.iter().filter(|poly| in_poly(poly, p)).count() % 2 == 1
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

fn arc_seg_hits(
    center: P2,
    radius: f64,
    from: f64,
    sweep: f64,
    a: P2,
    b: P2,
    stops: &mut Vec<f64>,
) {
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
