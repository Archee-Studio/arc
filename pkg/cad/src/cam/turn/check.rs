use crate::cam::error::CamError;
use crate::cam::turn::offset::{Seg, Spot};
use crate::cam::turn::plan::{TurnJob, TurnMove, TurnPlan};
use crate::cam::turn::profile::Side;
use crate::cam::turn::tool::TurnTool;

const GRID: f64 = 0.05;
const WALK: f64 = 0.02;
const NEAR: f64 = 0.002;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Left {
    pub from: f64,
    pub to: f64,
    pub most_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnCheck {
    pub places: usize,
    pub nearest_mm: f64,
    pub corners: Vec<Left>,
    pub not_round: Vec<(f64, f64)>,
    pub hollow: Vec<(f64, f64)>,
}

struct Stock {
    at: Vec<f64>,
    height: Vec<f64>,
    none: f64,
}

impl Stock {
    fn meet(&mut self, tool: &TurnTool, spot: Spot, cuts: bool) -> Option<f64> {
        let first = self.at.partition_point(|u| *u < spot.0 - tool.behind_mm());
        let cells = self.at.iter().zip(self.height.iter_mut()).skip(first);
        for (u, height) in cells.take_while(|(u, _)| **u <= spot.0 + tool.nose_mm) {
            let Some(edge) = tool.edge_at(u - spot.0) else { continue };
            let low = spot.1 + edge;
            if low < *height - 1e-6 && *height > self.none {
                if !cuts {
                    return Some(*u);
                }
                *height = low;
            }
        }
        None
    }

    fn run(&mut self, name: &str, tool: &TurnTool, moves: &[TurnMove]) -> Result<(), CamError> {
        let mut from: Option<Spot> = None;
        for (index, step) in moves.iter().enumerate() {
            let to = step.to();
            let (center, cuts) = match step {
                TurnMove::Rapid { .. } => (None, false),
                TurnMove::Line { .. } => (None, true),
                TurnMove::Arc { center, .. } => (Some(*center), true),
            };
            let seg = Seg { from: from.unwrap_or(to), to, center };
            let count = (seg.length() / if cuts { WALK } else { GRID }).ceil().max(1.0);
            let mut walked = 0.0;
            while walked <= count {
                if let Some(u) = self.meet(tool, seg.at(walked / count), cuts) {
                    return Err(CamError::RapidThroughStock {
                        operation: name.to_owned(),
                        move_index: index,
                        at_mm: u,
                    });
                }
                walked += 1.0;
            }
            from = Some(to);
        }
        Ok(())
    }
}

struct Wanted {
    height: f64,
    low: f64,
    high: f64,
}

fn grid(job: &TurnJob<'_>, breaks: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    let mut at = -job.face_mm + GRID / 2.0;
    while at < job.section.length {
        out.push(at);
        at += GRID;
    }
    out.retain(|u| breaks.iter().all(|mark| (u - mark).abs() > NEAR));
    out.extend(breaks.iter().flat_map(|mark| [mark - 1.5 * NEAR, mark + 1.5 * NEAR]));
    out.retain(|u| *u > -job.face_mm && *u < job.section.length);
    out.sort_by(f64::total_cmp);
    out
}

fn band(job: &TurnJob<'_>, u: f64, height: f64) -> (f64, f64) {
    let side = job.section.side;
    if let Some(seat) = job.seats.iter().find(|seat| seat.covers(u, height)) {
        return seat.band(side);
    }
    let beside = job.seats.iter().find(|seat| u > seat.from && u < seat.to);
    beside.map_or((0.0, 0.0), |seat| {
        let (low, high) = seat.band(side);
        (low.min(0.0), high.max(0.0))
    })
}

fn gather(found: Vec<(f64, f64)>) -> Vec<Left> {
    let mut out: Vec<Left> = Vec::new();
    for (u, most) in found {
        match out.last_mut() {
            Some(last) if u - last.to <= 1.5 * GRID => {
                last.to = u;
                last.most_mm = last.most_mm.max(most);
            }
            _ => out.push(Left { from: u, to: u, most_mm: most }),
        }
    }
    out
}

pub fn check_turning(plan: &TurnPlan, job: &TurnJob<'_>) -> Result<TurnCheck, CamError> {
    let side = job.section.side;
    let top = side.sign() * job.stock_radius;
    let at = grid(job, &job.section.breaks());
    let none = if side == Side::Outside { 0.0 } else { f64::NEG_INFINITY };
    let wanted: Vec<Wanted> = at
        .iter()
        .map(|u| {
            if *u < 0.0 {
                return Wanted { height: none, low: 0.0, high: 0.0 };
            }
            let height = job.section.height(*u);
            let (low, high) = band(job, *u, height);
            Wanted { height: height.min(top.max(none)), low, high }
        })
        .collect();
    let height = at.iter().map(|u| if *u < 0.0 && side == Side::Inside { none } else { top });
    let mut stock = Stock { height: height.collect(), at, none };
    let mut nearest = f64::INFINITY;
    for op in &plan.ops {
        stock.run(op.name, &op.tool, &op.moves)?;
        for ((u, height), want) in stock.at.iter().zip(&stock.height).zip(&wanted) {
            let gap = height - want.height;
            if *u > 0.0 && gap < want.low - NEAR {
                return Err(CamError::CutIntoPart {
                    operation: op.name.to_owned(),
                    at_mm: *u,
                    depth_mm: want.low - gap,
                });
            }
            if *u > 0.0 {
                nearest = nearest.min(gap - want.low);
            }
        }
        if let Some(leave) = op.leaves_mm {
            let reach = 2.0 * (op.tool.nose_mm + leave);
            let mut outer = f64::NEG_INFINITY;
            for (index, (u, height)) in stock.at.iter().zip(&stock.height).enumerate() {
                let ahead = stock.at.iter().zip(&wanted).skip(index);
                let ahead = ahead.take_while(|(v, _)| **v <= u + reach);
                outer = ahead.map(|(_, want)| want.height + want.high).fold(outer, f64::max);
                let limit = if *u < 0.0 { continue } else { outer + leave * 1.5 };
                if *height > limit + NEAR {
                    return Err(CamError::MaterialLeft {
                        operation: op.name.to_owned(),
                        at_mm: *u,
                        most_mm: height - outer,
                    });
                }
            }
        }
    }
    let cells = stock.at.iter().zip(&stock.height).zip(&wanted);
    let over = cells.filter_map(|((u, height), want)| {
        let more = height.max(none) - want.height - want.high;
        (more > NEAR).then_some((*u, more))
    });
    let corners = gather(over.collect());
    let nose = plan.ops.iter().filter(|op| op.leaves_mm.is_none());
    let nose = nose.map(|op| op.tool.nose_mm).fold(0.0, f64::max);
    if let Some(left) = corners.iter().find(|left| {
        left.to - left.from > nose + GRID || left.most_mm > nose + 0.05
    }) {
        return Err(CamError::MaterialLeft {
            operation: plan.name.clone(),
            at_mm: left.from,
            most_mm: left.most_mm,
        });
    }
    let where_so = |so: &dyn Fn(f64) -> bool| {
        let found = stock.at.iter().filter(|u| **u > 0.0 && so(**u));
        let runs = gather(found.map(|u| (*u, 0.0)).collect());
        runs.into_iter().map(|one| (one.from, one.to)).collect::<Vec<_>>()
    };
    Ok(TurnCheck {
        places: stock.at.len(),
        nearest_mm: nearest,
        corners,
        not_round: where_so(&|u| !job.section.round_at(u)),
        hollow: where_so(&|u| job.section.hollow_at(u)),
    })
}
