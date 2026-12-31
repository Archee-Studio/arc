mod envelope;

use std::collections::HashMap;

use arc_kernel::solid::{Body, Box3, Shape, V3};

pub(crate) use crate::ink::flat::cell_coord;
pub(crate) use crate::layout::deal::same_axial_span;
use crate::layout::marks::{Base, Size, Written};
use crate::project::part::axle::Axle;
use crate::project::part::mate::Tail;

const LEAST: f64 = 2.0;
const FOOT: f64 = 1.0;
const CELL: f64 = 1.0;
const LEVEL: f64 = 1e-6;
const SAME: f64 = 1e-3;

fn cell_key(x: f64, y: f64, size: f64) -> Option<(i64, i64)> {
    Some((cell_coord(x, size)?, cell_coord(y, size)?))
}

fn span((a, b): (V3, V3), centres: (bool, bool), around: Box3, written: &Written) -> Option<Size> {
    let value = ((b - a).size() * 1e4).round() / 1e4;
    (value > LEAST).then(|| Size::Span {
        a,
        b,
        around,
        label: written.length(value),
        value,
        cut: false,
        base: Base {
            centres,
            ..Base::default()
        },
    })
}

fn same(one: &Size, two: &Size) -> bool {
    match (one, two) {
        (Size::Span { a: pa, b: pb, .. }, Size::Span { a, b, .. }) => {
            same_axial_span((*pa, *pb), (*a, *b))
        }
        _ => false,
    }
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while let Some(&p) = parent.get(i) {
        if p == i {
            return i;
        }
        let grand = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(i) {
            *slot = grand;
        }
        i = grand;
    }
    i
}

fn union(parent: &mut [usize], a: usize, b: usize) -> bool {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra == rb {
        return false;
    }
    if let Some(slot) = parent.get_mut(rb) {
        *slot = ra;
    }
    true
}

fn link_between((p1, d1): (V3, V3), (p2, d2): (V3, V3)) -> (f64, V3, V3) {
    let (d1, d2) = (d1.unit(), d2.unit());
    let by = p2 - p1;
    let cross = d1.cross(d2);
    if cross.size() < LEVEL {
        let flat = by - d1 * d1.dot(by);
        (flat.size(), p1, flat)
    } else {
        let n2 = cross.dot(cross);
        let t1 = by.cross(d2).dot(cross) / n2;
        let from = p1 + d1 * t1;
        let way = cross.unit();
        let off = way * way.dot(by);
        (off.size(), from, off)
    }
}

fn collapse_bolt_rings(axes: &[(V3, V3)], group: &[usize], parent: &mut [usize], around: Box3, written: &Written, out: &mut Vec<Size>) {
    let Some(&(_, ref_way)) = group.first().and_then(|&i| axes.get(i)) else {
        return;
    };
    let way = ref_way.unit();
    let u = way.normal();
    let v = way.cross(u);
    let pts: Vec<Option<(f64, f64)>> = group
        .iter()
        .map(|&i| axes.get(i).map(|&(p, _)| (p.dot(u), p.dot(v))))
        .collect();
    for (hi, hub_opt) in pts.iter().enumerate() {
        let Some(&(hx, hy)) = hub_opt.as_ref() else {
            continue;
        };
        let mut rings: Vec<(f64, Vec<usize>)> = Vec::new();
        for (li, p_opt) in pts.iter().enumerate() {
            if li == hi {
                continue;
            }
            let Some(&(px, py)) = p_opt.as_ref() else {
                continue;
            };
            let r = (px - hx).hypot(py - hy);
            if r <= LEAST {
                continue;
            }
            if let Some(entry) = rings.iter_mut().find(|(er, _)| (*er - r).abs() < 0.25) {
                entry.1.push(li);
            } else {
                rings.push((r, vec![li]));
            }
        }
        for (r, members) in rings {
            if members.len() < 7 {
                continue;
            }
            let mut angles: Vec<(f64, usize)> = members
                .iter()
                .filter_map(|&li| {
                    let &(px, py) = pts.get(li)?.as_ref()?;
                    Some(((py - hy).atan2(px - hx), li))
                })
                .collect();
            angles.sort_by(|a, b| a.0.total_cmp(&b.0));
            let min_gap = angles
                .iter()
                .enumerate()
                .map(|(k, &(a, _))| {
                    let next = angles
                        .get((k + 1) % angles.len())
                        .map_or(a, |&(b, _)| b);
                    (next - a).rem_euclid(std::f64::consts::TAU)
                })
                .fold(f64::INFINITY, f64::min);
            let chord = 2.0 * r * (min_gap * 0.5).sin();
            if chord >= r - 0.1 {
                continue;
            }
            let Some(&first) = members.first() else {
                continue;
            };
            if union(parent, hi, first)
                && let (Some(&hi_idx), Some(&fi_idx)) = (group.get(hi), group.get(first))
                && let (Some(&one), Some(&two)) = (axes.get(hi_idx), axes.get(fi_idx))
            {
                let (_, from, delta) = link_between(one, two);
                out.extend(span((from, from + delta), (true, true), around, written));
            }
            for &li in members.iter().skip(1) {
                union(parent, hi, li);
            }
        }
    }
}

