use std::collections::BTreeMap;
use std::f64::consts::TAU;

use arc_geom::SpatialIndex;

use super::flat::Flat;
use super::joined::{Cell, cell};

const SNAP: f64 = 0.01;
const NUDGE: f64 = 0.05;
const RAY: f64 = 0.7123;
const LONGEST: usize = 20_000;

pub(super) type Spot = [f64; 2];
type Edge = [Spot; 2];

fn less(a: Spot, b: Spot) -> Spot {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: Spot, b: Spot) -> f64 {
    a[0].mul_add(b[1], -(a[1] * b[0]))
}

fn dot(a: Spot, b: Spot) -> f64 {
    a[0].mul_add(b[0], a[1] * b[1])
}

fn along([a, b]: Edge, part: f64) -> Spot {
    let way = less(b, a);
    [way[0].mul_add(part, a[0]), way[1].mul_add(part, a[1])]
}

fn length([a, b]: Edge) -> f64 {
    let way = less(b, a);
    way[0].hypot(way[1])
}

fn touches(own: Edge, other: Edge) -> Vec<f64> {
    let (way, next) = (less(own[1], own[0]), less(other[1], other[0]));
    let (size, turn) = (length(own), cross(way, next));
    let mut out: Vec<f64> = other
        .iter()
        .filter_map(|end| {
            let far = less(*end, own[0]);
            let off = cross(way, far).abs() / size;
            (off <= SNAP).then(|| dot(way, far) / (size * size))
        })
        .collect();
    if turn.abs() > size * length(other) * 1e-9 {
        let far = less(other[0], own[0]);
        let part = cross(far, next) / turn;
        let there = cross(far, way) / turn;
        if (0.0..=1.0).contains(&there) {
            out.push(part);
        }
    }
    out.retain(|part| part * size > SNAP && (1.0 - part) * size > SNAP);
    out
}

fn split(edges: &[Edge]) -> Vec<Edge> {
    let boxes: Vec<[f64; 4]> = edges
        .iter()
        .map(|own| {
            let [x0, y0, x1, y1] = around(&[*own]);
            [x0 - SNAP, y0 - SNAP, x1 + SNAP, y1 + SNAP]
        })
        .collect();
    let index = SpatialIndex::bulk_load(&boxes);
    let cut = edges
        .iter()
        .zip(&boxes)
        .flat_map(|(own, [x0, y0, x1, y1])| {
            let others = index.query_rect(*x0, *y0, *x1, *y1);
            let others = others.into_iter().filter_map(|at| edges.get(at));
            let mut parts: Vec<f64> = others.flat_map(|other| touches(*own, *other)).collect();
            parts.extend([0.0, 1.0]);
            parts.sort_by(f64::total_cmp);
            let next = parts.iter().skip(1).copied().collect::<Vec<_>>();
            let pairs = parts.into_iter().zip(next);
            pairs
                .map(|(a, b)| [along(*own, a), along(*own, b)])
                .filter(|own| length(*own) > SNAP)
                .collect::<Vec<_>>()
        });
    cut.collect()
}

#[derive(Default)]
struct Nodes {
    spots: Vec<Spot>,
    cells: BTreeMap<Cell, usize>,
}

impl Nodes {
    fn node(&mut self, spot: Spot) -> usize {
        let near = |side| cell(spot, SNAP * 2.0, side);
        for side in super::joined::around() {
            if let Some(at) = self.cells.get(&near(side)) {
                return *at;
            }
        }
        self.cells.insert(near([0, 0]), self.spots.len());
        self.spots.push(spot);
        self.spots.len() - 1
    }

    fn at(&self, node: usize) -> Spot {
        self.spots.get(node).copied().unwrap_or_default()
    }

    fn turn(&self, from: usize, back: usize, to: usize) -> f64 {
        let (own, back) = (
            less(self.at(to), self.at(from)),
            less(self.at(back), self.at(from)),
        );
        let turned = cross(own, back).atan2(dot(own, back)).rem_euclid(TAU);
        if turned <= 1e-9 { TAU } else { turned }
    }

