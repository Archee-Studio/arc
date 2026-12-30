use std::collections::HashMap;

use crate::ink::flat::cell_coord;
pub(crate) use crate::ink::flat::{Box2, P2};

fn as_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn i_f64(value: i64) -> f64 {
    i32::try_from(value).map_or(0.0, f64::from)
}

fn to_usize(value: f64) -> usize {
    cell_coord(value, 1.0)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}

fn to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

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
            self.low.x + (as_f64(i) + 0.5) * self.cell,
            self.low.y + (as_f64(j) + 0.5) * self.cell,
        )
    }

    fn index(&self, i: usize, j: usize) -> usize {
        j * self.nx + i
    }

    fn neighbor(&self, i: usize, j: usize, di: i64, dj: i64) -> Option<usize> {
        let a = usize::try_from(to_i64(i) + di).ok()?;
        let b = usize::try_from(to_i64(j) + dj).ok()?;
        (a < self.nx && b < self.ny).then(|| self.index(a, b))
    }
}

fn near(grid: &Grid, from: &[bool]) -> Vec<f64> {
    let big = 1e9;
    let mut dist: Vec<f64> = from.iter().map(|on| if *on { 0.0 } else { big }).collect();
    let side = 1.0;
    let slant = std::f64::consts::SQRT_2;
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let here = grid.index(i, j);
            let mut best = dist.get(here).copied().unwrap_or(big);
            for (di, dj, w) in [(-1i64, 0i64, side), (0, -1, side), (-1, -1, slant), (1, -1, slant)] {
                if let Some(other) = grid.neighbor(i, j, di, dj).and_then(|k| dist.get(k)) {
                    best = best.min(*other + w);
                }
            }
            if let Some(slot) = dist.get_mut(here) {
                *slot = best;
            }
        }
    }
    for j in (0..grid.ny).rev() {
        for i in (0..grid.nx).rev() {
            let here = grid.index(i, j);
            let mut best = dist.get(here).copied().unwrap_or(big);
            for (di, dj, w) in [(1i64, 0i64, side), (0, 1, side), (1, 1, slant), (-1, 1, slant)] {
                if let Some(other) = grid.neighbor(i, j, di, dj).and_then(|k| dist.get(k)) {
                    best = best.min(*other + w);
                }
            }
            if let Some(slot) = dist.get_mut(here) {
                *slot = best;
            }
        }
    }
    dist
}

fn outline(grid: &Grid, inside: &[bool]) -> Vec<P2> {
    let on = |i: i64, j: i64| {
        let (Ok(a), Ok(b)) = (usize::try_from(i), usize::try_from(j)) else {
            return false;
        };
        a < grid.nx && b < grid.ny && inside.get(grid.index(a, b)).copied().unwrap_or(false)
    };
    let mut edges: HashMap<(i64, i64), Vec<(i64, i64)>> = HashMap::new();
    for j in 0..to_i64(grid.ny) {
        for i in 0..to_i64(grid.nx) {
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
        .map(|(i, j)| P2::new(grid.low.x + i_f64(*i) * grid.cell, grid.low.y + i_f64(*j) * grid.cell))
        .collect()
}

fn resampled(ring: &[P2], step: f64) -> Vec<P2> {
    let count = ring.len();
    let mut lengths = Vec::with_capacity(count);
    let mut total = 0.0;
    for index in 0..count {
        lengths.push(total);
        if let (Some(a), Some(b)) = (ring.get(index), ring.get((index + 1) % count)) {
            total += a.to(*b);
        }
    }
    let parts = to_usize((total / step).ceil().max(8.0));
    let mut out = Vec::with_capacity(parts);
    let mut seg = 0;
    for part in 0..parts {
        let want = total * as_f64(part) / as_f64(parts);
        while seg + 1 < count && lengths.get(seg + 1).is_some_and(|len| *len <= want) {
            seg += 1;
        }
        let (Some(a), Some(b), Some(from)) = (ring.get(seg), ring.get((seg + 1) % count), lengths.get(seg)) else {
            continue;
        };
        let len = a.to(*b).max(1e-12);
        out.push(a.mix(*b, ((want - *from) / len).clamp(0.0, 1.0)));
    }
    out
}

fn softened(ring: &[P2], reach: usize) -> Vec<P2> {
    let count = ring.len();
    let weights: Vec<f64> = (0..=2 * reach)
        .map(|k| {
            let d = as_f64(k) - as_f64(reach);
            (-d * d / (2.0 * (as_f64(reach) / 2.5).powi(2))).exp()
        })
        .collect();
    let sum: f64 = weights.iter().sum();
    (0..count)
        .map(|index| {
            let (mut x, mut y) = (0.0, 0.0);
            for (k, w) in weights.iter().enumerate() {
                if let Some(p) = ring.get((index + k + count * 4 - reach) % count) {
                    x += w * p.x;
                    y += w * p.y;
                }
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
        nx: to_usize((wide / cell).ceil()) + 1,
        ny: to_usize((tall / cell).ceil()) + 1,
    };
    let count = grid.nx * grid.ny;
    let mut metal = vec![false; count];
    let mut wanted = vec![false; count];
    let pad = PAD * paper;
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let p = grid.at(i, j);
            let k = grid.index(i, j);
            if let Some(slot) = metal.get_mut(k) {
                *slot = solid(p);
            }
            if let Some(slot) = wanted.get_mut(k) {
                *slot = want.iter().any(|b| {
                    let dx = (b.low.x - p.x).max(p.x - b.high.x).max(0.0);
                    let dy = (b.low.y - p.y).max(p.y - b.high.y).max(0.0);
                    dx.hypot(dy) <= pad
                });
            }
        }
    }
    let air: Vec<bool> = metal.iter().map(|m| !*m).collect();
    let from_wanted = near(&grid, &wanted);
    let from_air = near(&grid, &air);
    let reach = NEAR * paper / cell;
    let mut open: Vec<bool> = (0..count)
        .map(|k| {
            let want_on = wanted.get(k).copied().unwrap_or(false);
            let metal_on = metal.get(k).copied().unwrap_or(false);
            let near_want = from_wanted.get(k).is_some_and(|d| *d < reach);
            let near_air = from_air.get(k).is_some_and(|d| *d < reach);
            want_on || (metal_on && near_want && near_air)
        })
        .collect();
    let from_open = near(&grid, &open);
    let spill = SPILL * paper / cell;
    for ((cell_open, cell_metal), dist) in open.iter_mut().zip(&metal).zip(&from_open) {
        *cell_open = *cell_open || (!*cell_metal && *dist < spill);
    }
    let seal = SEAL * paper / cell;
    let grown: Vec<bool> = near(&grid, &open).iter().map(|d| *d < seal).collect();
    let outside: Vec<bool> = grown.iter().map(|g| !*g).collect();
    let back = near(&grid, &outside);
    for (cell_open, dist) in open.iter_mut().zip(&back) {
        *cell_open = *dist >= seal;
    }
    let ring = outline(&grid, &open);
    if ring.len() < 4 {
        return None;
    }
    let mut ring = resampled(&ring, STEP * paper);
    let reach = to_usize(((SOFT * paper) / (STEP * paper)).round().max(1.0));
    for _ in 0..PASSES {
        ring = softened(&ring, reach);
    }
    Some(ring)
}
