use crate::cam::error::CamError;
use crate::cam::turn::cutting::{Cut, Lathe, Metal, feed_mark_ra_um, finishing_feed};
use crate::cam::turn::groove::{MIN_GROOVE_DEPTH, groove, valleys};
use crate::cam::turn::offset::{Seg, Spot, offset};
use crate::cam::turn::profile::{Section, Side};
use crate::cam::turn::tool::{Holder, TurnTool};

pub(crate) const CLEAR: f64 = 1.0;
pub(crate) const BACK: f64 = 0.5;
const PAST: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    pub from: f64,
    pub to: f64,
    pub radius: f64,
    pub upper: f64,
    pub lower: f64,
    pub ra_um: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tools {
    pub rough: TurnTool,
    pub finish: TurnTool,
    pub groove: TurnTool,
}

#[derive(Debug, Clone)]
pub struct TurnJob<'a> {
    pub name: String,
    pub section: Section<'a>,
    pub seats: Vec<Seat>,
    pub stock_radius: f64,
    pub face_mm: f64,
    pub allowance_mm: f64,
    pub ra_um: Option<f64>,
    pub metal: Metal,
    pub lathe: Lathe,
    pub tools: Tools,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TurnMove {
    Rapid { to: Spot },
    Line { to: Spot, feed_mm: f64 },
    Arc { to: Spot, center: Spot, feed_mm: f64 },
}

