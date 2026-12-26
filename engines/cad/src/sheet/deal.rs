mod span;

use std::f64::consts::TAU;

use arc_design::Node;
use arc_solid::{Body, Box3, Pose, V3};

use span::{NEAR, dedup, noted, on};
pub(super) use span::{same_axial_span, uncovered, whole};

use super::View;
use super::draft::{is_round_span, round_pair, span_on};
use super::lines::Center;
use crate::dead::RING;
use crate::flat::{Box2, P2, Path2, bounds};
use crate::marks::{Frame, Role, Size, crosses, shows};
use crate::paper::STACK;
use crate::surface::{faced, gap, rim, touches};

const TICK: f64 = 0.5;

fn in_partial(view: &View, size: &Size) -> bool {
    let Some(area) = bounds(&view.strokes) else {
        return false;
    };
    let holds =
        |p: P2| p.x >= area.low.x && p.x <= area.high.x && p.y >= area.low.y && p.y <= area.high.y;
    match size {
        Size::Span { a, b, .. } => holds(view.camera.flat(*a)) && holds(view.camera.flat(*b)),
        Size::Round { from, to, r, .. } => {
            let half = (area.high.x - area.low.x).min(area.high.y - area.low.y) * 0.5;
            *r <= half * 0.95 && holds(view.camera.flat(*from)) && holds(view.camera.flat(*to))
        }
        Size::Note { at, .. } | Size::Angle { center: at, .. } => holds(view.camera.flat(*at)),
    }
}

fn within(view: &View, size: &Size) -> bool {
    let Size::Span {
        a, b, cut: false, ..
    } = size
    else {
        return true;
    };
    let (a, b) = (view.camera.flat(*a), view.camera.flat(*b));
    let slack = |from: f64, to: f64| {
        if (from - to).abs() < 1e-6 {
            f64::MAX
        } else {
            1e-2
        }
    };
    let (wide, high) = (slack(a.x, b.x), slack(a.y, b.y));
    bounds(&view.strokes).is_some_and(|area| {
        [a, b].iter().all(|p| {
            p.x > area.low.x - wide
                && p.x < area.high.x + wide
                && p.y > area.low.y - high
                && p.y < area.high.y + high
        })
    })
}

fn ringed(one: &Size, two: &Size) -> bool {
    let (
        Size::Span {
            a,
            b,
            label,
            base: first,
            ..
        },
        Size::Span {
            a: c,
            b: d,
            label: other,
            base: second,
            ..
        },
    ) = (one, two)
    else {
        return false;
    };
    let by = c.mix(*d, 0.5) - a.mix(*b, 0.5);
    let level = |way: V3| by.dot(way).abs() < 1e-6;
    let rings = first.role == Role::Ring && second.role == Role::Ring;
    rings && label == other && level(*b - *a) && level(*d - *c)
}

