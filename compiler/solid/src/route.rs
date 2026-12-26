mod geom;

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::body::Body;
use crate::vector::{Box3, V3};

pub use geom::segment_aabb_dist;
use geom::{EPS, min_segment_clearance, point_aabb_dist};

const DEFAULT_MAX_NODES: usize = 200_000;

#[derive(Clone, Copy, Debug, PartialEq, Error)]
pub enum RouteError {
    #[error("pipe radius must be finite and positive")]
    InvalidRadius,
    #[error("bend radius must exceed pipe radius")]
    InvalidBendRadius,
    #[error("clearance must be finite and non-negative")]
    InvalidClearance,
    #[error("grid step must be finite and positive")]
    InvalidStep,
    #[error("route contains a non-finite coordinate")]
    NonFinite,
    #[error("start point violates obstacle clearance")]
    StartBlocked,
    #[error("end point violates obstacle clearance")]
    EndBlocked,
    #[error("no obstacle-free route found after visiting {visited} nodes")]
    NoPath { visited: usize },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteRequest {
    pub start: V3,
    pub start_dir: V3,
    pub end: V3,
    pub end_dir: V3,
    pub pipe_radius: f64,
    pub bend_radius: f64,
    #[serde(default)]
    pub clearance: f64,
    #[serde(default)]
    pub step: f64,
    #[serde(default)]
    pub obstacles: Vec<Box3>,
    #[serde(default)]
    pub padding: f64,
    #[serde(default)]
    pub octilinear: bool,
    #[serde(default = "default_max_nodes")]
    pub max_nodes: usize,
}

const fn default_max_nodes() -> usize {
    DEFAULT_MAX_NODES
}

impl RouteRequest {
    #[must_use]
    pub fn from_bodies(
        start: V3,
        end: V3,
        pipe_radius: f64,
        bend_radius: f64,
        clearance: f64,
        bodies: &[Body],
    ) -> Self {
        let obstacles = bodies.iter().filter_map(Body::bounds).collect();
        Self {
            start,
            start_dir: V3::default(),
            end,
            end_dir: V3::default(),
            pipe_radius,
            bend_radius,
            clearance,
            step: 0.0,
            obstacles,
            padding: 0.0,
            octilinear: false,
            max_nodes: DEFAULT_MAX_NODES,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteResult {
    pub waypoints: Vec<V3>,
    pub min_obstacle_clearance: f64,
    pub total_length: f64,
    pub bends: usize,
    pub visited: usize,
}

type Cell = (i32, i32, i32);

#[derive(Clone, Copy, PartialEq, Eq)]
struct HeapItem {
    f_bits: u64,
    g_bits: u64,
    cell: Cell,
    dir: u8,
}

impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_bits
            .cmp(&self.f_bits)
            .then_with(|| other.g_bits.cmp(&self.g_bits))
            .then_with(|| other.cell.cmp(&self.cell))
            .then_with(|| other.dir.cmp(&self.dir))
    }
}

impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Copy)]
enum MoveGrid {
    Orthogonal,
    Octilinear,
}

fn finite_v3(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn dirs(grid: MoveGrid) -> Vec<(i32, i32, i32)> {
    if matches!(grid, MoveGrid::Orthogonal) {
        return vec![
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];
    }
    let mut out = Vec::with_capacity(26);
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if dx != 0 || dy != 0 || dz != 0 {
                    out.push((dx, dy, dz));
                }
            }
        }
    }
    out
}

fn simplify_path(raw: Vec<V3>) -> Vec<V3> {
    if raw.len() <= 2 {
        return raw;
    }
    let (Some(&first), Some(&last)) = (raw.first(), raw.last()) else {
        return raw;
    };
    let mut out = vec![first];
    for triple in raw.windows(3) {
        let [a, b, c] = *triple else { continue };
        let u = (b - a).unit();
        let v = (c - b).unit();
        if u.cross(v).size() > 1e-6 || u.dot(v) < 0.0 {
            out.push(b);
        }
    }
    out.push(last);
    out
}

