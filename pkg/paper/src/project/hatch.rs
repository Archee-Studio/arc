pub(crate) mod clear;
pub(crate) mod etch;
mod tone;

use arc_kernel::solid::{Body, Leaf, Shade, Shape, V3};
use arc_machine::{Node, Value};

pub(crate) use crate::project::hatch::tone::color_views;

use crate::ink::flat::P2;
pub(crate) use crate::ink::norm::{
    HATCH_RING, HATCH_SOFT, SOFT_SOLID, SOLID,
};
pub(crate) use crate::ink::paper::Hatch;
pub(crate) use crate::project::part::axle::{Axle, best};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::section::Loop;
pub(crate) use crate::project::view::share::share;
pub(crate) use crate::project::view::sight::{Plane, glimpse};

const THIN: f64 = 4.0;
const NEAR: f64 = 0.5;
const LIP_SEAL_DEPTH: f64 = 4.0;

pub(crate) fn offset_planes(seats: &[(V3, V3)], toward: V3) -> Vec<Plane> {
    let mut offsets: Vec<f64> = Vec::new();
    for (at, way) in seats {
        if way.dot(toward).abs() >= 1e-6 {
            continue;
        }
        let d = at.dot(toward);
        if offsets.iter().all(|known| (known - d).abs() >= NEAR) {
            offsets.push(d);
        }
    }
    offsets
        .into_iter()
        .map(|d| Plane {
            at: toward * d,
            toward,
        })
        .collect()
}