fn pair(one: &Size, two: &Size) -> (bool, bool) {
    if ringed(one, two) {
        (true, false)
    } else {
        round_pair(one, two, NEAR)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Deep {
    Noted,
    Whole,
    Lost,
}

fn deep(views: &mut [View], size: &Size, reach: &Box3) -> Deep {
    let Size::Span {
        a,
        b,
        value,
        cut,
        label,
        ..
    } = size
    else {
        return Deep::Lost;
    };
    let full = span_on(reach, (*b - *a).unit());
    if *value < full - 1e-6 {
        Deep::Lost
    } else if *cut {
        Deep::Whole
    } else if noted(views, label) {
        Deep::Noted
    } else {
        Deep::Lost
    }
}

fn stands(view: &View, way: P2, at: f64) -> bool {
    let centred = |center: &Center| match center {
        Center::Cross(p, _) | Center::Radial(p, _, _) => (p.dot(way) - at).abs() < NEAR,
        Center::Path(path) => on(path, way, at),
        _ => false,
    };
    view.strokes.iter().any(|stroke| on(&stroke.path, way, at)) || view.centers.iter().any(centred)
}

fn lands(view: &View, size: &Size, body: &Body) -> u8 {
    match size {
        Size::Span { cut: true, .. } if view.at.is_some() => 2,
        Size::Span { a, b, base, .. } => {
            let (a, b) = (view.camera.flat(*a), view.camera.flat(*b));
            let way = a.way(b);
            let held = |p: P2, centre: bool| centre || stands(view, way, p.dot(way));
            2 * u8::from(held(a, base.centres.0) && held(b, base.centres.1))
        }
        Size::Round { from, to, r, .. } => {
            let axis = (*to - *from).unit();
            let toward = view.camera.toward;
            if axis.dot(toward).abs() > 0.999 {
                return 2;
            }
            let side = axis.cross(toward).unit();
            let held = |side: V3| rim(body, (*from, *to), *r, (side, toward));
            match (held(side), held(-side)) {
                (true, true) => 2,
                (false, false) => 1,
                _ => 0,
            }
        }
        _ => 2,
    }
}

fn marked(view: &mut View, size: &Size) {
    let Size::Span { a, b, base, .. } = size else {
        return;
    };
    let (a, b) = (view.camera.flat(*a), view.camera.flat(*b));
    let way = a.way(b);
    for (p, centre) in [(a, base.centres.0), (b, base.centres.1)] {
        if centre && !stands(view, way, p.dot(way)) {
            let side = way.left();
            let path = Path2::Line(p.along(side, -TICK), p.along(side, TICK));
            view.centers.push(Center::Path(path));
        }
    }
}

fn aired(size: &Size, body: &Body) -> bool {
    let Size::Span {
        a, b, around, base, ..
    } = size
    else {
        return false;
    };
    let way = (*b - *a).unit();
    let reach = [*a, *b].iter().fold(*around, |known, p| {
        known.joined(&Box3 { low: *p, high: *p })
    });
    base.role == Role::Own && [*a, *b].iter().any(|end| !faced(body, &reach, way, *end))
}

fn slid<'v>(views: &'v mut [View], size: &Size, body: &Body) -> Option<(&'v mut View, Size)> {
    let mut size = size.clone();
    let Size::Span { a, b, around, .. } = &mut size else {
        return None;
    };
    let ends = gap(body, around, (*a, *b))?;
    (*a, *b) = ends;
    let straight = |toward: V3| {
        [-TICK, TICK].iter().any(|by| {
            let deep = toward * (*by * NEAR);
            touches(body, ends.0 + deep) && touches(body, ends.1 + deep)
        })
    };
    let scored = views
        .iter_mut()
        .filter(|view| view.name != "iso" && view.at.is_none())
        .map(|view| {
            let score = shows(&size, &view.camera, &view.name);
            (straight(view.camera.toward), score, view)
        })
        .filter(|(_, score, _)| *score > 0);
    let best = scored.reduce(|a, b| if (b.0, b.1) > (a.0, a.1) { b } else { a });
    best.map(|(_, _, view)| (view, size))
}

fn centred(view: &View, size: &Size) -> bool {
    let Size::Span { a, b, base, .. } = size else {
        return true;
    };
    let (a, b) = (view.camera.flat(*a), view.camera.flat(*b));
    let way = a.way(b);
    let mut ends = [(a, base.centres.0), (b, base.centres.1)].into_iter();
    ends.all(|(p, centre)| !centre || stands(view, way, p.dot(way)))
}

fn round_clear(view: &View, size: &Size) -> bool {
    let Size::Round { from, to, r, .. } = size else {
        return false;
    };
    if view.cut.is_empty() || view.name == "iso" || view.name.starts_with("partial ") {
        return false;
    }
    let box3 = Box3 {
        low: V3::new(
            from.x.min(to.x) - r,
            from.y.min(to.y) - r,
            from.z.min(to.z) - r,
        ),
        high: V3::new(
            from.x.max(to.x) + r,
            from.y.max(to.y) + r,
            from.z.max(to.z) + r,
        ),
    };
    let mid = from.mix(*to, 0.5);
    let half = box3.size() * 0.5;
    let long = (*to - *from).size() * 0.5;
    let mut ok = false;
    for (plane, around) in &view.planes {
        let off = (mid - plane.at).dot(plane.toward).abs();
        if let Some(area) = around {
            ok |= area.meets(&box3, 1.0) && off <= r.max(long) + 1.0;
        } else {
            if plane.clears(&box3) {
                return false;
            }
            let t = plane.toward;
            ok |= off <= half.x * t.x.abs() + half.y * t.y.abs() + half.z * t.z.abs() + 0.5;
        }
    }
    let has_full = view.planes.iter().any(|(_, around)| around.is_none());
    ok || ((has_full || view.planes.is_empty())
        && [*from, *to, mid]
            .into_iter()
            .any(|p| point_on_drawn(view, view.camera.flat(p))))
}

fn laid(view: &View, size: &Size) -> bool {
    let Size::Round { from, to, .. } = size else {
        return centred(view, size);
    };
    let way = (*to - *from).unit();
    let middle = from.mix(*to, 0.5);
    let reach = Box3 {
        low: middle,
        high: middle,
    };
    view.planes.is_empty()
        || view.planes.iter().any(|(plane, around)| {
            let off = (middle - plane.at).dot(plane.toward).abs();
            let end_on = way.dot(plane.toward).abs() > 0.999;
            let held = around.is_none_or(|around| around.meets(&reach, 1.0));
            let long = (*to - *from).size() / 2.0;
            held && off < if end_on { long + 0.5 } else { 0.5 }
        })
}

fn cuts(view: &View) -> bool {
    view.planes.iter().any(|(_, around)| around.is_none())
}

fn named(size: &Size) -> String {
    let (Size::Span { label, .. }
    | Size::Round { label, .. }
    | Size::Angle { label, .. }
    | Size::Note { label, .. }) = size;
    label.split(STACK).next().unwrap_or(label).trim().to_owned()
}

fn point_on_drawn(view: &View, p: P2) -> bool {
    let near_path = |path: &Path2| match path {
        Path2::Line(a, b) => {
            let len = a.to(*b);
            if len < 1e-12 {
                a.to(p) < NEAR
            } else {
                let along = P2::new(p.x - a.x, p.y - a.y).dot(a.way(*b)) / len;
                a.mix(*b, along.clamp(0.0, 1.0)).to(p) < NEAR
            }
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            if center.to(p) < NEAR {
                return true;
            }
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            let angle = (p.y - center.y).atan2(p.x - center.x);
            let past = (angle - start + 1e-9).rem_euclid(TAU);
            past <= sweep.abs() + 2e-9 && (center.to(p) - radius).abs() < NEAR
        }
        _ => false,
    };
    view.strokes.iter().any(|stroke| near_path(&stroke.path))
        || view.centers.iter().any(|center| match center {
            Center::Cross(at, _) | Center::Radial(at, _, _) => at.to(p) < NEAR,
            Center::Path(path) => near_path(path),
            _ => false,
        })
}

fn span_score(view: &View, size: &Size) -> u8 {
    let has_edges = match size {
        Size::Span { a, b, .. } if !view.strokes.is_empty() => {
            point_on_drawn(view, view.camera.flat(*a)) && point_on_drawn(view, view.camera.flat(*b))
        }
        _ => true,
    };
    if !has_edges {
        return 0;
    }
    match view.at {
        _ if view.name == "iso" => 0,
        _ if view.name.starts_with("partial ") && !in_partial(view, size) => 0,
        Some(x) if !crosses(size, x) || !within(view, size) => 0,
        Some(_) if matches!(size, Size::Span { cut: true, .. }) => {
            3 * shows(size, &view.camera, &view.name)
        }
        _ => shows(size, &view.camera, &view.name),
    }
}

pub(super) fn seated(views: &mut [View], fits: Vec<Size>, turn: f64) -> Vec<String> {
    let mut lost = Vec::new();
    for size in fits {
        match &size {
            Size::Round {
                from, to, r, label, ..
            } => {
                let mut taken = false;
                for view in views.iter_mut() {
                    let frame = Frame {
                        camera: view.camera,
                        scale: 1.0,
                        turn,
                    };
                    if let Some(sketch) = view.sketch.as_mut() {
                        taken |= sketch.seat(&frame, (*from, *to), *r, label);
                    }
                }
                if taken {
                    continue;
                }
                let mut found = None;
                for strict in [true, false] {
                    let pick = views
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| {
                            !v.cut.is_empty()
                                && if strict {
                                    laid(v, &size)
                                } else {
                                    round_clear(v, &size)
                                }
                        })
                        .map(|(i, v)| (shows(&size, &v.camera, &v.name), i))
                        .filter(|(s, _)| *s > 0)
                        .reduce(|a, b| if b.0 > a.0 { b } else { a });
                    if let Some((_, i)) = pick {
                        found = Some(i);
                        break;
                    }
                }
                match found.and_then(|i| views.get_mut(i)) {
                    Some(view) => view.sizes.push(size),
                    None => lost.push(named(&size)),
                }
            }
            Size::Span { .. } => {
                let best = views
                    .iter_mut()
                    .map(|view| (span_score(view, &size), view))
                    .filter(|(score, _)| *score > 0)
                    .reduce(|a, b| if b.0 > a.0 { b } else { a });
                if let Some((_, view)) = best {
                    view.sizes.push(size);
                }
            }
            _ => lost.push(named(&size)),
        }
    }
    for view in views.iter_mut() {
        super::mate::prune_covered_rounds(&mut view.sizes);
    }
    lost
}

