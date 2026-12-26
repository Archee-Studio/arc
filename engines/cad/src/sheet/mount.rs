mod envelope;

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use arc_solid::{Body, Box3, Shape, V3};

use super::axle::Axle;
use super::deal::same_axial_span;
use super::mate::Tail;
use crate::flat::cell_coord;
use crate::marks::{Base, Size, Written};

const LEAST: f64 = 2.0;
const FOOT: f64 = 1.0;
const CELL: f64 = 1.0;
const LEVEL: f64 = 1e-6;
const SAME: f64 = 1e-3;
const SPAN_CELL: f64 = 2e-3;

#[derive(Default)]
struct FxHash {
    state: u64,
}

impl Hasher for FxHash {
    fn finish(&self) -> u64 {
        self.state
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.state;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.state = h;
    }

    fn write_u64(&mut self, i: u64) {
        self.state = (self.state.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_i64(&mut self, i: i64) {
        self.write_u64(u64::from_ne_bytes(i.to_ne_bytes()));
    }
}

struct FlatBuckets {
    head: HashMap<i64, usize, BuildHasherDefault<FxHash>>,
    next: Vec<usize>,
    vals: Vec<usize>,
}

impl FlatBuckets {
    fn with_capacity(cap: usize) -> Self {
        Self {
            head: HashMap::with_capacity_and_hasher(cap, BuildHasherDefault::default()),
            next: Vec::with_capacity(cap),
            vals: Vec::with_capacity(cap),
        }
    }

    fn push(&mut self, key: i64, val: usize) {
        let nid = self.vals.len();
        self.vals.push(val);
        let prev = self.head.insert(key, nid).unwrap_or(usize::MAX);
        self.next.push(prev);
    }

    fn get_head(&self, key: i64) -> usize {
        self.head.get(&key).copied().unwrap_or(usize::MAX)
    }
}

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
        parent.clear();
        parent.extend(0..group.len());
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

fn apart(axles: &[Axle], around: Box3, written: &Written, out: &mut Vec<Size>) {
    let axes: Vec<(V3, V3)> = axles.iter().map(|axle| (axle.at, axle.way)).collect();
    span_tree(&axes, around, written, out);
}

struct Hole {
    at: V3,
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
    let mut buckets = FlatBuckets::with_capacity(holes.len());
    let mut fallback: Vec<usize> = Vec::new();
    for hole in holes {
        let (u, v) = (hole.at.dot(way), hole.at.dot(perp));
        let key = cell_coord(v, SAME);
        let mut best: Option<usize> = None;
        if let Some(b) = key {
            for nb in [b - 1, b, b + 1] {
                let mut cur = buckets.get_head(nb);
                while cur != usize::MAX {
                    if let Some(&idx) = buckets.vals.get(cur)
                        && best.is_none_or(|cur_best| idx < cur_best)
                        && rows.get(idx).is_some_and(|row| (row.perp - v).abs() < SAME)
                    {
                        best = Some(idx);
                    }
                    cur = buckets.next.get(cur).copied().unwrap_or(usize::MAX);
                }
            }
        }
        for &idx in &fallback {
            if best.is_some_and(|cur_best| idx >= cur_best) {
                continue;
            }
            if rows.get(idx).is_some_and(|row| (row.perp - v).abs() < SAME) {
                best = Some(idx);
            }
        }
        let slot = match best {
            Some(idx) => rows.get_mut(idx)?,
            None => {
                let idx = rows.len();
                rows.push(Row {
                    perp: v,
                    coords: Vec::new(),
                    bounds: None,
                });
                if let Some(b) = key {
                    buckets.push(b, idx);
                } else {
                    fallback.push(idx);
                }
                rows.get_mut(idx)?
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
            let aligned = matches!(leaf.shape, Shape::Turn { .. })
                && leaf.pose.x.dot(face.normal).abs() > 1.0 - LEVEL;
            if aligned && crosses_face(leaf.bounds, face.normal, low) {
                let (u, v) = (leaf.pose.at.dot(face.u), leaf.pose.at.dot(face.v));
                let at = face.u * u + face.v * v + face.normal * low;
                let key = cell_key(u, v, CELL);
                if !has_nearby_hole(&holes, &grid, at, key) {
                    let host = hole_host(body, at, face, low, &mut fallback);
                    let idx = holes.len();
                    holes.push(Hole { at, host });
                    if let Some(cell) = key {
                        grid.entry(cell).or_default().push(idx);
                    }
                }
            }
        }
    }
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
        if row.coords.len() >= 3 {
            if first - edge_low > LEAST {
                out.extend(span(
                    (pt(edge_low), pt(first)),
                    (false, true),
                    host,
                    written,
                ));
            }
            for pair in row.coords.windows(2) {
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

fn span_len(size: &Size) -> Option<f64> {
    match size {
        Size::Span { value, .. } => Some(*value),
        _ => None,
    }
}

fn has_span(
    pool: &[Size],
    buckets: &FlatBuckets,
    fallback: &[usize],
    size: &Size,
    key: Option<i64>,
) -> bool {
    if let Some(b) = key {
        for nb in [b - 1, b, b + 1] {
            let mut cur = buckets.get_head(nb);
            while cur != usize::MAX {
                if let Some(&idx) = buckets.vals.get(cur)
                    && pool.get(idx).is_some_and(|own| same(own, size))
                {
                    return true;
                }
                cur = buckets.next.get(cur).copied().unwrap_or(usize::MAX);
            }
        }
    }
    fallback
        .iter()
        .any(|&idx| pool.get(idx).is_some_and(|own| same(own, size)))
}

fn index_span(buckets: &mut FlatBuckets, fallback: &mut Vec<usize>, size: &Size, idx: usize) {
    if let Some(len) = span_len(size) {
        if let Some(b) = cell_coord(len, SPAN_CELL) {
            buckets.push(b, idx);
        } else {
            fallback.push(idx);
        }
    }
}

fn dedup_sizes(known: &[Size], out: Vec<Size>) -> Vec<Size> {
    let mut known_buckets = FlatBuckets::with_capacity(known.len());
    let mut known_fallback = Vec::new();
    for (idx, size) in known.iter().enumerate() {
        index_span(&mut known_buckets, &mut known_fallback, size, idx);
    }
    let mut kept: Vec<Size> = Vec::with_capacity(out.len());
    let mut kept_buckets = FlatBuckets::with_capacity(out.len());
    let mut kept_fallback = Vec::new();
    for size in out {
        if let Some(len) = span_len(&size) {
            let key = cell_coord(len, SPAN_CELL);
            if has_span(known, &known_buckets, &known_fallback, &size, key)
                || has_span(&kept, &kept_buckets, &kept_fallback, &size, key)
            {
                continue;
            }
            let idx = kept.len();
            if let Some(b) = key {
                kept_buckets.push(b, idx);
            } else {
                kept_fallback.push(idx);
            }
        }
        kept.push(size);
    }
    kept
}

pub(super) fn sizes(
    bodies: &[Body],
    axles: &[Axle],
    tails: Vec<Tail>,
    (reach, known): (Box3, &[Size]),
    written: &Written,
) -> Vec<Size> {
    let mut out = Vec::new();
    let groups: Vec<&[usize]> = axles.iter().map(|axle| axle.group.as_slice()).collect();
    let owners: Vec<usize> = axles.iter().map(|axle| axle.own).collect();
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
    dedup_sizes(known, out)
}

#[cfg(test)]
#[path = "mount.test.rs"]
mod tests;