fn span_tree(axes: &[(V3, V3)], around: Box3, written: &Written, out: &mut Vec<Size>) {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, &(_, way)) in axes.iter().enumerate() {
        let hit = groups.iter_mut().find(|group| {
            group
                .first()
                .and_then(|&first| axes.get(first))
                .is_some_and(|rep| rep.1.cross(way).size() < LEVEL)
        });
        if let Some(group) = hit {
            group.push(index);
        } else {
            groups.push(vec![index]);
        }
    }
    let mut parent: Vec<usize> = Vec::new();
    let mut edges: Vec<(f64, usize, usize, V3, V3)> = Vec::new();
    for group in &groups {
        parent.clear();
        parent.extend(0..group.len());
        if group.len() >= 8 {
            collapse_bolt_rings(axes, group, &mut parent, around, written, out);
        }
        edges.clear();
        for (li, &i) in group.iter().enumerate() {
            for (lj, &j) in group.iter().enumerate().skip(li + 1) {
                let (Some(&one), Some(&two)) = (axes.get(i), axes.get(j)) else {
                    continue;
                };
                let (dist, from, delta) = link_between(one, two);
                edges.push((dist, li, lj, from, delta));
            }
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, li, lj, from, delta) in edges.drain(..) {
            if union(&mut parent, li, lj) {
                out.extend(span((from, from + delta), (true, true), around, written));
            }
        }
    }
    if groups.len() > 1 {
        edges.clear();
        for (gi, one_group) in groups.iter().enumerate() {
            for (gj, two_group) in groups.iter().enumerate().skip(gi + 1) {
                let mut best: Option<(f64, V3, V3)> = None;
                for &i in one_group {
                    for &j in two_group {
                        let (Some(&one), Some(&two)) = (axes.get(i), axes.get(j)) else {
                            continue;
                        };
                        let link = link_between(one, two);
                        if best.is_none_or(|known| link.0 < known.0 - LEVEL) {
                            best = Some(link);
                        }
                    }
                }
                if let Some((dist, from, delta)) = best {
                    edges.push((dist, gi, gj, from, delta));
                }
            }
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        parent.clear();
        parent.extend(0..groups.len());
        for (_, gi, gj, from, delta) in edges.drain(..) {
            if union(&mut parent, gi, gj) {
                out.extend(span((from, from + delta), (true, true), around, written));
            }
        }
    }
}

fn measured(axles: &[Axle]) -> Vec<(V3, V3)> {
    let beside = |own: usize, way: V3| {
        let mut others = axles.iter().enumerate().filter(|(index, _)| *index != own);
        others.any(|(_, other)| other.way.cross(way).size() < LEVEL)
    };
    let all = axles.iter().enumerate();
    all.filter(|(index, axle)| axle.square() || beside(*index, axle.way))
        .map(|(_, axle)| (axle.at, axle.way))
        .collect()
}

fn apart(axles: &[Axle], around: Box3, written: &Written, out: &mut Vec<Size>) {
    span_tree(&measured(axles), around, written, out);
}

struct Hole {
    at: V3,
    r: f64,
    host: Option<Box3>,
}

struct Row {
    perp: f64,
    coords: Vec<f64>,
    bounds: Option<Box3>,
}

#[derive(Clone, Copy)]
struct Face {
    normal: V3,
    u: V3,
    v: V3,
}

