mod bevel;
mod front;
mod pcd;
mod pitch;
mod throat;

use std::collections::HashMap;
use std::f64::consts::TAU;

use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Box3, Leaf, Pose, Shape, V3};

pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::project::view::camera::Camera;
use crate::project::view::lines::{Center, Clip, Held};
use crate::project::view::sight::listed;
use crate::project::view::whole::Kind;

const END_ON: f64 = 0.999;
const SIDE_ON: f64 = 1e-4;
const PLANE_TOL: f64 = 0.05;
const RAD_TOL: f64 = 0.05;
const DEDUP_TOL: f64 = 0.2;
const SIDE_TOL: f64 = 0.5;
const MOSTLY: f64 = 0.7;

struct TurnAxis {
    body: usize,
    leaf: usize,
    origin: V3,
    axis: V3,
    ends: (V3, V3),
    mid: V3,
    radius: f64,
    span: f64,
    bounds: Box3,
}

struct TurnIndex<'a> {
    entries: Vec<TurnAxis>,
    by_prefix: HashMap<&'a str, Vec<usize>>,
}

struct Context<'a> {
    bodies: &'a [Body],
    camera: &'a Camera,
    held: Held,
    strokes: Option<&'a [Stroke]>,
    clip: Option<&'a Clip>,
    turns: TurnIndex<'a>,
    arcs: bool,
}

fn push_prefixes<'a>(map: &mut HashMap<&'a str, Vec<usize>>, path: &'a str, idx: usize) {
    let mut push = |key: &'a str| {
        let list = map.entry(key).or_default();
        if list.last().copied() != Some(idx) {
            list.push(idx);
        }
    };
    push(path);
    for (pos, ch) in path.char_indices() {
        if (ch == '.' || ch == '#')
            && let Some(prefix) = path.get(..pos)
        {
            push(prefix);
        }
    }
}

impl<'a> TurnIndex<'a> {
    fn build(bodies: &'a [Body]) -> Self {
        let mut entries = Vec::new();
        let mut by_prefix: HashMap<&'a str, Vec<usize>> = HashMap::new();
        for (body_idx, body) in bodies.iter().enumerate() {
            for (leaf_idx, leaf) in body.leaves.iter().enumerate() {
                if leaf.cut || leaf.fill {
                    continue;
                }
                let Some((x0, x1, radius)) = turn_leaf(leaf) else {
                    continue;
                };
                let idx = entries.len();
                let mid = leaf.pose.apply(V3::X * f64::midpoint(x0, x1));
                entries.push(TurnAxis {
                    body: body_idx,
                    leaf: leaf_idx,
                    origin: leaf.pose.at,
                    axis: leaf.pose.x.unit(),
                    ends: (leaf.pose.apply(V3::X * x0), leaf.pose.apply(V3::X * x1)),
                    mid,
                    radius,
                    span: (x1 - x0).abs(),
                    bounds: leaf.bounds,
                });
                push_prefixes(&mut by_prefix, body.path.as_str(), idx);
                push_prefixes(&mut by_prefix, leaf.path.as_str(), idx);
            }
        }
        Self { entries, by_prefix }
    }