fn measure_route(waypoints: &[V3], obstacles: &[Box3]) -> (f64, f64, usize) {
    let mut total_length = 0.0;
    let mut min_clear = f64::INFINITY;
    for pair in waypoints.windows(2) {
        let [a, b] = *pair else { continue };
        total_length += (b - a).size();
        min_clear = min_clear.min(min_segment_clearance(a, b, obstacles));
    }
    let bends = waypoints.len().saturating_sub(2);
    (total_length, min_clear, bends)
}

fn to_i32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = value.round();
    if rounded >= f64::from(i32::MAX) {
        i32::MAX
    } else if rounded <= f64::from(i32::MIN) {
        i32::MIN
    } else {
        format!("{rounded:.0}").parse::<i32>().unwrap_or(0)
    }
}

fn cell_of(p: V3, origin: V3, step: f64) -> Cell {
    (
        to_i32((p.x - origin.x) / step),
        to_i32((p.y - origin.y) / step),
        to_i32((p.z - origin.z) / step),
    )
}

fn world_of(cell: Cell, origin: V3, step: f64) -> V3 {
    origin
        + V3::new(
            f64::from(cell.0) * step,
            f64::from(cell.1) * step,
            f64::from(cell.2) * step,
        )
}

fn unit_or_none(v: V3) -> Option<V3> {
    let s = v.size();
    (s > EPS && finite_v3(v)).then(|| v * (1.0 / s))
}