const FACES: [Face; 3] = [
    Face {
        normal: V3::Z,
        u: V3::X,
        v: V3::Y,
    },
    Face {
        normal: V3::Y,
        u: V3::Z,
        v: V3::X,
    },
    Face {
        normal: V3::X,
        u: V3::Y,
        v: V3::Z,
    },
];

fn crosses_face(bounds: Box3, normal: V3, low: f64) -> bool {
    bounds.low.dot(normal) < low + FOOT && bounds.high.dot(normal) > low + FOOT
}

fn hole_host(
    body: &Body,
    at: V3,
    face: Face,
    low: f64,
    fallback: &mut Option<Option<Box3>>,
) -> Option<Box3> {
    let probe = face.u * at.dot(face.u) + face.v * at.dot(face.v) + face.normal * (low + FOOT);
    let found = body
        .leaves
        .iter()
        .filter(|leaf| {
            !leaf.cut
                && crosses_face(leaf.bounds, face.normal, low)
                && leaf.bounds.holds(probe, SAME)
        })
        .fold(None, |acc: Option<Box3>, leaf| {
            Some(acc.map_or(leaf.bounds, |prev| prev.joined(&leaf.bounds)))
        });
    found.or_else(|| *fallback.get_or_insert_with(|| body.bounds()))
}

fn best_row(holes: &[Hole], way: V3, perp: V3) -> Option<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for hole in holes {
        let (u, v) = (hole.at.dot(way), hole.at.dot(perp));
        let slot = match rows.iter_mut().find(|row| (row.perp - v).abs() < SAME) {
            Some(row) => row,
            None => {
                rows.push(Row {
                    perp: v,
                    coords: Vec::new(),
                    bounds: None,
                });
                let last = rows.len() - 1;
                rows.get_mut(last)?
            }
        };
        slot.coords.push(u);
        if let Some(host) = hole.host {
            slot.bounds = Some(slot.bounds.map_or(host, |prev| prev.joined(&host)));
        }
    }
    for row in &mut rows {
        row.coords.sort_by(f64::total_cmp);
        row.coords.dedup_by(|a, b| (*a - *b).abs() < SAME);
    }
    rows.into_iter().max_by(|a, b| {
        a.coords
            .len()
            .cmp(&b.coords.len())
            .then_with(|| b.perp.total_cmp(&a.perp))
    })
}

fn has_nearby_hole(
    holes: &[Hole],
    grid: &HashMap<(i64, i64), Vec<usize>>,
    at: V3,
    key: Option<(i64, i64)>,
) -> bool {
    let Some((cx, cy)) = key else {
        return holes.iter().any(|own| (own.at - at).size() < SAME);
    };
    for dx in -1_i64..=1 {
        for dy in -1_i64..=1 {
            if grid.get(&(cx + dx, cy + dy)).is_some_and(|bucket| {
                bucket.iter().any(|&idx| {
                    holes
                        .get(idx)
                        .is_some_and(|own| (own.at - at).size() < SAME)
                })
            }) {
                return true;
            }
        }
    }
    false
}

fn holes_on(bodies: &[Body], reach: Box3, face: Face) -> (f64, Vec<Hole>) {
    let low = reach.low.dot(face.normal);
    let mut holes: Vec<Hole> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for body in bodies {
        let mut fallback: Option<Option<Box3>> = None;
        for leaf in body.leaves.iter().filter(|leaf| leaf.cut) {
            let Shape::Turn { outline, .. } = &leaf.shape else {
                continue;
            };
            let aligned = leaf.pose.x.dot(face.normal).abs() > 1.0 - LEVEL;
            if aligned && crosses_face(leaf.bounds, face.normal, low) {
                let (u, v) = (leaf.pose.at.dot(face.u), leaf.pose.at.dot(face.v));
                let at = face.u * u + face.v * v + face.normal * low;
                let key = cell_key(u, v, CELL);
                if !has_nearby_hole(&holes, &grid, at, key) {
                    let host = hole_host(body, at, face, low, &mut fallback);
                    let idx = holes.len();
                    holes.push(Hole {
                        at,
                        r: outline.bounds().1.1,
                        host,
                    });
                    if let Some(cell) = key {
                        grid.entry(cell).or_default().push(idx);
                    }
                }
            }
        }
    }
    let alike = |r: f64| holes.iter().filter(|own| (own.r - r).abs() < SAME).count();
    let r = holes.iter().map(|own| own.r);
    let r = r.max_by(|a, b| alike(*a).cmp(&alike(*b)).then(a.total_cmp(b)));
    holes.retain(|own| r.is_some_and(|r| (own.r - r).abs() < SAME));
    (low, holes)
}