pub(super) fn hand_out(
    views: &mut [View],
    sizes: Vec<Size>,
    reach: &Box3,
    body: Option<&Body>,
) -> (Vec<String>, Vec<String>) {
    let mut lost = Vec::new();
    let mut gone = Vec::new();
    let mut told: Vec<Size> = Vec::new();
    for size in sizes {
        let hit = told
            .iter()
            .enumerate()
            .find_map(|(i, k)| match pair(k, &size) {
                (true, up) => Some((i, up)),
                _ => None,
            });
        if let Some((at, up)) = hit {
            if up && let Some(slot) = told.get_mut(at) {
                *slot = size;
            }
            continue;
        }
        told.push(size);
    }
    dedup(&mut told);
    let rounds: Vec<Size> = told
        .iter()
        .filter(|s| matches!(s, Size::Round { hole: false, .. }))
        .cloned()
        .collect();
    for size in told {
        if rounds.iter().any(|r| is_round_span(r, &size, reach, NEAR)) {
            continue;
        }
        let best = views
            .iter_mut()
            .map(|view| {
                let score = match view.at {
                    _ if view.name == "iso" => 0,
                    _ if view.name.starts_with("partial ") && !in_partial(view, &size) => 0,
                    None if cuts(view) && body.is_none() && !laid(view, &size) => 0,
                    Some(x) if !crosses(&size, x) || !within(view, &size) => 0,
                    Some(_) if matches!(size, Size::Span { cut: true, .. }) => {
                        3 * shows(&size, &view.camera, &view.name)
                    }
                    _ => shows(&size, &view.camera, &view.name),
                };
                (score, view)
            })
            .filter(|(score, _)| *score > 0)
            .map(|(score, view)| {
                let held = body.map_or(2, |body| lands(view, &size, body));
                (held, score, view)
            })
            .reduce(|a, b| if (b.0, b.1) > (a.0, a.1) { b } else { a });
        match best {
            Some((1.., _, view)) => {
                if body.is_some() {
                    marked(view, &size);
                }
                view.sizes.push(size);
            }
            Some(_) => {
                if !body.is_some_and(|body| aired(&size, body)) {
                    lost.push(named(&size));
                } else if let Some((view, size)) = body.and_then(|body| slid(views, &size, body)) {
                    view.sizes.push(size);
                } else {
                    gone.push(named(&size));
                }
            }
            None => match deep(views, &size, reach) {
                Deep::Noted => {}
                Deep::Whole => gone.push(named(&size)),
                Deep::Lost => lost.push(named(&size)),
            },
        }
    }
    for view in views.iter_mut() {
        super::mate::prune_covered_rounds(&mut view.sizes);
    }
    (lost, gone)
}