pub fn route(req: &RouteRequest) -> Result<RouteResult, RouteError> {
    if !finite_v3(req.start) || !finite_v3(req.end) {
        return Err(RouteError::NonFinite);
    }
    if !req.pipe_radius.is_finite() || req.pipe_radius <= EPS {
        return Err(RouteError::InvalidRadius);
    }
    if !req.bend_radius.is_finite() || req.bend_radius <= req.pipe_radius {
        return Err(RouteError::InvalidBendRadius);
    }
    if !req.clearance.is_finite() || req.clearance < 0.0 {
        return Err(RouteError::InvalidClearance);
    }
    let min_clear = req.pipe_radius + req.clearance;
    if req
        .obstacles
        .iter()
        .any(|obs| point_aabb_dist(req.start, obs) < min_clear - EPS)
    {
        return Err(RouteError::StartBlocked);
    }
    if req
        .obstacles
        .iter()
        .any(|obs| point_aabb_dist(req.end, obs) < min_clear - EPS)
    {
        return Err(RouteError::EndBlocked);
    }
    let step = if req.step > EPS {
        req.step
    } else if req.step < 0.0 || !req.step.is_finite() {
        return Err(RouteError::InvalidStep);
    } else {
        (req.pipe_radius + req.clearance)
            .max((req.end - req.start).size() / 24.0)
            .max(1.0)
    };
    let mut bounds = Box3::around([req.start, req.end]).unwrap_or(Box3 {
        low: req.start,
        high: req.end,
    });
    for obs in &req.obstacles {
        bounds = bounds.joined(obs);
    }
    let pad = if req.padding > EPS {
        req.padding
    } else {
        (min_clear + step * 3.0).max(step * 4.0)
    };
    let domain = Box3 {
        low: bounds.low - V3::new(pad, pad, pad),
        high: bounds.high + V3::new(pad, pad, pad),
    };
    let origin = req.start;
    let start_cell: Cell = (0, 0, 0);
    let end_cell = cell_of(req.end, origin, step);
    let start_dir = unit_or_none(req.start_dir);
    let end_dir = unit_or_none(req.end_dir);
    let grid = if req.octilinear {
        MoveGrid::Octilinear
    } else {
        MoveGrid::Orthogonal
    };
    let neighbors = dirs(grid);
    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<(Cell, u8), f64> = HashMap::new();
    let mut came_from: HashMap<(Cell, u8), (Cell, u8)> = HashMap::new();
    let no_dir = u8::MAX;
    let h0 = (world_of(end_cell, origin, step) - req.start).size();
    g_score.insert((start_cell, no_dir), 0.0);
    open.push(HeapItem {
        f_bits: h0.to_bits(),
        g_bits: 0.0_f64.to_bits(),
        cell: start_cell,
        dir: no_dir,
    });
    let bend_penalty = step * 0.25;
    let mut visited = 0usize;
    let mut found: Option<(Cell, u8)> = None;
    let max_nodes = if req.max_nodes == 0 {
        DEFAULT_MAX_NODES
    } else {
        req.max_nodes
    };
    while let Some(cur) = open.pop() {
        let cur_g = f64::from_bits(cur.g_bits);
        if g_score
            .get(&(cur.cell, cur.dir))
            .is_some_and(|&best| cur_g > best + EPS)
        {
            continue;
        }
        visited += 1;
        if visited > max_nodes {
            break;
        }
        let cur_pos = world_of(cur.cell, origin, step);
        if cur.cell == end_cell
            && min_segment_clearance(cur_pos, req.end, &req.obstacles) >= min_clear - EPS
        {
            found = Some((cur.cell, cur.dir));
            break;
        }
        for (dir_idx, &(dx, dy, dz)) in neighbors.iter().enumerate() {
            let d_u8 = u8::try_from(dir_idx).unwrap_or(0);
            let (Some(nx), Some(ny), Some(nz)) = (
                cur.cell.0.checked_add(dx),
                cur.cell.1.checked_add(dy),
                cur.cell.2.checked_add(dz),
            ) else {
                continue;
            };
            let next_cell = (nx, ny, nz);
            let next_pos = world_of(next_cell, origin, step);
            if !domain.holds(next_pos, EPS) {
                continue;
            }
            let step_vec = next_pos - cur_pos;
            let step_unit = step_vec.unit();
            if cur.dir == no_dir
                && let Some(sd) = start_dir
                && step_unit.dot(sd) < -0.5
            {
                continue;
            }
            if min_segment_clearance(cur_pos, next_pos, &req.obstacles) < min_clear - EPS {
                continue;
            }
            let mut cost = step_vec.size();
            if cur.dir != no_dir && cur.dir != d_u8 {
                cost += bend_penalty;
            }
            if next_cell == end_cell
                && let Some(ed) = end_dir
                && step_unit.dot(ed) < -0.5
            {
                cost += step * 2.0;
            }
            let next_g = cur_g + cost;
            let key = (next_cell, d_u8);
            if g_score.get(&key).is_none_or(|&best| next_g + EPS < best) {
                g_score.insert(key, next_g);
                came_from.insert(key, (cur.cell, cur.dir));
                let h = (next_pos - req.end).size();
                open.push(HeapItem {
                    f_bits: (next_g + h).to_bits(),
                    g_bits: next_g.to_bits(),
                    cell: next_cell,
                    dir: d_u8,
                });
            }
        }
    }
    let Some(goal_key) = found else {
        return Err(RouteError::NoPath { visited });
    };
    let mut rev = vec![req.end];
    let mut cursor = goal_key;
    loop {
        let p = world_of(cursor.0, origin, step);
        if rev.last().is_none_or(|last| (p - *last).size() > EPS) {
            rev.push(p);
        }
        let Some(&prev) = came_from.get(&cursor) else {
            break;
        };
        cursor = prev;
    }
    rev.reverse();
    let waypoints = simplify_path(rev);
    let (total_length, actual_clear, bends) = measure_route(&waypoints, &req.obstacles);
    Ok(RouteResult {
        waypoints,
        min_obstacle_clearance: actual_clear,
        total_length,
        bends,
        visited,
    })
}

#[cfg(test)]
#[path = "route.test.rs"]
mod tests;