    fn resolve(
        &self,
        node: &Node,
        pose: &Pose,
        local: Option<Box3>,
        radius: Option<f64>,
    ) -> Option<&TurnAxis> {
        let indices = self.by_prefix.get(node.path.as_str())?;
        let node_box = local.map(|box3| box3.moved(pose));
        let target = node_box.map_or(pose.at, |box3| box3.middle());
        let mut candidates: Vec<&TurnAxis> = match node_box {
            Some(box3) => indices
                .iter()
                .filter_map(|&idx| self.entries.get(idx))
                .filter(|entry| box_holds(&box3, entry.mid, 1.0))
                .collect(),
            None => Vec::new(),
        };
        if candidates.is_empty() {
            let nearest = indices
                .iter()
                .filter_map(|&idx| self.entries.get(idx))
                .min_by(|a, b| (a.mid - target).size().total_cmp(&(b.mid - target).size()));
            if let Some(nearest) = nearest {
                let min_dist = (nearest.mid - target).size();
                candidates = indices
                    .iter()
                    .filter_map(|&idx| self.entries.get(idx))
                    .filter(|entry| {
                        entry.body == nearest.body || (entry.mid - target).size() <= min_dist + 1.0
                    })
                    .collect();
            }
        }
        if let Some(r) = radius {
            let tol = (r * 0.25).max(5.0);
            let matched = candidates
                .iter()
                .copied()
                .filter(|entry| (entry.radius - r).abs() <= tol)
                .min_by(|a, b| {
                    let da = (a.radius - r).abs();
                    let db = (b.radius - r).abs();
                    let close = if (da - db).abs() <= 1e-6 {
                        std::cmp::Ordering::Equal
                    } else {
                        da.total_cmp(&db)
                    };
                    close
                        .then_with(|| (b.radius >= r).cmp(&(a.radius >= r)))
                        .then_with(|| a.span.total_cmp(&b.span))
                });
            if matched.is_some() {
                return matched;
            }
        }
        candidates.into_iter().max_by(|a, b| {
            a.radius
                .total_cmp(&b.radius)
                .then_with(|| a.span.total_cmp(&b.span))
        })
    }
}

fn box_holds(box3: &Box3, p: V3, pad: f64) -> bool {
    p.x >= box3.low.x - pad
        && p.x <= box3.high.x + pad
        && p.y >= box3.low.y - pad
        && p.y <= box3.high.y + pad
        && p.z >= box3.low.z - pad
        && p.z <= box3.high.z + pad
}

fn in_view(held: Held, bounds: &Box3) -> bool {
    match held {
        Held::All => true,
        Held::Behind(plane) => !plane.clears(bounds),
        Held::Through(plane) => !plane.clears(bounds) && !plane.back().clears(bounds),
    }
}

fn box_ends(bounds: &Box3, origin: V3, axis: V3) -> (V3, V3) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for corner in bounds.corners() {
        let t = (corner - origin).dot(axis);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    (origin + axis * lo, origin + axis * hi)
}

fn turn_leaf(leaf: &Leaf) -> Option<(f64, f64, f64)> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    if *sweep < TAU - 1e-3 {
        return None;
    }
    let (low, high) = outline.bounds();
    if !(low.0.is_finite() && high.0.is_finite() && high.1.is_finite() && high.1 > 0.05) {
        return None;
    }
    Some((low.0, high.0, high.1))
}

fn emit_circle(
    seen: &mut Vec<(P2, f64)>,
    center: P2,
    radius: f64,
    depth: f64,
    clip: Option<&Clip>,
    out: &mut Vec<Center>,
) {
    if !radius.is_finite() || radius <= 0.05 {
        return;
    }
    let duplicate = seen
        .iter()
        .any(|(c, r)| c.to(center) < DEDUP_TOL && (r - radius).abs() < DEDUP_TOL);
    if duplicate {
        return;
    }
    seen.push((center, radius));
    let arc = Path2::Arc {
        center,
        radius,
        from: 0.0,
        sweep: TAU,
    };
    match clip {
        Some(clip) => out.extend(clip.clip_path(&arc, depth).into_iter().map(Center::Path)),
        None => out.push(Center::Path(arc)),
    }
}

fn emit_end_arc(
    ctx: &Context<'_>,
    seen: &mut Vec<(P2, f64)>,
    (center, radius, depth): (P2, f64, f64),
    wrap: fn(Path2) -> Center,
    out: &mut Vec<Center>,
) {
    let mut made = Vec::new();
    let clip = (!matches!(ctx.held, Held::All)).then_some(ctx.clip).flatten();
    emit_circle(seen, center, radius, depth, clip, &mut made);
    let round = |s: &Stroke| matches!(s.path, Path2::Arc { center: at, radius: r, .. } if at.to(center) < DEDUP_TOL && r > MOSTLY * radius);
    let gear = ctx.strokes.is_none_or(|strokes| strokes.iter().any(round));
    let left: f64 = made.iter().map(|c| match c {
        Center::Path(p) | Center::Hidden(p) => p.length(),
        _ => 0.0,
    }).sum();
    if gear || left > MOSTLY * TAU * radius {
        out.extend(made.into_iter().map(|c| match c {
            Center::Path(p) => wrap(p),
            other => other,
        }));
    }
}

