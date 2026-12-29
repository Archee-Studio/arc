use std::collections::HashMap;

pub(crate) use crate::ink::flat::{P2, Path2};
use crate::project::view::section::{GAP, SNAP};

const ALIKE: f64 = 1.005;
const AHEAD: f64 = 0.5;

fn ends(path: &Path2) -> (P2, P2) {
    (path.at(0.0), path.at(1.0))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "spatial hash bucket index quantized by SNAP tolerance"
)]
fn bucket(value: f64) -> i64 {
    (value / SNAP).floor() as i64
}

fn cell(p: P2) -> (i64, i64) {
    (bucket(p.x), bucket(p.y))
}

struct PointIndex {
    buckets: HashMap<(i64, i64), Vec<P2>>,
}

impl PointIndex {
    fn new(start: P2) -> Self {
        let mut buckets: HashMap<(i64, i64), Vec<P2>> = HashMap::new();
        buckets.insert(cell(start), vec![start]);
        Self { buckets }
    }

    fn contains(&self, p: P2) -> bool {
        let (cx, cy) = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(items) = self.buckets.get(&(cx + dx, cy + dy))
                    && items.iter().any(|known| known.to(p) < SNAP)
                {
                    return true;
                }
            }
        }
        false
    }

    fn insert(&mut self, p: P2) {
        self.buckets.entry(cell(p)).or_default().push(p);
    }
}

type EdgeBuckets = HashMap<(i64, i64), Vec<(usize, P2, P2)>>;

struct EdgeIndex {
    buckets: EdgeBuckets,
}

impl EdgeIndex {
    fn build(paths: &[Path2]) -> Self {
        let mut buckets: EdgeBuckets = HashMap::new();
        for (index, path) in paths.iter().enumerate() {
            let (a, b) = ends(path);
            buckets.entry(cell(a)).or_default().push((index, a, b));
            buckets.entry(cell(b)).or_default().push((index, b, a));
        }
        Self { buckets }
    }

    fn neighbors(&self, p: P2, out: &mut Vec<(usize, P2)>) {
        out.clear();
        let (cx, cy) = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(items) = self.buckets.get(&(cx + dx, cy + dy)) {
                    for &(index, near_end, far_end) in items {
                        if near_end.to(p) < SNAP {
                            out.push((index, far_end));
                        }
                    }
                }
            }
        }
        out.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
    }
}

fn route_with(
    index: &EdgeIndex,
    count: usize,
    (from, to): (P2, P2),
    fits: &dyn Fn(usize, P2, P2) -> bool,
) -> Option<Vec<usize>> {
    let mut seen = PointIndex::new(from);
    let mut visited = vec![false; count];
    let mut parents: Vec<Option<(usize, usize)>> = vec![None];
    let mut open: Vec<(P2, usize)> = vec![(from, 0)];
    let mut adj: Vec<(usize, P2)> = Vec::new();
    while let Some((at, node_id)) = open.pop() {
        if at.to(to) < SNAP {
            let mut way = Vec::new();
            let mut cur = node_id;
            while let Some(Some((prev, edge_idx))) = parents.get(cur) {
                way.push(*edge_idx);
                cur = *prev;
            }
            way.reverse();
            return Some(way);
        }
        index.neighbors(at, &mut adj);
        for &(edge_idx, next) in &adj {
            if visited.get(edge_idx).copied().unwrap_or(true) || !fits(edge_idx, at, next) {
                continue;
            }
            if next.to(to) >= SNAP && seen.contains(next) {
                continue;
            }
            if let Some(flag) = visited.get_mut(edge_idx) {
                *flag = true;
            }
            seen.insert(next);
            let next_id = parents.len();
            parents.push(Some((node_id, edge_idx)));
            open.push((next, next_id));
        }
    }
    None
}

pub(crate) fn route(
    paths: &[Path2],
    (from, to): (P2, P2),
    fits: &dyn Fn(usize, P2, P2) -> bool,
) -> Option<Vec<usize>> {
    let index = EdgeIndex::build(paths);
    route_with(&index, paths.len(), (from, to), fits)
}

pub(crate) fn twice(paths: &mut Vec<Path2>) {
    let mut index = 0;
    while let Some(own) = paths.get(index) {
        let (a, b) = ends(own);
        let long = own.length();
        let chord = a.way(b);
        let along = |at: usize, p: P2, q: P2| {
            at != index && p.way(q).dot(chord) > AHEAD && q.to(b) < p.to(b)
        };
        let again = (long > GAP && !own.closed())
            .then(|| route(paths, (a, b), &along))
            .flatten()
            .is_some_and(|way| {
                let parts = way.iter().filter_map(|at| paths.get(*at));
                let sum: f64 = parts.map(Path2::length).sum();
                sum < long * ALIKE && long < sum * ALIKE
            });
        if again {
            paths.remove(index);
        } else {
            index += 1;
        }
    }
}