pub(super) fn extent(views: &[View], reach: Box3) -> Box3 {
    let full = |view: &&View| {
        let cut = ["iso", "half", "section", "partial "];
        !cut.iter().any(|name| view.name.starts_with(name))
    };
    let ends = |way: V3| {
        let mut found: Option<(f64, f64)> = None;
        for view in views.iter().filter(full) {
            let Some(area) = bounds(&view.strokes) else {
                continue;
            };
            let Box2 { low, high } = area;
            for (along, a, b) in [
                (view.camera.right.dot(way), low.x, high.x),
                (view.camera.up.dot(way), low.y, high.y),
            ] {
                if along.abs() > 1.0 - 1e-9 {
                    let (a, b) = if along > 0.0 { (a, b) } else { (-b, -a) };
                    found = Some(found.map_or((a, b), |(c, d)| (c.min(a), d.max(b))));
                }
            }
        }
        let (low, high) = (reach.low.dot(way), reach.high.dot(way));
        let (a, b) = found.unwrap_or((low, high));
        (
            if a > low + NEAR { a } else { low },
            if b < high - NEAR { b } else { high },
        )
    };
    let (x, y, z) = (ends(V3::X), ends(V3::Y), ends(V3::Z));
    Box3 {
        low: V3::new(x.0, y.0, z.0),
        high: V3::new(x.1, y.1, z.1),
    }
}