fn emit_pitch(ctx: &Context<'_>, seen: &mut Vec<(P2, f64)>, circle: (P2, f64, f64), out: &mut Vec<Center>) {
    emit_end_arc(ctx, seen, circle, Center::Path, out);
}

fn side_visible(strokes: &[Stroke], camera: &Camera, ends: (V3, V3), radii: &[f64]) -> bool {
    let a = camera.flat(ends.0);
    let b = camera.flat(ends.1);
    let len = a.to(b);
    if len <= SIDE_TOL {
        return false;
    }
    let way = a.way(b);
    let normal = way.left();
    strokes.iter().any(|stroke| {
        if stroke.ink != Ink::Outline {
            return false;
        }
        let Path2::Line(p, q) = stroke.path else {
            return false;
        };
        let dp = P2::new(p.x - a.x, p.y - a.y);
        let dq = P2::new(q.x - a.x, q.y - a.y);
        let n_p = dp.dot(normal);
        let n_q = dq.dot(normal);
        if (n_p - n_q).abs() > 0.1 {
            return false;
        }
        let dist = n_p.abs();
        let (t0, t1) = (dp.dot(way), dq.dot(way));
        let overlap = t0.max(t1).min(len) - t0.min(t1).max(0.0);
        overlap > SIDE_TOL && radii.iter().any(|r| (dist - r).abs() <= SIDE_TOL)
    })
}

fn shares(node: &Node, body: &Body) -> bool {
    let within = |whole: &str, part: &str| listed(&[whole.to_owned()], part);
    within(&node.path, &body.path) || within(&body.path, &node.path)
}