    fn hit(&self, spot: Spot, links: &BTreeMap<usize, Vec<usize>>) -> Option<(usize, usize)> {
        let (sin, cos) = RAY.sin_cos();
        let way = [cos, sin];
        let edges = links
            .iter()
            .flat_map(|(a, next)| next.iter().map(move |b| (*a, *b)));
        let hits = edges.filter_map(|(a, b)| {
            let (from, to) = (less(self.at(a), spot), less(self.at(b), spot));
            let (left, right) = (cross(way, from), cross(way, to));
            if left > 0.0 || right <= 0.0 {
                return None;
            }
            let reach = dot(way, along([from, to], left / (left - right)));
            (reach > 0.0).then_some((reach, (a, b)))
        });
        hits.min_by(|a, b| a.0.total_cmp(&b.0)).map(|own| own.1)
    }
}

fn around(edges: &[Edge]) -> [f64; 4] {
    let start = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let ends = edges.iter().flatten();
    ends.fold(start, |[x0, y0, x1, y1], [x, y]| {
        [x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y)]
    })
}

pub(super) struct Web {
    nodes: Nodes,
    links: BTreeMap<usize, Vec<usize>>,
}

impl Web {
    pub(super) fn of<'a>(flats: impl Iterator<Item = &'a Flat>) -> Self {
        let edges: Vec<Edge> = flats
            .flat_map(|own| {
                let next = own.points.iter().skip(1);
                let sides = own.points.iter().zip(next);
                sides.map(|(a, b)| [[a.x, a.y], [b.x, b.y]])
            })
            .filter(|own| length(*own) > SNAP)
            .collect();
        let mut nodes = Nodes::default();
        let mut links: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for own in split(&edges) {
            let [a, b] = own.map(|end| nodes.node(end));
            if a == b {
                continue;
            }
            for (from, to) in [(a, b), (b, a)] {
                let held = links.entry(from).or_default();
                if !held.contains(&to) {
                    held.push(to);
                }
            }
        }
        Self { nodes, links }
    }
}

pub(super) fn face(web: &Web, spot: Spot) -> Option<([f64; 4], Vec<Edge>)> {
    let Web { nodes, links } = web;
    let off = [
        [0.0, 0.0],
        [NUDGE, 0.0],
        [-NUDGE, 0.0],
        [0.0, NUDGE],
        [0.0, -NUDGE],
    ];
    let mut found = off.iter().filter_map(|[dx, dy]| {
        let out = walked(nodes, links, [spot[0] + dx, spot[1] + dy])?;
        Some((around(&out), out))
    });
    let first = found.next()?;
    let on = first.1.iter().any(|own| near(*own, spot));
    let size = |own: &([f64; 4], Vec<Edge>)| {
        let [x0, y0, x1, y1] = own.0;
        (x1 - x0) * (y1 - y0)
    };
    if on {
        found
            .chain([first])
            .min_by(|a, b| size(a).total_cmp(&size(b)))
    } else {
        Some(first)
    }
}

fn near([a, b]: Edge, spot: Spot) -> bool {
    let (way, far) = (less(b, a), less(spot, a));
    let part = (dot(way, far) / dot(way, way)).clamp(0.0, 1.0);
    length([along([a, b], part), spot]) <= SNAP
}

fn walked(nodes: &Nodes, links: &BTreeMap<usize, Vec<usize>>, spot: Spot) -> Option<Vec<Edge>> {
    let first = nodes.hit(spot, links)?;
    let (mut from, mut to) = first;
    let mut out = Vec::new();
    for _ in 0..LONGEST {
        out.push([nodes.at(from), nodes.at(to)]);
        let next = links.get(&to)?.iter().copied().min_by(|a, b| {
            nodes
                .turn(to, from, *a)
                .total_cmp(&nodes.turn(to, from, *b))
        })?;
        (from, to) = (to, next);
        if (from, to) == first {
            let area: f64 = out.iter().map(|[a, b]| cross(*a, *b)).sum();
            return (area > 0.0).then_some(out);
        }
    }
    None
}