fn arc(view: &View, centre: V3, spots: &[V3]) -> Option<Path2> {
    let center = view.camera.flat(centre);
    let mut turns: Vec<f64> = spots
        .iter()
        .map(|p| view.camera.flat(*p))
        .map(|p| (p.y - center.y).atan2(p.x - center.x).rem_euclid(TAU))
        .collect();
    turns.sort_by(f64::total_cmp);
    let next = turns.iter().cycle().skip(1);
    let gaps = turns
        .iter()
        .zip(next)
        .map(|(a, b)| ((b - a).rem_euclid(TAU), *b));
    let (gap, from) = gaps.max_by(|a, b| a.0.total_cmp(&b.0))?;
    let sweep = if turns.len() < 2 { 0.0 } else { TAU - gap };
    let radius = center.to(view.camera.flat(*spots.first()?));
    let over = 0.12;
    Some(Path2::Arc {
        center,
        radius,
        from: from - over,
        sweep: 2.0f64.mul_add(over, sweep),
    })
}

fn rings(node: &Node, pose: &Pose, views: &mut [View]) {
    for child in &node.nodes {
        for shift in child.shifts.iter().filter(|shift| shift.name == RING) {
            let spots: Vec<V3> = child
                .poses
                .iter()
                .map(|inner| pose.apply(inner.at))
                .collect();
            let centre = pose.apply(shift.from);
            let Some(axis) = child.poses.first().map(|inner| pose.turn(inner.x)) else {
                continue;
            };
            for view in views
                .iter_mut()
                .filter(|view| view.name != "iso" && !view.name.starts_with("partial "))
            {
                if axis.dot(view.camera.toward).abs() < 0.999 || view.at.is_some() {
                    continue;
                }
                if let Some(path) = arc(view, centre, &spots) {
                    view.centers.push(Center::Path(path));
                }
            }
        }
        for inner in &child.poses {
            rings(child, &pose.then(inner), views);
        }
    }
}

pub(super) fn pitches(root: &Node, views: &mut [View]) {
    rings(root, &Pose::default(), views);
}

pub(super) fn turned(views: &mut [View], turn: f64) {
    let quarters = (turn / std::f64::consts::FRAC_PI_2).rem_euclid(4.0);
    let steps = (0..4).find(|step| (quarters - f64::from(*step)).abs() < 1e-6);
    for view in views {
        let stands = ["section ", "partial ", "iso"];
        if view.at.is_some()
            || view.scale.is_some()
            || view.fold.is_some()
            || stands.iter().any(|name| view.name.starts_with(name))
        {
            continue;
        }
        for _ in 0..steps.unwrap_or(0) {
            view.cell = (-view.cell.1, view.cell.0);
        }
    }
}

#[cfg(test)]
#[path = "deal.test.rs"]
mod tests;