fn walk_circles(
    node: &Node,
    pose: &Pose,
    ctx: &Context<'_>,
    seen: &mut Vec<(P2, f64)>,
    out: &mut Vec<Center>,
) {
    let start = out.len();
    let node_phantom = node.hint("cad", "phantom").and_then(Value::flag);
    let kind = Kind::stated(node);
    let explicit: Vec<f64> = match node.hint("cad", "circles") {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(Value::number)
            .map(|d| d.base / 2.0)
            .filter(|r| r.is_finite() && *r > 0.05)
            .collect(),
        _ => Vec::new(),
    };
    let is_bevel = kind == Some(Kind::Bevel);
    if is_bevel && node_phantom != Some(false) {
        let local = crate::layout::marks::reach(node, &Pose::default());
        let primary = ctx.turns.resolve(node, pose, local, None);
        bevel::emit(
            &bevel::BevelQuery {
                node,
                pose,
                local,
                primary,
                explicit: &explicit,
            },
            ctx,
            seen,
            out,
        );
    }
    let is_toothed_kind = matches!(kind, Some(Kind::Toothed | Kind::WormWheel));
    let active = !is_bevel
        && node_phantom != Some(false)
        && (!explicit.is_empty() || node_phantom == Some(true) || is_toothed_kind);

    if active {
        let local = crate::layout::marks::reach(node, &Pose::default());
        let primary = ctx.turns.resolve(node, pose, local, None);
        let away = primary.is_none() && !ctx.bodies.iter().any(|body| shares(node, body));
        let mut radii: Vec<(f64, bool)> = explicit
            .into_iter()
            .filter(|_| !away)
            .map(|r| (r, true))
            .collect();
        if let Some(turn) = primary {
            if is_toothed_kind
                && let Some(pitch_r) = pitch::radius(node, turn.radius * 2.0)
                && !radii
                    .iter()
                    .any(|(r, _)| (r - pitch_r).abs() * 2.0 <= pitch::DEDUP_TOL)
            {
                radii.push((pitch_r, true));
            }
            if radii.is_empty() {
                radii.push((turn.radius, false));
            }
        }
        if !radii.is_empty() {
            let axis = primary.map_or_else(|| pose.x.unit(), |turn| turn.axis);
            let dot = axis.dot(ctx.camera.toward).abs();
            if dot > END_ON {
                let bounds = primary
                    .map(|turn| turn.bounds)
                    .or_else(|| local.map(|box3| box3.moved(pose)));
                if bounds.is_none_or(|b| in_view(ctx.held, &b)) {
                    let origin = primary.map_or(pose.at, |turn| turn.origin);
                    let center = ctx.camera.flat(origin);
                    let depth = bounds_depth(ctx.camera, bounds, origin);
                    for (r, _) in radii {
                        emit_pitch(ctx, seen, (center, r, depth), out);
                    }
                    if kind == Some(Kind::WormWheel)
                        && let Some(turn) = primary
                        && let Some(root_r) = pitch::root_radius(node, turn.radius * 2.0)
                    {
                        emit_end_arc(ctx, seen, (center, root_r, depth), Center::Hidden, out);
                    }
                }
            } else if dot < SIDE_ON {
                let fallback_bounds = local.map(|box3| box3.moved(pose));
                let side = axis.cross(ctx.camera.toward).unit();
                let throat_r = throat::radius(node);
                let has_throat_radius = throat_r.is_some() && radii.iter().any(|(_, can)| *can);
                let mut check_radii: Vec<f64> = radii.iter().map(|(r, _)| *r).collect();
                if let Some(turn) = primary {
                    check_radii.push(turn.radius);
                }
                for (r, can_throat) in radii {
                    if has_throat_radius && !can_throat {
                        continue;
                    }
                    let matched = ctx.turns.resolve(node, pose, local, Some(r)).or(primary);
                    let (ends, bounds) = match matched {
                        Some(turn) => (Some(turn.ends), Some(turn.bounds)),
                        None => (
                            fallback_bounds.map(|box3| box_ends(&box3, pose.at, axis)),
                            fallback_bounds,
                        ),
                    };
                    if let Some((p0, p1)) = ends
                        && bounds.is_none_or(|b| in_view(ctx.held, &b))
                    {
                        if ctx.bodies.len() > 1
                            && let Some(strokes) = ctx.strokes
                        {
                            if let Some(turn) = matched {
                                check_radii.push(turn.radius);
                            }
                            if !side_visible(strokes, ctx.camera, (p0, p1), &check_radii) {
                                continue;
                            }
                        }
                        let depth = bounds_depth(ctx.camera, bounds, V3::new(p0.x, p0.y, p0.z))
                            .max(ctx.camera.toward.dot(p1));
                        let mut made = Vec::new();
                        throat::push(
                            ctx.camera,
                            (p0, p1),
                            side,
                            r,
                            primary.map_or(r, |turn| turn.radius.max(r)),
                            throat_r.filter(|_| can_throat),
                            &mut made,
                        );
                        match ctx.clip {
                            Some(clip) => {
                                for item in made {
                                    match item {
                                        Center::Path(path) => out.extend(
                                            clip.clip_path(&path, depth)
                                                .into_iter()
                                                .map(Center::Path),
                                        ),
                                        other => out.push(other),
                                    }
                                }
                            }
                            None => out.extend(made),
                        }
                    }
                }
            }
        }
    }

    if out.len() > start && ctx.strokes.is_some() && matches!(ctx.held, Held::All) {
        let end_on = out.iter().skip(start).all(|item| {
            matches!(
                item,
                Center::Path(Path2::Arc { sweep, .. }) | Center::Hidden(Path2::Arc { sweep, .. })
                    if sweep.abs() > TAU - 1e-3
            )
        });
        if !end_on {
            let local = crate::layout::marks::reach(node, &Pose::default());
            let turn = ctx.turns.resolve(node, pose, local, None).map(|turn| turn.bounds);
            if let Some(bounds) = turn.or_else(|| local.map(|own| own.moved(pose))) {
                let made = out.split_off(start);
                out.extend(front::clear(ctx.bodies, ctx.camera, &bounds, made));
            }
        }
    }

    for child in &node.nodes {
        for inner in &child.poses {
            walk_circles(child, &pose.then(inner), ctx, seen, out);
        }
    }
}

