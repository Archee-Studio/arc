mod cross;
mod walk;

use std::f64::consts::TAU;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::merge::{merge, near};
use crate::project::view::fit::bend;

const SNAP: f64 = 0.02;
const TOUCH: f64 = 1e-3;
const GAP: f64 = 0.3;
const REACH: f64 = 1.5;
const ASIDE: f64 = 5e-3;

pub(crate) type Loop = Vec<(P2, f64)>;

fn steps(path: &Path2, from: f64) -> Loop {
    let back = from > 0.5;
    match path {
        Path2::Line(a, b) => vec![(if back { *b } else { *a }, 0.0)],
        Path2::Arc { sweep, .. } => {
            let parts = if sweep.abs() > 3.0 { 2 } else { 1 };
            let sign = if back { -1.0 } else { 1.0 };
            let bulge = sign * (sweep / (4.0 * f64::from(parts))).tan();
            (0..parts)
                .map(|step| {
                    let t = f64::from(step) / f64::from(parts);
                    (path.at(if back { 1.0 - t } else { t }), bulge)
                })
                .collect()
        }
        Path2::Ellipse { .. } | Path2::Bend(_) | Path2::Poly(_) => {
            let mut points = match path {
                Path2::Bend(points) => points.clone(),
                Path2::Poly(points) => bend(points),
                _ => bend(
                    &(0..=64)
                        .map(|i| path.at(f64::from(i) / 64.0))
                        .collect::<Vec<_>>(),
                ),
            };
            if back {
                points = turned(&points);
            }
            points.pop();
            points
        }
    }
}

fn turned(points: &Loop) -> Loop {
    let bulges = points.iter().rev().skip(1).map(|(_, bulge)| -bulge);
    points
        .iter()
        .rev()
        .map(|(p, _)| *p)
        .zip(bulges.chain([0.0]))
        .collect()
}

pub(crate) fn closed(faces: &[Path2]) -> bool {
    let long = |paths: &[Path2]| paths.iter().filter(|path| path.length() > GAP).count();
    let mut paths = pieces(faces);
    let before = long(&paths);
    bridge(&mut paths);
    prune(&mut paths);
    long(&paths) == before
}

pub(crate) fn tidy(faces: &[Path2], drawn: &[Stroke], mend: bool) -> Vec<Path2> {
    let all = pieces(faces);
    let mut held = all.clone();
    bridge(&mut held);
    prune(&mut held);
    if !mend {
        return held;
    }
    let lost = |path: &&Path2| {
        path.length() > GAP && !held.iter().any(|own| same(own, path)) && !covered(path, drawn)
    };
    let more: Vec<Path2> = all.iter().filter(lost).cloned().collect();
    held.extend(more);
    held
}

fn covered(path: &Path2, drawn: &[Stroke]) -> bool {
    let mut stops = [0.25, 0.5, 0.75].iter();
    stops.all(|t| drawn.iter().any(|own| own.ink == Ink::Outline && near(&own.path, path.at(*t))))
}

pub(crate) fn undrawn(faces: &[Path2], drawn: &[Stroke]) -> Vec<Path2> {
    let bare = |path: &&Path2| path.length() > GAP && !covered(path, drawn);
    faces.iter().filter(bare).cloned().collect()
}

fn pieces(faces: &[Path2]) -> Vec<Path2> {
    parts(faces, &|_| Vec::new())
}

fn parts(faces: &[Path2], more: &dyn Fn(&[Path2]) -> Vec<P2>) -> Vec<Path2> {
    let strokes: Vec<Stroke> = faces
        .iter()
        .flat_map(cross::cornered)
        .map(|path| Stroke {
            ink: Ink::Outline,
            path,
        })
        .collect();
    let mut out: Vec<Path2> = Vec::new();
    let mut merged: Vec<Path2> = merge(&strokes).into_iter().map(|s| s.path).collect();
    let all = merged.clone();
    merged.retain(|path| !all.iter().any(|other| crumb(path, other)));
    let stops = more(&merged);
    for path in split(merged, &stops) {
        if !out.iter().any(|known| same(known, &path)) {
            out.push(path);
        }
    }
    out
}

fn crumb(path: &Path2, other: &Path2) -> bool {
    path.length() < GAP
        && other.length() > 2.0 * path.length()
        && [0.0, 0.5, 1.0].iter().all(|t| near(other, path.at(*t)))
}

fn same(a: &Path2, b: &Path2) -> bool {
    let close = |s: f64, t: f64| a.at(s).to(b.at(t)) < SNAP;
    close(0.5, 0.5)
        && ((close(0.0, 0.0) && close(1.0, 1.0)) || (close(0.0, 1.0) && close(1.0, 0.0)))
}

fn rim(path: &Path2, open: &dyn Fn(P2) -> bool) -> bool {
    let side = path.at(0.49).way(path.at(0.51)).left();
    let middle = path.at(0.5);
    open(middle.along(side, ASIDE)) != open(middle.along(side, -ASIDE))
}

pub(crate) fn rims(faces: &[Path2], over: &[Path2], open: &dyn Fn(P2) -> bool) -> Vec<Path2> {
    let mut all = faces.to_vec();
    all.extend(over.iter().cloned());
    let mut out = pieces(&all);
    out.retain(|path| rim(path, open));
    out
}