pub(crate) fn opened(bodies: &[Body], names: Vec<String>, seats: &[(V3, V3)]) -> Vec<String> {
    let cameras: Vec<Camera> = names.iter().filter_map(|n| Camera::named(n)).collect();
    let shades: Vec<(&Camera, Shade<'_>)> = cameras
        .iter()
        .map(|camera| (camera, Shade::new(bodies, camera.toward)))
        .collect();
    let numbered: Vec<(usize, &Body)> = bodies.iter().enumerate().collect();
    let shown = share(&numbered, |(index, body)| {
        let seen = |(camera, shade): &(&Camera, Shade<'_>)| {
            !glimpse(*index, body, shade, camera).spots.is_empty()
        };
        shades.iter().any(seen)
    });
    let buried = || {
        let pairs = bodies.iter().zip(&shown).filter(|(_, shown)| !**shown);
        pairs.filter_map(|(body, _)| body.bounds())
    };
    let planes_for = |toward: V3| {
        let mut planes = vec![Plane {
            at: V3::default(),
            toward,
        }];
        for plane in offset_planes(seats, toward) {
            if planes
                .iter()
                .all(|known| (known.at - plane.at).dot(toward).abs() >= NEAR)
            {
                planes.push(plane);
            }
        }
        planes
    };
    let cuts = |toward: V3| {
        let planes = planes_for(toward);
        buried().any(|bounds| planes.iter().any(|plane| plane.holds(&bounds)))
    };
    let seated = |toward: V3| {
        let planes = planes_for(toward);
        let flat = |(at, way): &(V3, V3)| {
            way.dot(toward).abs() < 1e-6
                && planes
                    .iter()
                    .any(|plane| (*at - plane.at).dot(toward).abs() < NEAR)
        };
        seats.iter().any(flat)
    };
    let front = cuts(V3::Y) || seated(V3::Y);
    let top = buried().any(|bounds| {
        let held = |toward: V3| {
            let planes = planes_for(toward);
            planes.iter().any(|plane| plane.holds(&bounds))
        };
        held(V3::Z) && !held(V3::Y)
    }) || (!front && seated(V3::Z));
    let swap = |name: String| match name.as_str() {
        "front" if front => "section".to_owned(),
        "top" if top => "section_top".to_owned(),
        _ => name,
    };
    names.into_iter().map(swap).collect()
}

pub(crate) fn more(names: &[&str], seats: &[(V3, V3)], axles: &[Axle]) -> Option<String> {
    let mut turned: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();
    crate::project::part::axle::turned(&mut turned, axles, &mut Vec::new());
    let names: Vec<&str> = turned.iter().map(String::as_str).collect();
    let plane = |name: &str| Camera::named(name).map(|camera| best(axles, camera.toward).0);
    let candidate_planes = |name: &str| -> Vec<Plane> {
        let Some(camera) = Camera::named(name) else {
            return Vec::new();
        };
        let mut planes = vec![best(axles, camera.toward).0];
        for extra in offset_planes(seats, camera.toward) {
            if planes
                .iter()
                .all(|known| (known.at - extra.at).dot(camera.toward).abs() >= NEAR)
            {
                planes.push(extra);
            }
        }
        planes
    };
    let holds = |plane: &Plane, (at, way): &(V3, V3)| {
        (*at - plane.at).dot(plane.toward).abs() < NEAR && way.dot(plane.toward).abs() < 1e-6
    };
    let cuts: Vec<Plane> = names
        .iter()
        .filter(|name| name.starts_with("section") || **name == "half")
        .filter_map(|name| plane(name))
        .collect();
    let open: Vec<&(V3, V3)> = seats
        .iter()
        .filter(|seat| !cuts.iter().any(|cut| holds(cut, seat)))
        .collect();
    let taken = |name: &str| match name {
        "section_top" => names.contains(&"top"),
        _ => false,
    };
    ["section", "section_top"]
        .into_iter()
        .filter(|name| !taken(name))
        .filter_map(|name| {
            let planes = candidate_planes(name);
            let first = planes.first()?;
            let fresh = cuts
                .iter()
                .all(|cut| cut.toward.dot(first.toward).abs() < 0.999);
            let count = open
                .iter()
                .filter(|seat| planes.iter().any(|plane| holds(plane, seat)))
                .count();
            (fresh && count > 0).then_some((count, name))
        })
        .max_by_key(|(count, _)| *count)
        .map(|(_, name)| name.to_owned())
}

fn room(leaf: &Leaf) -> f64 {
    let V3 { x, y, z } = leaf.shape.bounds().size();
    x * y * z
}

fn deep(leaf: &Leaf, toward: V3) -> Option<(f64, f64)> {
    let V3 { x, y, z } = leaf.shape.bounds().size();
    let pose = &leaf.pose;
    let ways = [
        (pose.x, x, y.min(z)),
        (pose.y, y, x.min(z)),
        (pose.z, z, x.min(y)),
    ];
    let mut along = ways
        .into_iter()
        .filter(|(way, ..)| way.dot(toward).abs() > 0.999);
    along.next().map(|(_, deep, least)| (deep, least))
}

pub(crate) fn ribs(root: &Node, bodies: &[Body], plane: Option<Plane>) -> Vec<String> {
    let Some(plane) = plane.filter(|plane| plane.toward.z.abs() < 0.5) else {
        return Vec::new();
    };
    let shown = |leaf: &Leaf| {
        let path = leaf.path.split('#').next().unwrap_or("");
        let node = path.get(root.path.len() + 1..).and_then(|p| root.find(p));
        node.and_then(|node| node.hint("cad", "hatch"))
            .and_then(Value::flag)
            == Some(true)
    };
    let mut out = Vec::new();
    for body in bodies {
        let solid = || body.leaves.iter().filter(|leaf| !leaf.cut && !leaf.fill);
        for leaf in solid().filter(|leaf| matches!(leaf.shape, Shape::Extrude { .. })) {
            let Some((own, least)) = deep(leaf, plane.toward) else {
                continue;
            };
            let host = |other: &Leaf| {
                room(other) > room(leaf)
                    && other.bounds.meets(&leaf.bounds, NEAR)
                    && deep(other, plane.toward).is_none_or(|(deep, _)| deep > 2.0 * own)
            };
            let pierced = body.leaves.iter().any(|cut| {
                cut.cut
                    && matches!(cut.shape, Shape::Turn { .. })
                    && cut.pose.x.dot(plane.toward).abs() > 0.999
                    && cut.bounds.meets(&leaf.bounds, -NEAR)
            });
            let held = plane.holds(&leaf.bounds) && own * THIN <= least;
            if held && !pierced && solid().any(host) && !shown(leaf) {
                out.push(leaf.path.clone());
            }
        }
    }
    out
}

const BY_SIZE: [(f64, f64); 6] = [
    (6.0, 0.4),
    (16.0, 0.6),
    (60.0, 0.9),
    (120.0, 1.1),
    (200.0, 1.35),
    (320.0, 1.5),
];

pub(crate) fn by_size(wide: f64) -> f64 {
    let first = BY_SIZE.first().map_or(1.0, |own| own.1);
    let last = BY_SIZE.last().map_or(1.0, |own| own.1);
    if BY_SIZE.first().is_some_and(|own| wide <= own.0) {
        return first;
    }
    let between = BY_SIZE.iter().zip(BY_SIZE.iter().skip(1));
    let mut steps = between.filter(|(_, high)| wide <= high.0);
    steps.next().map_or(last, |(low, high)| {
        (high.1 - low.1).mul_add((wide - low.0) / (high.0 - low.0), low.1)
    })
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tone {
    pub(crate) body: usize,
    pub(crate) step: usize,
    wide: f64,
    least: f64,
    cross: bool,
    ring: bool,
}

impl Tone {
    pub(crate) fn all(cut: Vec<(usize, Vec<Loop>)>) -> Vec<(Self, Vec<Loop>)> {
        cut.into_iter().map(|(body, loops)| (Self { body, step: body, wide: f64::MAX, least: f64::MAX, cross: false, ring: false }, loops)).collect()
    }
    pub(crate) fn fine(self, sheet: f64) -> f64 {
        if self.cross { HATCH_SOFT } else if self.ring { HATCH_RING } else { by_size(self.wide * sheet) }
    }

    pub(crate) fn hatches(
        self,
        loops: Vec<Loop>,
        (scale, sheet, gap): (f64, f64, f64),
    ) -> Vec<Hatch> {
        if loops.is_empty() {
            return Vec::new();
        }
        let (turn, ratio, phase) = tone::palette(self.step);
        let turn = if self.fine(sheet) < 1.0 { std::f64::consts::FRAC_PI_4.copysign(turn) } else { turn };
        let gap = gap * self.fine(sheet) * ratio;
        let rule = if self.cross {
            tone::ThinRule::Section { hydraulic: SOFT_SOLID, min_depth: LIP_SEAL_DEPTH * scale }
        } else {
            tone::ThinRule::Plate { limit: SOLID, least: self.least * scale, wide: self.wide * scale }
        };
        let (thin, thick) = tone::split_thin(loops, rule);
        let mut out = Vec::new();
        if !thin.is_empty() {
            out.push(Hatch { loops: thin, turn, gap: 0.0, cross: false, phase: 0.0, origin: P2::default() });
        }
        if !thick.is_empty() {
            let kind = if self.cross { tone::HatchKind::Soft } else if self.ring { tone::HatchKind::Ring } else { tone::HatchKind::Metal };
            let parts = if kind == tone::HatchKind::Ring {
                let (o, i) = split_ring_loops(thick, self.wide * scale);
                vec![(o, turn), (i, -turn)]
            } else { vec![(thick, turn)] };
            for (part, t) in parts.into_iter().filter(|(p, _)| !p.is_empty()) {
                for (group_loops, group_gap) in tone::group_gaps(part, gap, kind) {
                    let phase = edge_phase(&group_loops, t, group_gap, phase);
                    out.push(Hatch { loops: group_loops, turn: t, gap: group_gap, cross: self.cross, phase, origin: P2::default() });
                }
            }
        }
        out
    }
}

fn ring_poly(pts: &Loop) -> Vec<P2> {
    let mut r = pts.clone();
    if let Some(f) = pts.first().copied() { r.push(f); }
    tone::bows(&r).flat_map(|b| {
        let n: u32 = if matches!(b, tone::Path2::Line(..)) { 1 } else { 16 };
        (0..n).map(move |i| b.at(f64::from(i) / f64::from(n)))
    }).collect()
}

fn poly_has(p: P2, poly: &[P2]) -> bool {
    poly.iter().zip(poly.iter().cycle().skip(1)).fold(false, |h, (a, b)| {
        h ^ ((a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x))
    })
}

fn split_ring_loops(loops: Vec<Loop>, d_max: f64) -> (Vec<Loop>, Vec<Loop>) {
    if loops.len() < 2 { return (loops, Vec::new()); }
    let meta: Vec<_> = loops.iter().map(|lp| {
        let poly = ring_poly(lp);
        let box2 = tone::Box2::around(poly.iter().copied());
        (poly, box2, tone::loop_metrics(lp).0.abs())
    }).collect();
    let depths: Vec<usize> = meta.iter().enumerate().map(|(i, inn)| {
        let (Some(ib), Some(pr)) = (inn.1, inn.0.first()) else { return 0 };
        meta.iter().enumerate().filter(|(j, out)| *j != i && out.2 > inn.2 + 1e-9
            && out.1.is_some_and(|ob| ib.low.x <= ob.high.x + 1e-6 && ob.low.x <= ib.high.x + 1e-6
                && ib.low.y <= ob.high.y + 1e-6 && ob.low.y <= ib.high.y + 1e-6)
            && poly_has(*pr, &out.0)).count()
    }).collect();
    let mut is_in = vec![false; loops.len()];
    if depths.iter().any(|d| *d >= 2) {
        for (s, d) in is_in.iter_mut().zip(&depths) { *s = (*d / 2) % 2 == 1; }
    } else {
        let pts: Vec<_> = meta.iter().zip(&depths).enumerate().filter_map(|(i, ((_, b, _), d))| {
            let b = (*b).filter(|_| d.is_multiple_of(2))?;
            Some((i, P2::new(f64::midpoint(b.low.x, b.high.x), f64::midpoint(b.low.y, b.high.y)), b))
        }).collect();
        if pts.len() >= 2
            && let Some((span, ca, cb)) = pts.iter().enumerate()
                .flat_map(|(a, (_, ca, _))| pts.iter().skip(a + 1).map(move |(_, cb, _)| (ca.to(*cb), *ca, *cb)))
                .max_by(|x, y| x.0.total_cmp(&y.0))
            && span > 1e-6
        {
            let u = P2::new((cb.x - ca.x) / span, (cb.y - ca.y) / span);
            let proj: Vec<f64> = pts.iter().map(|(_, c, _)| c.x.mul_add(u.x, c.y * u.y)).collect();
            let mid = f64::midpoint(proj.iter().copied().fold(f64::MAX, f64::min), proj.iter().copied().fold(f64::MIN, f64::max));
            let rs: Vec<f64> = proj.iter().map(|p| (p - mid).abs()).collect();
            let (lo, hi) = rs.iter().copied().fold((f64::MAX, f64::MIN), |(a, b), r| (a.min(r), b.max(r)));
            if hi - lo > 0.05 * span {
                let cut = f64::midpoint(lo, hi);
                for ((i, ..), r) in pts.iter().zip(&rs) {
                    if let Some(s) = is_in.get_mut(*i) { *s = *r < cut; }
                }
            } else if pts.len() == 2 && d_max.is_finite() && d_max > 0.0
                && let Some(un) = pts.iter().map(|(_, _, b)| *b).reduce(tone::Box2::joined)
                && (un.high.x - un.low.x).mul_add(u.x.abs(), (un.high.y - un.low.y) * u.y.abs()) < 0.55 * d_max
                && let Some((i, ..)) = pts.get(1)
                && let Some(s) = is_in.get_mut(*i)
            { *s = true; }
        }
    }
    let (out, inn): (Vec<_>, Vec<_>) = loops.into_iter().zip(is_in).partition(|(_, f)| !f);
    (out.into_iter().map(|(l, _)| l).collect(), inn.into_iter().map(|(l, _)| l).collect())
}

fn edge_phase(loops: &[Loop], turn: f64, gap: f64, phase: f64) -> f64 {
    let (sin, cos) = turn.sin_cos();
    let along = |p: crate::ink::flat::P2| -p.x * sin + p.y * cos;
    let mut best: Option<(f64, f64)> = None;
    for ring in loops {
        let next = ring.iter().cycle().skip(1);
        for ((a, bulge), (b, _)) in ring.iter().zip(next) {
            let long = a.to(*b);
            let flat = (b.x - a.x) * -sin + (b.y - a.y) * cos;
            if *bulge != 0.0 || long < 3.0 * gap || flat.abs() > 1e-3 * long {
                continue;
            }
            let off = (along(*a) - phase * gap).rem_euclid(gap);
            let near = off.min(gap - off);
            if near > 0.03 * gap && near < 0.3 * gap && best.is_none_or(|(_, len)| long > len) {
                best = Some((off, long));
            }
        }
    }
    best.map_or(phase, |(off, _)| phase + off / gap)
}

fn non_empty_material(n: &Node) -> Option<&str> {
    n.fact("material")
        .and_then(Value::text)
        .filter(|t| !t.trim().is_empty())
}

fn material_text(root: &Node, body: &Body) -> Option<String> {
    let mut node = root;
    let start = root.path.len() + 1;
    let mut mat = non_empty_material(node);
    for step in body.path.get(start..).unwrap_or("").split('.') {
        let name = step.split('#').next().unwrap_or("");
        let Some(next) = node.nodes.iter().find(|child| child.name == name) else {
            break;
        };
        node = next;
        if let Some(own) = non_empty_material(node) {
            mat = Some(own);
        }
    }
    mat.map(str::to_lowercase)
}

fn is_soft_material(root: &Node, body: &Body) -> bool {
    is_gasket_material(root, body) || material_text(root, body).is_some_and(|l| l.contains("copper"))
}

pub(crate) fn is_gauze_material(root: &Node, body: &Body) -> bool {
    material_text(root, body).is_some_and(|l| ["gauze", "wire cloth", "wire mesh"].iter().any(|w| l.contains(w)))
}
pub(crate) fn is_gasket_material(root: &Node, body: &Body) -> bool {
    material_text(root, body).is_some_and(|l| ["nbr", "rubber", "cao su", "felt", "phớt", "gioăng", "gasket", "ptfe", "viton", "fkm", "epdm", "silicone", "plastic", "nylon", "pom"].iter().any(|w| l.contains(w)))
}

pub(crate) fn has_open_hint(root: &Node) -> bool {
    if matches!(
        crate::layout::rules::wrap::sheet_hint(root, "open"),
        Some(Value::Flag(false))
    ) {
        return false;
    }
    root.walk().any(|node| {
        node.hint("cad", "open")
            .is_some_and(|value| !matches!(value, Value::Flag(false)))
    })
}

pub(crate) fn suppress_extra(root: &Node, names: &[&str], auto: Option<bool>) -> bool {
    if auto == Some(true) || names.len() < 3 {
        return false;
    }
    let has_section = names
        .iter()
        .any(|name| name.starts_with("section") || *name == "half");
    if !has_section {
        return false;
    }
    has_open_hint(root) || (names.contains(&"front") && names.contains(&"section_front"))
}

pub(crate) fn extra(
    root: &Node,
    bodies: &[Body],
    fits: &[crate::layout::sheet::Size],
    named: Option<&[&str]>,
) -> Option<String> {
    let names = named.filter(|n| !n.is_empty())?;
    let auto = crate::layout::rules::wrap::sheet_hint(root, "auto").and_then(Value::flag);
    let free = crate::layout::rules::wrap::sheet_hint(root, "section_path").is_none()
        && auto != Some(false);
    if !free || fits.is_empty() || suppress_extra(root, names, auto) {
        return None;
    }
    more(
        names,
        &crate::project::part::mate::axes(fits),
        &crate::project::part::axle::axles(bodies),
    )
}

pub(crate) fn keep_extra(root: &Node, first: f64, more: f64) -> bool {
    let views = crate::layout::rules::wrap::sheet_hint(root, "views").and_then(|v| match v {
        Value::List(items) => items.iter().map(Value::text).collect::<Option<Vec<_>>>(),
        _ => None,
    });
    let has_open = has_open_hint(root);
    let explicit = views.is_some_and(|names| {
        names.len() >= 3
            && names
                .iter()
                .any(|n| n.starts_with("section") || *n == "half")
    });
    !(explicit && has_open && more * 1.5 <= first + 1e-9)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Loop {
        vec![(P2::new(x0, y0), 0.0), (P2::new(x1, y0), 0.0), (P2::new(x1, y1), 0.0), (P2::new(x0, y1), 0.0)]
    }
    #[test]
    fn ring_inner_outer_opposite_angles() {
        let t = Tone { body: 0, step: 0, wide: 80.0, least: 17.0, cross: false, ring: true };
        let h = t.hatches(vec![rect(-8.0, 29.0, 8.0, 36.0), rect(-8.0, 17.5, 8.0, 23.0), rect(-8.0, -23.0, 8.0, -17.5), rect(-8.0, -36.0, 8.0, -29.0)], (1.0, 1.0, 3.0));
        assert_eq!(h.len(), 2);
        assert!((h.first().map_or(0.0, |x| x.turn) + h.get(1).map_or(0.0, |x| x.turn)).abs() < 1e-9);
        assert_eq!(h.first().map_or(0, |x| x.loops.len()), 2);
        assert_eq!(h.get(1).map_or(0, |x| x.loops.len()), 2);
        let e = t.hatches(vec![rect(-40.0, -40.0, 40.0, 40.0), rect(-32.0, -32.0, 32.0, 32.0), rect(-24.0, -24.0, 24.0, 24.0), rect(-17.5, -17.5, 17.5, 17.5)], (1.0, 1.0, 3.0));
        assert_eq!(e.len(), 2);
        assert!((e.first().map_or(0.0, |x| x.turn) + e.get(1).map_or(0.0, |x| x.turn)).abs() < 1e-9);
        let half = t.hatches(vec![rect(-8.0, 29.0, 8.0, 36.0), rect(-8.0, 17.5, 8.0, 23.0)], (1.0, 1.0, 3.0));
        assert_eq!(half.len(), 2);
        let outer_only = t.hatches(vec![rect(-8.0, 29.0, 8.0, 36.0), rect(-8.0, -36.0, 8.0, -29.0)], (1.0, 1.0, 3.0));
        assert_eq!(outer_only.len(), 1);
    }
}
