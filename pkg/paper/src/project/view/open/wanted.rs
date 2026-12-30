use std::collections::HashMap;

pub(crate) use crate::ink::flat::{Box2, P2};

const CELL: f64 = 0.4;
const MAX_CELLS: f64 = 420.0;
const PAD: f64 = 6.0;
const ROOM: f64 = 20.0;
const NEAR: f64 = 8.0;
const SPILL: f64 = 2.5;
const SOFT: f64 = 5.0;
const SEAL: f64 = 2.0;
const STEP: f64 = 1.2;
const PASSES: u32 = 3;

struct Grid {
    low: P2,
    cell: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    fn at(&self, i: usize, j: usize) -> P2 {
        P2::new(
            self.low.x + (i as f64 + 0.5) * self.cell,
            self.low.y + (j as f64 + 0.5) * self.cell,
        )
    }

    fn index(&self, i: usize, j: usize) -> usize {
        j * self.nx + i
    }
}

fn near(grid: &Grid, from: &[bool]) -> Vec<f64> {
    let big = 1e9;
    let mut dist: Vec<f64> = from.iter().map(|on| if *on { 0.0 } else { big }).collect();
    let side = 1.0;
    let slant = std::f64::consts::SQRT_2;
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let mut best = dist[grid.index(i, j)];
            for (di, dj, w) in [(-1i64, 0i64, side), (0, -1, side), (-1, -1, slant), (1, -1, slant)] {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a >= 0 && b >= 0 && (a as usize) < grid.nx && (b as usize) < grid.ny {
                    best = best.min(dist[grid.index(a as usize, b as usize)] + w);
                }
            }
            dist[grid.index(i, j)] = best;
        }
    }
    for j in (0..grid.ny).rev() {
        for i in (0..grid.nx).rev() {
            let mut best = dist[grid.index(i, j)];
            for (di, dj, w) in [(1i64, 0i64, side), (0, 1, side), (1, 1, slant), (-1, 1, slant)] {
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a >= 0 && b >= 0 && (a as usize) < grid.nx && (b as usize) < grid.ny {
                    best = best.min(dist[grid.index(a as usize, b as usize)] + w);
                }
            }
            dist[grid.index(i, j)] = best;
        }
    }
    dist
}

fn outline(grid: &Grid, inside: &[bool]) -> Vec<P2> {
    let on = |i: i64, j: i64| {
        i >= 0
            && j >= 0
            && (i as usize) < grid.nx
            && (j as usize) < grid.ny
            && inside[grid.index(i as usize, j as usize)]
    };
    let mut edges: HashMap<(i64, i64), Vec<(i64, i64)>> = HashMap::new();
    for j in 0..grid.ny as i64 {
        for i in 0..grid.nx as i64 {
            if !on(i, j) {
                continue;
            }
            if !on(i, j - 1) {
                edges.entry((i, j)).or_default().push((i + 1, j));
            }
            if !on(i + 1, j) {
                edges.entry((i + 1, j)).or_default().push((i + 1, j + 1));
            }
            if !on(i, j + 1) {
                edges.entry((i + 1, j + 1)).or_default().push((i, j + 1));
            }
            if !on(i - 1, j) {
                edges.entry((i, j + 1)).or_default().push((i, j));
            }
        }
    }
    let mut best: Vec<(i64, i64)> = Vec::new();
    let mut starts: Vec<(i64, i64)> = edges.keys().copied().collect();
    starts.sort_unstable();
    for start in starts {
        let mut loop_: Vec<(i64, i64)> = Vec::new();
        let mut here = start;
        while let Some(next) = edges.get_mut(&here).and_then(Vec::pop) {
            loop_.push(here);
            here = next;
            if here == start {
                break;
            }
        }
        if loop_.len() > best.len() {
            best = loop_;
        }
    }
    best.iter()
        .map(|(i, j)| P2::new(grid.low.x + *i as f64 * grid.cell, grid.low.y + *j as f64 * grid.cell))
        .collect()
}