impl TurnMove {
    #[must_use]
    pub const fn to(&self) -> Spot {
        match self {
            Self::Rapid { to } | Self::Line { to, .. } | Self::Arc { to, .. } => *to,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrooveCycle {
    pub retract_mm: f64,
    pub x_end_diam_mm: f64,
    pub z_end_mm: f64,
    pub peck_um: u32,
    pub step_um: Option<u32>,
    pub feed_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnOp {
    pub name: &'static str,
    pub tool: TurnTool,
    pub cut: Cut,
    pub leaves_mm: Option<f64>,
    pub groove_cycle: Option<GrooveCycle>,
    pub moves: Vec<TurnMove>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub from: f64,
    pub to: f64,
    pub diameter: f64,
    pub feed_mm: f64,
    pub ra_um: f64,
    pub asked_um: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TurnPlan {
    pub name: String,
    pub side: Side,
    pub length: f64,
    pub lathe: Lathe,
    pub ops: Vec<TurnOp>,
    pub surfaces: Vec<Surface>,
}

pub(crate) struct Course<'a> {
    pub(crate) job: &'a TurnJob<'a>,
    pub(crate) line: Vec<Spot>,
    pub(crate) top: f64,
    pub(crate) start: f64,
}

impl Seat {
    pub(crate) fn band(&self, side: Side) -> (f64, f64) {
        match side {
            Side::Outside => (self.lower, self.upper),
            Side::Inside => (-self.upper, -self.lower),
        }
    }

    pub(crate) fn covers(&self, u: f64, height: f64) -> bool {
        u > self.from - 1e-6 && u < self.to + 1e-6 && (height.abs() - self.radius).abs() < 1e-3
    }
}

fn push_spot(out: &mut Vec<Spot>, spot: Spot) {
    if out.last().is_none_or(|last| (last.0 - spot.0).abs() > 1e-9 || (last.1 - spot.1).abs() > 1e-9)
    {
        out.push(spot);
    }
}

fn fitted(line: &[Spot], seats: &[Seat], side: Side) -> Vec<Spot> {
    let mut out = Vec::with_capacity(line.len());
    let Some(&first) = line.first() else {
        return out;
    };
    push_spot(&mut out, first);
    for (a, b) in line.iter().zip(line.iter().skip(1)) {
        let level = b.0 - a.0 > 1e-6 && (a.1 - b.1).abs() < 1e-6;
        if !level {
            push_spot(&mut out, *b);
            continue;
        }
        let mut marks = vec![a.0, b.0];
        for seat in seats {
            if (a.1.abs() - seat.radius).abs() < 1e-3 {
                if seat.from > a.0 + 1e-6 && seat.from < b.0 - 1e-6 {
                    marks.push(seat.from);
                }
                if seat.to > a.0 + 1e-6 && seat.to < b.0 - 1e-6 {
                    marks.push(seat.to);
                }
            }
        }
        marks.sort_by(f64::total_cmp);
        marks.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
        for (u0, u1) in marks.iter().zip(marks.iter().skip(1)) {
            let middle = f64::midpoint(*u0, *u1);
            let h = seats
                .iter()
                .find(|seat| seat.covers(middle, a.1))
                .map_or(a.1, |seat| {
                    let (low, high) = seat.band(side);
                    a.1 + f64::midpoint(low, high)
                });
            push_spot(&mut out, (*u0, h));
            push_spot(&mut out, (*u1, h));
        }
    }
    out
}

pub(crate) fn hull(line: &[Spot]) -> Vec<Spot> {
    let mut out: Vec<Spot> = Vec::new();
    let mut top = f64::NEG_INFINITY;
    let mut last: Option<Spot> = None;
    for (index, spot) in line.iter().enumerate() {
        let drop = top - spot.1;
        let shallow_flat = drop > 0.0
            && drop < MIN_GROOVE_DEPTH
            && line.get(index + 1).is_some_and(|next| {
                next.0 - spot.0 > 1e-6 && (next.1 - spot.1).abs() < 1e-6
            });
        if spot.1 >= top || shallow_flat {
            if let Some(from) = last.filter(|from| from.1 < top && spot.1 > top) {
                let share = (top - from.1) / (spot.1 - from.1);
                out.push(((spot.0 - from.0).mul_add(share, from.0), top));
            }
            if shallow_flat && last.is_some_and(|from| spot.0 > from.0 + 1e-9) {
                out.push((spot.0, top));
            }
            out.push(*spot);
            top = spot.1;
        }
        last = Some(*spot);
    }
    if let Some(end) = last.filter(|end| end.1 < top) {
        out.push((end.0, top));
    }
    out
}

impl<'a> Course<'a> {
    fn new(job: &'a TurnJob<'a>, line: Vec<Spot>) -> Self {
        let nose = job.tools.rough.nose_mm.max(job.tools.finish.nose_mm);
        Self {
            job,
            line,
            top: job.section.side.sign() * job.stock_radius,
            start: -(job.face_mm + 2.0 * nose + 2.0),
        }
    }

    pub(crate) fn long(&self, line: &[Spot]) -> Vec<Spot> {
        let mut out = line.to_vec();
        if let (Some(first), Some(last)) = (line.first(), line.last()) {
            let next = line.get(1).copied().unwrap_or(*first);
            let rise = (next.1 - first.1) / (next.0 - first.0);
            if rise.is_finite() && rise > 1e-6 {
                let run = -self.start / 2.0 * rise.recip().min(1.0);
                let lead = (first.0 - run, rise.mul_add(-run, first.1));
                out.insert(0, lead);
                out.insert(0, (self.start, lead.1));
            } else {
                out.insert(0, (self.start, first.1));
            }
            out.push((last.0 + PAST, last.1));
        }
        out
    }

    pub(crate) fn away(&self, tool: &TurnTool) -> f64 {
        self.top + tool.nose_mm + CLEAR
    }

    pub(crate) fn seat(&self, u: f64) -> Option<&Seat> {
        self.job.seats.iter().find(|seat| u > seat.from && u < seat.to)
    }

    pub(crate) fn feed(&self, tool: &TurnTool, u: f64) -> Result<f64, CamError> {
        let asked = self.seat(u).and_then(|seat| seat.ra_um).or(self.job.ra_um);
        finishing_feed(tool, asked)
    }

    fn face(&self, tool: &TurnTool, depths: &[f64], feed: f64, moves: &mut Vec<TurnMove>) {
        let nose = tool.nose_mm;
        let over = -nose / 4.0;
        for left in depths {
            let u = -left - nose;
            moves.push(TurnMove::Rapid { to: (self.start, self.away(tool)) });
            moves.push(TurnMove::Rapid { to: (u, self.away(tool)) });
            moves.push(TurnMove::Line { to: (u, over), feed_mm: feed });
            moves.push(TurnMove::Rapid { to: (self.start, over) });
        }
        moves.push(TurnMove::Rapid { to: (self.start, self.away(tool)) });
    }

    fn follow(
        &self,
        tool: &TurnTool,
        path: &[Seg],
        feed: impl Fn(f64) -> Result<f64, CamError>,
        moves: &mut Vec<TurnMove>,
    ) -> Result<(), CamError> {
        let away = self.away(tool);
        let Some(first) = path.first() else { return Ok(()) };
        moves.push(TurnMove::Rapid { to: (self.start, away) });
        moves.push(TurnMove::Rapid { to: first.from });
        let mut end = first.from;
        for seg in path {
            if seg.from.1 - tool.nose_mm > self.top + 1e-6 {
                break;
            }
            if (seg.to.0 - end.0).hypot(seg.to.1 - end.1) < 1e-3 {
                continue;
            }
            let feed_mm = feed(f64::midpoint(seg.from.0, seg.to.0))?;
            moves.push(match seg.center {
                Some(center) => TurnMove::Arc { to: seg.to, center, feed_mm },
                None => TurnMove::Line { to: seg.to, feed_mm },
            });
            end = seg.to;
        }
        moves.push(TurnMove::Rapid { to: (end.0 - BACK, end.1 + BACK) });
        moves.push(TurnMove::Rapid { to: (end.0 - BACK, away.max(end.1 + BACK)) });
        moves.push(TurnMove::Rapid { to: (self.start, away.max(end.1 + BACK)) });
        Ok(())
    }

    fn rough(&self, line: &[Spot]) -> Result<TurnOp, CamError> {
        let tool = self.job.tools.rough;
        let mut cut = self.job.metal.roughing(&self.job.lathe, &tool)?;
        let nose = tool.nose_mm;
        let feed_mm = cut.feed_mm;
        let path = offset(&self.long(line), nose + self.job.allowance_mm);
        let mut moves = Vec::new();
        if self.job.section.side == Side::Outside && self.job.face_mm > self.job.allowance_mm {
            let whole = self.job.face_mm - self.job.allowance_mm;
            let depths = passes(whole, cut.depth_mm.min(2.0));
            let left: Vec<f64> = depths.iter().map(|done| self.job.face_mm - done).collect();
            self.face(&tool, &left, feed_mm, &mut moves);
        }
        let flat = line.iter().zip(line.iter().skip(1));
        let flat = flat.filter(|(a, b)| b.0 - a.0 > nose && (b.1 - a.1).abs() < 1e-6);
        let low = flat.map(|(a, _)| a.1).fold(self.top, f64::min) + self.job.allowance_mm;
        let depths = passes(self.top - low, cut.depth_mm);
        let step = depths.first().copied().unwrap_or_default();
        moves.push(TurnMove::Rapid { to: (self.start, self.away(&tool)) });
        for done in depths {
            let level = self.top - done + nose;
            let stop = path.iter().find_map(|seg| seg.reaches(level));
            let stop = stop.or_else(|| path.last().map(|seg| seg.to.0)).unwrap_or(self.start);
            if stop <= self.start + 1e-6 {
                continue;
            }
            moves.push(TurnMove::Rapid { to: (self.start, level) });
            moves.push(TurnMove::Line { to: (stop, level), feed_mm });
            moves.push(TurnMove::Rapid { to: (stop - BACK, level + BACK) });
            moves.push(TurnMove::Rapid { to: (self.start, level + BACK) });
        }
        self.follow(&tool, &path, |_| Ok(feed_mm), &mut moves)?;
        cut = self.job.metal.cut(&self.job.lathe, tool.lead_deg, cut.speed_m_min, feed_mm, step);
        Ok(TurnOp {
            name: "ROUGH",
            tool,
            cut,
            leaves_mm: Some(self.job.allowance_mm),
            groove_cycle: None,
            moves,
        })
    }

    fn finish(&self, line: &[Spot]) -> Result<TurnOp, CamError> {
        let tool = self.job.tools.finish;
        let feed = finishing_feed(&tool, self.job.ra_um)?;
        let mut moves = Vec::new();
        if self.job.section.side == Side::Outside && self.job.face_mm > 0.0 {
            self.face(&tool, &[0.0], feed, &mut moves);
        }
        let path = offset(&self.long(line), tool.nose_mm);
        self.follow(&tool, &path, |u| self.feed(&tool, u), &mut moves)?;
        let metal = &self.job.metal;
        Ok(TurnOp {
            name: "FINISH",
            tool,
            cut: metal.cut(
                &self.job.lathe,
                tool.lead_deg,
                metal.finish_m_min,
                feed,
                self.job.allowance_mm,
            ),
            leaves_mm: None,
            groove_cycle: None,
            moves,
        })
    }

    fn surfaces(&self, line: &[Spot], whole: &[Spot]) -> Result<Vec<Surface>, CamError> {
        let sunk = valleys(whole, line);
        let mut out = Vec::new();
        for (a, b) in whole.iter().zip(whole.iter().skip(1)) {
            if b.0 - a.0 < 0.05 || (a.1 - b.1).abs() > 1e-6 {
                continue;
            }
            let u = f64::midpoint(a.0, b.0);
            let deep = sunk.iter().any(|(from, to)| u > *from && u < *to);
            let tool = if deep { &self.job.tools.groove } else { &self.job.tools.finish };
            let feed_mm = self.feed(tool, u)?;
            out.push(Surface {
                from: a.0,
                to: b.0,
                diameter: 2.0 * a.1.abs(),
                feed_mm,
                ra_um: feed_mark_ra_um(feed_mm, tool.nose_mm),
                asked_um: self.seat(u).and_then(|seat| seat.ra_um).or(self.job.ra_um),
            });
        }
        Ok(out)
    }
}

fn passes(whole: f64, most: f64) -> Vec<f64> {
    if whole <= 1e-6 {
        return Vec::new();
    }
    let count = (whole / most - 1e-9).ceil().max(1.0);
    let step = whole / count;
    let mut out = Vec::new();
    let mut done = 1.0;
    while done <= count {
        out.push(step * done);
        done += 1.0;
    }
    out
}

fn fits(job: &TurnJob<'_>, line: &[Spot]) -> Result<(), CamError> {
    let wrong = |reason: &'static str| CamError::InvalidOperation {
        name: job.name.clone(),
        reason,
    };
    for tool in [&job.tools.rough, &job.tools.finish, &job.tools.groove] {
        tool.validate()?;
        if let Holder::Bar { shank_mm, least_bore_mm, overhang_ratio } = tool.holder {
            if 2.0 * job.stock_radius < least_bore_mm {
                return Err(wrong("the hole is too small for the boring bar"));
            }
            if job.section.length > shank_mm * overhang_ratio {
                return Err(wrong("the bore is deeper than the boring bar can reach without bending"));
            }
        }
    }
    let least = job.tools.rough.nose_mm.min(job.tools.finish.nose_mm);
    if !(job.allowance_mm.is_finite() && job.allowance_mm >= least / 2.0) {
        return Err(wrong("the stock left for finishing is under half the nose radius: it rubs"));
    }
    if job.allowance_mm > job.tools.finish.max_depth_mm {
        return Err(wrong("the stock left for finishing is more than the finishing tool takes"));
    }
    if !(job.face_mm.is_finite() && job.face_mm >= 0.0 && job.lathe.max_rpm > 0.0) {
        return Err(wrong("the face stock and the top speed must be finite and not negative"));
    }
    if line.len() < 2 || line.iter().any(|spot| !spot.0.is_finite() || !spot.1.is_finite()) {
        return Err(wrong("there is no closed round surface to cut over this length"));
    }
    let top = job.section.side.sign() * job.stock_radius;
    let need = line.iter().map(|spot| spot.1).fold(f64::NEG_INFINITY, f64::max);
    if job.section.side == Side::Outside && need > top + 1e-6 {
        return Err(wrong("the bar is thinner than the part"));
    }
    if job.section.side == Side::Inside && line.first().is_some_and(|spot| spot.1 > top + 1e-6) {
        return Err(wrong("the hole is already larger than the bore"));
    }
    Ok(())
}

#[must_use]
pub fn is_type_ii_turnable(line: &[Spot], trail_deg: f64) -> bool {
    let limit_deg = (90.0 - trail_deg - 2.0).max(0.0);
    line.iter().zip(line.iter().skip(1)).all(|(a, b)| {
        let drop = a.1 - b.1;
        if drop <= 1e-6 {
            return true;
        }
        let du = (b.0 - a.0).max(0.0);
        if du <= 1e-9 {
            return false;
        }
        drop.atan2(du).to_degrees() < limit_deg
    })
}

pub fn plan_turning(job: &TurnJob<'_>) -> Result<TurnPlan, CamError> {
    let top = job.section.side.sign() * job.stock_radius;
    let mut line = fitted(&job.section.line(), &job.seats, job.section.side);
    fits(job, &line)?;
    if job.section.side == Side::Inside {
        for spot in &mut line {
            spot.1 = spot.1.min(top);
        }
    }
    let course = Course::new(job, line);
    let outer = hull(&course.line);
    let mut ops = vec![course.rough(&outer)?, course.finish(&outer)?];
    ops.extend(groove(&course, &outer)?);
    Ok(TurnPlan {
        name: job.name.clone(),
        side: job.section.side,
        length: job.section.length,
        lathe: job.lathe,
        surfaces: course.surfaces(&outer, &course.line)?,
        ops,
    })
}
