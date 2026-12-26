use crate::geom::{Bounds2, Point2, Point3};
use crate::toolpath::{Move, Toolpath};
use serde::{Deserialize, Serialize};

use crate::cnc::error::CncError;
use crate::cnc::geom::Region;

const SLOT_KEEP: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct AnalyzeParams {
    pub tool_radius: f64,
    pub cell: f64,
    pub max_engagement: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct UncutPatch {
    pub bounds: Bounds2,
    pub area: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Coverage {
    pub cell: f64,
    pub pocket_area: f64,
    pub machined_area: f64,
    pub uncut_area: f64,
    pub patches: Vec<UncutPatch>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Slot {
    pub at: Point3,
    pub engagement: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Engagement {
    pub allowance: f64,
    pub worst: f64,
    pub worst_at: Option<Point3>,
    pub over_allowance: usize,
    pub full_width: usize,
    pub slots: Vec<Slot>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Analysis {
    pub coverage: Coverage,
    pub engagement: Engagement,
}

pub fn analyze(
    region: &Region,
    toolpath: &Toolpath,
    params: &AnalyzeParams,
) -> Result<Analysis, CncError> {
    let mut simulator = Simulator::new(region, params)?;
    let mut levels: Vec<f64> = Vec::new();
    for mov in &toolpath.moves {
        if !mov.kind.is_cut() {
            continue;
        }
        if !levels.iter().any(|z| (*z - mov.to.z).abs() <= 1e-6) {
            levels.push(mov.to.z);
        }
    }
    for z in levels {
        simulator.reset_level();
        let mut previous: Option<Point3> = None;
        for mov in &toolpath.moves {
            let from = previous.unwrap_or(mov.to);
            if mov.kind.is_cut() && (mov.to.z - z).abs() <= 1e-6 {
                simulator.cut_move(from, mov);
            } else if !mov.kind.is_cut() {
                simulator.mark_entry();
            }
            previous = Some(mov.to);
        }
    }
    Ok(Analysis {
        coverage: simulator.coverage(),
        engagement: simulator.engagement(),
    })
}

#[derive(Clone, Debug)]
struct Grid {
    origin: Point2,
    cell: f64,
    columns: usize,
    rows: usize,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a grid dimension is a small non-negative integer by construction"
)]
fn count(value: f64) -> usize {
    (value.ceil().max(1.0)) as usize
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a grid index is a small non-negative integer by construction"
)]
fn floor_index(value: f64, origin: f64, size: f64, limit: usize) -> Option<usize> {
    let raw = (value - origin) / size;
    if !raw.is_finite() || raw < 0.0 {
        return None;
    }
    let index = raw.floor() as usize;
    (index < limit).then_some(index)
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped range indices stay within 0..limit"
)]
fn clamped_low(value: f64, origin: f64, size: f64, limit: usize) -> Option<usize> {
    let raw = (value - origin) / size;
    if !raw.is_finite() {
        return None;
    }
    if raw < 0.0 {
        return Some(0);
    }
    let index = raw.floor() as usize;
    (index < limit).then_some(index)
}

fn to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

impl Grid {
    fn new(region: &Region, cell: f64) -> Result<Self, CncError> {
        if !(cell.is_finite() && cell > 0.0) {
            return Err(CncError::NotPositive {
                what: "cell",
                value: cell,
            });
        }
        let mut min = Point2::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for point in &region.outer {
            min = Point2::new(min.x.min(point.x), min.y.min(point.y));
            max = Point2::new(max.x.max(point.x), max.y.max(point.y));
        }
        if !(max.x > min.x && max.y > min.y) {
            return Err(CncError::Region {
                reason: "the outer ring has no area",
            });
        }
        Ok(Self {
            origin: min,
            cell,
            columns: count((max.x - min.x) / cell),
            rows: count((max.y - min.y) / cell),
        })
    }

    fn len(&self) -> usize {
        self.columns * self.rows
    }

    fn index(&self, point: Point2) -> Option<usize> {
        let column = floor_index(point.x, self.origin.x, self.cell, self.columns)?;
        let row = floor_index(point.y, self.origin.y, self.cell, self.rows)?;
        Some(row * self.columns + column)
    }

    fn center(&self, index: usize) -> Point2 {
        let column = index % self.columns;
        let row = index / self.columns;
        Point2::new(
            self.origin.x + (to_f64(column) + 0.5) * self.cell,
            self.origin.y + (to_f64(row) + 0.5) * self.cell,
        )
    }

    fn range(&self, point: Point2, radius: f64) -> Option<(usize, usize, usize, usize)> {
        if !(point.is_finite() && radius.is_finite() && radius >= 0.0) {
            return None;
        }
        let max_x = self.origin.x + to_f64(self.columns) * self.cell;
        let max_y = self.origin.y + to_f64(self.rows) * self.cell;
        if point.x + radius < self.origin.x
            || point.x - radius >= max_x
            || point.y + radius < self.origin.y
            || point.y - radius >= max_y
        {
            return None;
        }
        let low_x = clamped_low(point.x - radius, self.origin.x, self.cell, self.columns)?;
        let high_x = floor_index(point.x + radius, self.origin.x, self.cell, self.columns)
            .unwrap_or(self.columns - 1);
        let low_y = clamped_low(point.y - radius, self.origin.y, self.cell, self.rows)?;
        let high_y = floor_index(point.y + radius, self.origin.y, self.cell, self.rows)
            .unwrap_or(self.rows - 1);
        (low_x <= high_x && low_y <= high_y).then_some((low_x, high_x, low_y, high_y))
    }
}

pub(crate) struct Simulator {
    grid: Grid,
    radius: f64,
    allowance: f64,
    pocket: Vec<bool>,
    material: Vec<bool>,
    machined: Vec<bool>,
    swept: Vec<bool>,
    entry_pending: bool,
    worst: f64,
    worst_at: Option<Point3>,
    over_allowance: usize,
    full_width: usize,
    slots: Vec<Slot>,
}

impl Simulator {
    pub(crate) fn new(region: &Region, params: &AnalyzeParams) -> Result<Self, CncError> {
        if !(params.tool_radius.is_finite() && params.tool_radius > 0.0) {
            return Err(CncError::NotPositive {
                what: "tool radius",
                value: params.tool_radius,
            });
        }
        region.validate()?;
        let grid = Grid::new(region, params.cell)?;
        let mut pocket = vec![false; grid.len()];
        for (index, cell) in pocket.iter_mut().enumerate() {
            *cell = region.contains(grid.center(index));
        }
        let material = pocket.clone();
        let len = grid.len();
        Ok(Self {
            radius: params.tool_radius,
            allowance: params.max_engagement,
            grid,
            pocket,
            material,
            machined: vec![false; len],
            swept: vec![false; len],
            entry_pending: true,
            worst: 0.0,
            worst_at: None,
            over_allowance: 0,
            full_width: 0,
            slots: Vec::new(),
        })
    }

    pub(crate) fn reset_level(&mut self) {
        self.material.clone_from(&self.pocket);
        self.machined.fill(false);
        if self.swept.len() != self.pocket.len() {
            self.swept.resize(self.pocket.len(), false);
        }
    }

    pub(crate) fn mark_entry(&mut self) {
        self.entry_pending = true;
    }

    fn machined_at(&self, point: Point2) -> bool {
        self.grid
            .index(point)
            .and_then(|index| self.machined.get(index))
            .copied()
            .unwrap_or(false)
    }

    fn mark_disc(&mut self, point: Point2, radius: f64) {
        let Some((low_x, high_x, low_y, high_y)) = self.grid.range(point, radius) else {
            return;
        };
        let columns = self.grid.columns;
        let cell = self.grid.cell;
        let origin_x = self.grid.origin.x;
        let origin_y = self.grid.origin.y;
        let r_sq = radius * radius;
        for row in low_y..=high_y {
            let dy = origin_y + (to_f64(row) + 0.5) * cell - point.y;
            let rem = r_sq - dy * dy;
            if rem < 0.0 {
                continue;
            }
            let row_off = row * columns;
            for column in low_x..=high_x {
                let dx = origin_x + (to_f64(column) + 0.5) * cell - point.x;
                if dx * dx > rem {
                    continue;
                }
                let index = row_off + column;
                if let Some(slot) = self.material.get_mut(index) {
                    *slot = false;
                }
                if let Some(slot) = self.machined.get_mut(index) {
                    *slot = true;
                }
                if let Some(slot) = self.swept.get_mut(index) {
                    *slot = true;
                }
            }
        }
    }

    pub(crate) fn uncut_within(&self, point: Point2, radius: f64) -> bool {
        let Some((low_x, high_x, low_y, high_y)) = self.grid.range(point, radius) else {
            return false;
        };
        let columns = self.grid.columns;
        let cell = self.grid.cell;
        let origin_x = self.grid.origin.x;
        let origin_y = self.grid.origin.y;
        let r_sq = radius * radius;
        for row in low_y..=high_y {
            let dy = origin_y + (to_f64(row) + 0.5) * cell - point.y;
            let rem = r_sq - dy * dy;
            if rem < 0.0 {
                continue;
            }
            let row_off = row * columns;
            for column in low_x..=high_x {
                let dx = origin_x + (to_f64(column) + 0.5) * cell - point.x;
                if dx * dx > rem {
                    continue;
                }
                let index = row_off + column;
                if self.pocket.get(index).copied().unwrap_or(false)
                    && !self.swept.get(index).copied().unwrap_or(false)
                {
                    return true;
                }
            }
        }
        false
    }

    fn side_depth(&self, point: Point2, direction: Point2, radius: f64) -> f64 {
        let cell = self.grid.cell;
        let mut distance = 0.0;
        while distance < radius {
            distance = (distance + cell).min(radius);
            if self.machined_at(point.plus(direction.scale(distance))) {
                return radius - distance;
            }
        }
        radius
    }

    fn engagement_at(&self, point: Point2, normal: Point2, radius: f64) -> f64 {
        let depth = (self.side_depth(point, normal, radius)
            + self.side_depth(point, normal.scale(-1.0), radius))
        .min(radius * 2.0);
        if depth <= 0.0 {
            return 0.0;
        }
        (1.0 - depth / radius).clamp(-1.0, 1.0).acos()
    }

    fn record(&mut self, worst: f64, at: Point3) {
        if worst > self.worst {
            self.worst = worst;
            self.worst_at = Some(at);
        }
        if worst >= std::f64::consts::PI - 1e-9 {
            self.full_width += 1;
        }
        if worst > self.allowance + 1e-9 {
            self.over_allowance += 1;
            if self.slots.len() < SLOT_KEEP {
                self.slots.push(Slot {
                    at,
                    engagement: worst,
                });
            }
        }
    }

    pub(crate) fn cut_move(&mut self, from: Point3, mov: &Move) -> f64 {
        let cell = self.grid.cell;
        let radius = self.radius;
        let entry = self.entry_pending;
        self.entry_pending = false;
        let mut worst: f64 = 0.0;
        let mut at = mov.to;
        sample_move(from, mov, cell, |point, tangent| {
            if let Some(tangent) = tangent
                && !entry
            {
                let normal = Point2::new(-tangent.y, tangent.x);
                let engagement = self.engagement_at(point.xy(), normal, radius);
                if engagement > worst {
                    worst = engagement;
                    at = point;
                }
            }
            self.mark_disc(point.xy(), radius);
        });
        if !entry {
            self.record(worst, at);
        }
        worst
    }

    pub(crate) fn peek_move(&self, from: Point3, mov: &Move) -> f64 {
        let mut worst: f64 = 0.0;
        sample_move(from, mov, self.grid.cell, |point, tangent| {
            if let Some(tangent) = tangent {
                let normal = Point2::new(-tangent.y, tangent.x);
                worst = worst.max(self.engagement_at(point.xy(), normal, self.radius));
            }
        });
        worst
    }

    pub(crate) fn coverage(&self) -> Coverage {
        let cell_area = self.grid.cell * self.grid.cell;
        let mut pocket_count: usize = 0;
        let mut machined_count: usize = 0;
        for (index, is_pocket) in self.pocket.iter().enumerate() {
            if !*is_pocket {
                continue;
            }
            pocket_count += 1;
            if self.swept.get(index).copied().unwrap_or(false) {
                machined_count += 1;
            }
        }
        let patches = self.patches();
        Coverage {
            cell: self.grid.cell,
            pocket_area: to_f64(pocket_count) * cell_area,
            machined_area: to_f64(machined_count) * cell_area,
            uncut_area: to_f64(pocket_count - machined_count) * cell_area,
            patches,
        }
    }

    fn patches(&self) -> Vec<UncutPatch> {
        let mut visited = vec![false; self.pocket.len()];
        let mut patches = Vec::new();
        for (start, _) in self.pocket.iter().enumerate() {
            if !self.is_uncut(start) || visited.get(start).copied().unwrap_or(true) {
                continue;
            }
            let mut stack = vec![start];
            if let Some(slot) = visited.get_mut(start) {
                *slot = true;
            }
            let mut cells: usize = 0;
            let mut min = Point2::new(f64::INFINITY, f64::INFINITY);
            let mut max = Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
            while let Some(index) = stack.pop() {
                cells += 1;
                let center = self.grid.center(index);
                min = Point2::new(min.x.min(center.x), min.y.min(center.y));
                max = Point2::new(max.x.max(center.x), max.y.max(center.y));
                let column = index % self.grid.columns;
                let row = index / self.grid.columns;
                let mut neighbours = [0usize; 4];
                let mut n_count = 0usize;
                if column > 0
                    && let Some(slot) = neighbours.get_mut(n_count)
                {
                    *slot = index - 1;
                    n_count += 1;
                }
                if column + 1 < self.grid.columns
                    && let Some(slot) = neighbours.get_mut(n_count)
                {
                    *slot = index + 1;
                    n_count += 1;
                }
                if row > 0
                    && let Some(slot) = neighbours.get_mut(n_count)
                {
                    *slot = index - self.grid.columns;
                    n_count += 1;
                }
                if row + 1 < self.grid.rows
                    && let Some(slot) = neighbours.get_mut(n_count)
                {
                    *slot = index + self.grid.columns;
                    n_count += 1;
                }
                for &neighbour in neighbours.iter().take(n_count) {
                    if self.is_uncut(neighbour)
                        && !visited.get(neighbour).copied().unwrap_or(true)
                        && let Some(slot) = visited.get_mut(neighbour)
                    {
                        *slot = true;
                        stack.push(neighbour);
                    }
                }
            }
            let half = self.grid.cell / 2.0;
            patches.push(UncutPatch {
                bounds: Bounds2::new(
                    Point2::new(min.x - half, min.y - half),
                    Point2::new(max.x + half, max.y + half),
                ),
                area: to_f64(cells) * self.grid.cell * self.grid.cell,
            });
        }
        patches.sort_by(|a, b| b.area.total_cmp(&a.area));
        patches
    }

    fn is_uncut(&self, index: usize) -> bool {
        self.pocket.get(index).copied().unwrap_or(false)
            && !self.swept.get(index).copied().unwrap_or(false)
    }

    pub(crate) fn engagement(&self) -> Engagement {
        Engagement {
            allowance: self.allowance,
            worst: self.worst,
            worst_at: self.worst_at,
            over_allowance: self.over_allowance,
            full_width: self.full_width,
            slots: self.slots.clone(),
        }
    }
}

fn sample_move(from: Point3, mov: &Move, step: f64, mut visit: impl FnMut(Point3, Option<Point2>)) {
    match mov.arc {
        Some(arc) => {
            let center = arc.center_from(from);
            let radius = arc.radius();
            let sweep = arc.sweep(center, from.xy(), mov.to.xy());
            let start_angle = (from.y - center.y).atan2(from.x - center.x);
            let direction = if arc.turn.is_clockwise() { -1.0 } else { 1.0 };
            let total = radius * sweep;
            if total.is_nan() || total <= 0.0 {
                visit(mov.to, None);
                return;
            }
            let mut travelled = 0.0;
            while travelled < total {
                let fraction = travelled / total;
                let angle = start_angle + direction * sweep * fraction;
                let point = Point3::new(
                    center.x + radius * angle.cos(),
                    center.y + radius * angle.sin(),
                    from.z + (mov.to.z - from.z) * fraction,
                );
                let tangent = Point2::new(-angle.sin(), angle.cos()).scale(direction);
                visit(point, Some(tangent));
                travelled += step;
            }
            visit(mov.to, None);
        }
        None => {
            let tangent = mov.to.xy().minus(from.xy()).normalized();
            let length = from.distance(mov.to);
            if length.is_nan() || length <= 0.0 {
                visit(mov.to, tangent);
                return;
            }
            let mut travelled = 0.0;
            while travelled < length {
                let t = travelled / length;
                visit(
                    Point3::new(
                        from.x + (mov.to.x - from.x) * t,
                        from.y + (mov.to.y - from.y) * t,
                        from.z + (mov.to.z - from.z) * t,
                    ),
                    tangent,
                );
                travelled += step;
            }
            visit(mov.to, tangent);
        }
    }
}