fn resampled(ring: &[P2], step: f64) -> Vec<P2> {
    let count = ring.len();
    let mut lengths = Vec::with_capacity(count);
    let mut total = 0.0;
    for index in 0..count {
        lengths.push(total);
        total += ring[index].to(ring[(index + 1) % count]);
    }
    let parts = (total / step).ceil().max(8.0) as usize;
    let mut out = Vec::with_capacity(parts);
    let mut seg = 0;
    for part in 0..parts {
        let want = total * part as f64 / parts as f64;
        while seg + 1 < count && lengths[seg + 1] <= want {
            seg += 1;
        }
        let (a, b) = (ring[seg], ring[(seg + 1) % count]);
        let len = a.to(b).max(1e-12);
        out.push(a.mix(b, ((want - lengths[seg]) / len).clamp(0.0, 1.0)));
    }
    out
}

fn softened(ring: &[P2], reach: usize) -> Vec<P2> {
    let count = ring.len();
    let weights: Vec<f64> = (0..=2 * reach)
        .map(|k| {
            let d = k as f64 - reach as f64;
            (-d * d / (2.0 * (reach as f64 / 2.5).powi(2))).exp()
        })
        .collect();
    let sum: f64 = weights.iter().sum();
    (0..count)
        .map(|index| {
            let (mut x, mut y) = (0.0, 0.0);
            for (k, w) in weights.iter().enumerate() {
                let p = ring[(index + k + count * 4 - reach) % count];
                x += w * p.x;
                y += w * p.y;
            }
            P2::new(x / sum, y / sum)
        })
        .collect()
}

pub(crate) fn room(want: &[Box2], scale: f64) -> Option<Box2> {
    let paper = 1.0 / scale.max(1e-9);
    let all = want.iter().flat_map(|b| [b.low, b.high]);
    Box2::around(all).map(|b| b.padded(ROOM * paper))
}

pub(crate) fn shape(want: &[Box2], solid: &dyn Fn(P2) -> bool, scale: f64) -> Option<Vec<P2>> {
    let paper = 1.0 / scale.max(1e-9);
    let area = room(want, scale)?.padded((NEAR + SPILL + 2.0 + PAD - ROOM) * paper);
    let wide = area.high.x - area.low.x;
    let tall = area.high.y - area.low.y;
    let cell = (CELL * paper).max(wide.max(tall) / MAX_CELLS);
    let grid = Grid {
        low: area.low,
        cell,
        nx: (wide / cell).ceil() as usize + 1,
        ny: (tall / cell).ceil() as usize + 1,
    };
    let count = grid.nx * grid.ny;
    let mut metal = vec![false; count];
    let mut wanted = vec![false; count];
    let pad = PAD * paper;
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let p = grid.at(i, j);
            let k = grid.index(i, j);
            metal[k] = solid(p);
            wanted[k] = want.iter().any(|b| {
                let dx = (b.low.x - p.x).max(p.x - b.high.x).max(0.0);
                let dy = (b.low.y - p.y).max(p.y - b.high.y).max(0.0);
                dx.hypot(dy) <= pad
            });
        }
    }
    let air: Vec<bool> = metal.iter().map(|m| !*m).collect();
    let from_wanted = near(&grid, &wanted);
    let from_air = near(&grid, &air);
    let reach = NEAR * paper / cell;
    let mut open: Vec<bool> = (0..count)
        .map(|k| wanted[k] || (metal[k] && from_wanted[k] < reach && from_air[k] < reach))
        .collect();
    let from_open = near(&grid, &open);
    let spill = SPILL * paper / cell;
    for k in 0..count {
        open[k] = open[k] || (!metal[k] && from_open[k] < spill);
    }
    let seal = SEAL * paper / cell;
    let grown: Vec<bool> = near(&grid, &open).iter().map(|d| *d < seal).collect();
    let outside: Vec<bool> = grown.iter().map(|g| !*g).collect();
    let back = near(&grid, &outside);
    for k in 0..count {
        open[k] = back[k] >= seal;
    }
    let ring = outline(&grid, &open);
    if ring.len() < 4 {
        return None;
    }
    let mut ring = resampled(&ring, STEP * paper);
    let reach = ((SOFT * paper) / (STEP * paper)).round().max(1.0) as usize;
    for _ in 0..PASSES {
        ring = softened(&ring, reach);
    }
    Some(ring)
}