pub(crate) fn redrawn(
    own: &[Path2],
    over: &[Path2],
    open: &dyn Fn(P2) -> bool,
) -> Option<Vec<Path2>> {
    let area = Box2::around(own.iter().flat_map(ring))?;
    let near = |path: &&Path2| Box2::around(ring(path)).is_some_and(|own| own.meets(area));
    let over = over.iter().filter(near);
    let all: Vec<Path2> = own.iter().chain(over).flat_map(cross::plain).collect();
    let mut out = parts(&all, &cross::crossings);
    out.retain(|path| rim(path, open));
    (!out.is_empty() && closed(&out)).then_some(out)
}

fn ring(path: &Path2) -> [P2; 9] {
    std::array::from_fn(|step| {
        path.at(u32::try_from(step).map_or(0.0, f64::from) / 8.0)
    })
}

pub(crate) fn loops(faces: &[Path2]) -> Vec<Loop> {
    let mut left = pieces(faces);
    walk::twice(&mut left);
    bridge(&mut left);
    prune(&mut left);
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut found = steps(&first, 0.0);
        if first.closed() {
            out.push(found);
            continue;
        }
        let ends = (first.at(1.0), first.at(0.0));
        let Some(mut way) = walk::route(&left, ends, &|_, _, _| true) else {
            continue;
        };
        let mut end = ends.0;
        for path in way.iter().filter_map(|index| left.get(*index)) {
            let from = if path.at(0.0).to(end) < SNAP {
                0.0
            } else {
                1.0
            };
            found.extend(steps(path, from));
            end = path.at(1.0 - from);
        }
        out.push(found);
        way.sort_unstable();
        for index in way.into_iter().rev() {
            left.remove(index);
        }
    }
    out
}

fn ends(paths: &[Path2]) -> Vec<P2> {
    let open = paths.iter().filter(|path| !path.closed());
    open.flat_map(|path| [path.at(0.0), path.at(1.0)]).collect()
}

fn bridge(paths: &mut Vec<Path2>) {
    let all = ends(paths);
    let count = |p: P2| all.iter().filter(|end| end.to(p) < SNAP).count();
    paths.retain(|path| {
        let (a, b) = (count(path.at(0.0)), count(path.at(1.0)));
        path.closed() || path.length() > GAP || a.min(b) > 1 || a.max(b) < 3
    });
    let all = ends(paths);
    let lone = |p: &P2| all.iter().filter(|end| end.to(*p) < SNAP).count() == 1;
    let mut lone: Vec<P2> = all.iter().copied().filter(lone).collect();
    let nearest = |p: P2, among: &[P2]| {
        let others = among
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, q)| q.to(p) > 1e-9);
        others.min_by(|a, b| a.1.to(p).total_cmp(&b.1.to(p)))
    };
    while let Some(p) = lone.pop() {
        let near = nearest(p, &lone).filter(|(_, q)| {
            let back =
                nearest(*q, &lone).map_or(p, |(_, r)| if r.to(*q) < p.to(*q) { r } else { p });
            q.to(p) < GAP || (q.to(p) < REACH && back.to(p) < 1e-9)
        });
        if let Some((index, q)) = near {
            paths.push(Path2::Line(p, q));
            lone.swap_remove(index);
        }
    }
}

fn prune(paths: &mut Vec<Path2>) {
    loop {
        let ends = ends(paths);
        let met = |p: P2| ends.iter().filter(|end| end.to(p) < SNAP).count() > 1;
        let before = paths.len();
        paths.retain(|path| path.closed() || (met(path.at(0.0)) && met(path.at(1.0))));
        if paths.len() == before {
            return;
        }
    }
}

fn split(paths: Vec<Path2>, more: &[P2]) -> Vec<Path2> {
    let ends: Vec<P2> = paths
        .iter()
        .flat_map(|path| [path.at(0.0), path.at(1.0)])
        .chain(more.iter().copied())
        .collect();
    let mut out = Vec::new();
    for path in paths {
        let size = path.length();
        let mut stops: Vec<f64> = ends
            .iter()
            .filter_map(|p| spot(&path, *p))
            .filter(|s| *s > SNAP && *s < size - SNAP)
            .collect();
        if stops.is_empty() {
            out.push(path);
            continue;
        }
        stops.extend([0.0, size]);
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|a, b| (*a - *b).abs() < SNAP);
        for pair in stops.windows(2) {
            if let [s, t] = *pair {
                out.extend(part(&path, s / size, t / size));
            }
        }
    }
    out
}

fn spot(path: &Path2, p: P2) -> Option<f64> {
    match path {
        Path2::Line(a, b) => {
            let way = a.way(*b);
            let s = P2::new(p.x - a.x, p.y - a.y).dot(way);
            (a.along(way, s).to(p) < TOUCH).then_some(s)
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let turn = (p.y - center.y).atan2(p.x - center.x) - from;
            let turn = (turn * sweep.signum()).rem_euclid(TAU);
            ((center.to(p) - radius).abs() < TOUCH && turn < sweep.abs()).then_some(turn * radius)
        }
        _ => None,
    }
}

fn part(path: &Path2, s: f64, t: f64) -> Option<Path2> {
    match path {
        Path2::Line(a, b) => Some(Path2::Line(a.mix(*b, s), a.mix(*b, t))),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => Some(Path2::Arc {
            center: *center,
            radius: *radius,
            from: sweep.mul_add(s, *from),
            sweep: sweep * (t - s),
        }),
        _ => None,
    }
}