fn feet(bodies: &[Body], axles: &[Axle], reach: Box3, written: &Written, out: &mut Vec<Size>) {
    let Some((face, low, holes)) = FACES.into_iter().enumerate().find_map(|(index, face)| {
        if index > 0
            && axles
                .iter()
                .any(|axle| axle.way.dot(face.normal).abs() > 1.0 - LEVEL)
        {
            return None;
        }
        let (low, holes) = holes_on(bodies, reach, face);
        let min_count = if index == 0 { 1 } else { 2 };
        (holes.len() >= min_count).then_some((face, low, holes))
    }) else {
        return;
    };
    for (way, perp) in [(face.u, face.v), (face.v, face.u)] {
        let Some(row) = best_row(&holes, way, perp) else {
            continue;
        };
        let (Some(&first), Some(&last)) = (row.coords.first(), row.coords.last()) else {
            continue;
        };
        let pt = |u: f64| way * u + perp * row.perp + face.normal * low;
        let host = row.bounds.unwrap_or(reach);
        let (edge_low, edge_high) = (host.low.dot(way), host.high.dot(way));
        if row.coords.len() >= 2 {
            if first - edge_low > LEAST {
                out.extend(span(
                    (pt(edge_low), pt(first)),
                    (false, true),
                    host,
                    written,
                ));
            }
            let pairs = row.coords.windows(2).filter(|_| row.coords.len() > 2);
            for pair in pairs {
                if let [u, v] = *pair {
                    out.extend(span((pt(u), pt(v)), (true, true), host, written));
                }
            }
            if edge_high - last > LEAST {
                out.extend(span(
                    (pt(last), pt(edge_high)),
                    (true, false),
                    host,
                    written,
                ));
            }
        }
        let host_len = edge_high - edge_low;
        let reach_len = reach.high.dot(way) - reach.low.dot(way);
        if row.bounds.is_some() && reach_len - host_len > LEAST {
            out.extend(span(
                (pt(edge_low), pt(edge_high)),
                (false, false),
                host,
                written,
            ));
        }
        out.extend(span((pt(first), pt(last)), (true, true), host, written));
    }
}

pub(crate) fn sizes(
    bodies: &[Body],
    axles: &[Axle],
    tails: Vec<Tail>,
    (reach, known): (Box3, &[Size]),
    written: &Written,
) -> Vec<Size> {
    let mut out = Vec::new();
    let groups: Vec<&[usize]> = axles.iter().map(|axle| axle.group.as_slice()).collect();
    let owners: Vec<usize> = axles
        .iter()
        .flat_map(|axle| axle.owners().iter().copied())
        .collect();
    envelope::sizes(bodies, &groups, &owners, reach, written, &mut out);
    if !axles.is_empty() {
        apart(axles, reach, written, &mut out);
        if let Some((normal, main)) = FACES.into_iter().find_map(|face| {
            let mut heights: Vec<f64> = Vec::new();
            for axle in axles
                .iter()
                .filter(|axle| axle.way.dot(face.normal).abs() < LEVEL)
            {
                let h = axle.at.dot(face.normal);
                if !heights.iter().any(|own| (own - h).abs() < LEAST) {
                    heights.push(h);
                }
            }
            let lowest = heights.into_iter().reduce(f64::min)?;
            let axle = axles
                .iter()
                .find(|axle| (axle.at.dot(face.normal) - lowest).abs() < LEAST)?;
            Some((face.normal, axle))
        }) {
            let drop = main.at.dot(normal) - reach.low.dot(normal);
            let foot = main.at - normal * drop;
            out.extend(span((foot, main.at), (false, true), reach, written));
        }
        feet(bodies, axles, reach, written, &mut out);
        for tail in tails {
            out.extend(span(
                (tail.from, tail.to),
                (false, false),
                tail.around,
                written,
            ));
            out.push(tail.size);
        }
    }
    let mut kept: Vec<Size> = Vec::new();
    for size in out {
        if !known.iter().chain(&kept).any(|own| same(own, &size)) {
            kept.push(size);
        }
    }
    kept
}