pub(crate) struct Rings<'a>(Context<'a>);

impl<'a> Rings<'a> {
    pub(crate) fn new(bodies: &'a [Body], camera: &'a Camera) -> Self {
        Self(Context {
            bodies,
            camera,
            held: Held::All,
            strokes: None,
            clip: None,
            turns: TurnIndex::build(bodies),
            arcs: false,
        })
    }

    pub(crate) fn bolted(&self) -> Vec<(&'a Body, Path2)> {
        let mut out = Vec::new();
        for body in self.0.bodies {
            let alone = Self::new(std::slice::from_ref(body), self.0.camera);
            let mut found = Vec::new();
            pcd::detect(&alone.0, &mut Vec::new(), &mut found);
            out.extend(found.into_iter().filter_map(|center| match center {
                Center::Path(path) => Some((body, path)),
                _ => None,
            }));
        }
        out
    }

    pub(crate) fn of(&self, node: &Node, pose: &Pose) -> Vec<Center> {
        let mut out = Vec::new();
        walk_circles(node, pose, &self.0, &mut Vec::new(), &mut out);
        out
    }
}

fn emit_ring(
    ctx: &Context<'_>,
    seen: &mut Vec<(P2, f64)>,
    center: P2,
    radius: f64,
    pts: &[V3],
    out: &mut Vec<Center>,
) {
    let depth = pts.iter().map(|p| ctx.camera.toward.dot(*p)).fold(f64::NEG_INFINITY, f64::max);
    emit_circle(seen, center, radius, depth, ctx.clip, out);
}

fn bounds_depth(camera: &Camera, bounds: Option<Box3>, origin: V3) -> f64 {
    bounds.map_or_else(
        || camera.toward.dot(origin),
        |b| b.corners().into_iter().map(|p| camera.toward.dot(p)).fold(f64::NEG_INFINITY, f64::max),
    )
}

pub(crate) fn emit_clipped(
    root: &Node,
    bodies: &[Body],
    camera: &Camera,
    held: Held,
    strokes: Option<&[Stroke]>,
    clip: &Clip,
    out: &mut Vec<Center>,
) {
    emit_inner(root, bodies, camera, held, strokes, Some(clip), out);
}

fn has_bevel(node: &Node) -> bool {
    Kind::stated(node) == Some(Kind::Bevel) || node.nodes.iter().any(has_bevel)
}

fn emit_inner(
    root: &Node,
    bodies: &[Body],
    camera: &Camera,
    held: Held,
    strokes: Option<&[Stroke]>,
    clip: Option<&Clip>,
    out: &mut Vec<Center>,
) {
    let ctx = Context {
        bodies,
        camera,
        held,
        strokes,
        clip,
        turns: TurnIndex::build(bodies),
        arcs: !has_bevel(root),
    };
    let mut seen: Vec<(P2, f64)> = Vec::new();
    if root.hint("cad", "phantom").and_then(Value::flag) != Some(false) {
        walk_circles(root, &Pose::default(), &ctx, &mut seen, out);
    }
    let mut bolted = Vec::new();
    pcd::detect(&ctx, &mut seen, &mut bolted);
    out.retain(|center| match center {
        Center::Cross(at, _) => !bolted.iter().any(
            |own| matches!(own, Center::Bolt(p, ..) | Center::Radial(p, ..) if p.to(*at) < PLANE_TOL),
        ),
        _ => true,
    });
    out.extend(bolted);
}

#[cfg(test)]
mod tests;
