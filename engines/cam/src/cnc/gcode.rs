use crate::geom::{Point2, Point3};
use crate::id::PartId;
use crate::part::{Fixture, Stock};
use crate::toolpath::{Arc, Move, MoveKind, Turn};
use serde::Serialize;

use crate::cnc::error::CncError;
use crate::cnc::geom::Region;

mod parse;

const SAMPLE_STEP: f64 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GougeKind {
    RapidBelowTop,
    OutsidePocket,
    TooCloseToWall,
    Fixture,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gouge {
    pub line: usize,
    pub kind: GougeKind,
    pub at: Point3,
    pub clearance: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixture: Option<PartId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct StockViolation {
    pub line: usize,
    pub at: Point3,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LevelReport {
    pub z: f64,
    pub moves: usize,
    pub cut_time: f64,
    pub gouges: Vec<Gouge>,
    pub stock_violations: Vec<StockViolation>,
}

impl LevelReport {
    pub fn is_clear(&self) -> bool {
        self.gouges.is_empty() && self.stock_violations.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VerifyReport {
    pub moves: usize,
    pub min: Point3,
    pub max: Point3,
    pub cycle_time: f64,
    pub rapid_time: f64,
    pub cut_time: f64,
    pub arcs: usize,
    pub max_arc_radius_error: f64,
    pub gouges: Vec<Gouge>,
    pub stock_violations: Vec<StockViolation>,
    pub levels: Vec<LevelReport>,
}

impl VerifyReport {
    pub fn is_clear(&self) -> bool {
        self.gouges.is_empty() && self.stock_violations.is_empty()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct VerifyProgram<'a> {
    pub gcode: &'a str,
    pub stock: &'a Stock,
    pub pocket: &'a Region,
    pub tool_radius: f64,
    pub rapid_feed: f64,
    pub z_max: f64,
    pub tolerance: f64,
    pub fixtures: &'a [Fixture],
}

pub fn read_moves(program: &str, tolerance: f64) -> Result<Vec<Move>, CncError> {
    let segments = parse::parse(program, tolerance)?;
    let mut moves = Vec::with_capacity(segments.len());
    for segment in segments {
        let kind = if segment.rapid {
            MoveKind::Rapid
        } else if segment.to.z < segment.from.z - tolerance {
            MoveKind::Plunge
        } else {
            MoveKind::Feed
        };
        let feed = if segment.rapid { None } else { segment.feed };
        let arc = segment.arc.map(|arc| {
            Arc::new(
                arc.center.x - segment.from.x,
                arc.center.y - segment.from.y,
                if arc.clockwise {
                    Turn::Clockwise
                } else {
                    Turn::CounterClockwise
                },
            )
        });
        moves.push(Move {
            kind,
            to: segment.to,
            feed,
            arc,
        });
    }
    Ok(moves)
}

#[derive(Clone, Copy, Debug)]
struct ArcMove {
    center: Point2,
    clockwise: bool,
    radius: f64,
    sweep: f64,
    radius_error: f64,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    line: usize,
    from: Point3,
    to: Point3,
    rapid: bool,
    feed: Option<f64>,
    arc: Option<ArcMove>,
}

impl Segment {
    fn length(&self) -> f64 {
        match self.arc {
            Some(arc) => arc.radius * arc.sweep,
            None => self.from.distance(self.to),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Rapid,
    Linear,
    Clockwise,
    CounterClockwise,
}

impl Motion {
    fn is_arc(self) -> bool {
        matches!(self, Self::Clockwise | Self::CounterClockwise)
    }

    fn clockwise(self) -> bool {
        self == Self::Clockwise
    }

    fn turn(self) -> Turn {
        if self == Self::Clockwise {
            Turn::Clockwise
        } else {
            Turn::CounterClockwise
        }
    }
}

fn sample_line(from: Point3, to: Point3, mut visit: impl FnMut(Point3)) {
    let length = from.distance(to);
    if length.is_nan() || length <= 0.0 {
        visit(to);
        return;
    }
    let mut travelled = 0.0;
    while travelled < length {
        let t = travelled / length;
        visit(Point3::new(
            from.x + (to.x - from.x) * t,
            from.y + (to.y - from.y) * t,
            from.z + (to.z - from.z) * t,
        ));
        travelled += SAMPLE_STEP;
    }
    visit(to);
}

fn sample_arc(from: Point3, to: Point3, arc: ArcMove, mut visit: impl FnMut(Point3)) {
    let start_angle = (from.y - arc.center.y).atan2(from.x - arc.center.x);
    let direction = if arc.clockwise { -1.0 } else { 1.0 };
    let total = arc.radius * arc.sweep;
    if total.is_nan() || total <= 0.0 {
        visit(to);
        return;
    }
    let mut travelled = 0.0;
    while travelled < total {
        let fraction = travelled / total;
        let angle = start_angle + direction * arc.sweep * fraction;
        let z = from.z + (to.z - from.z) * fraction;
        visit(Point3::new(
            arc.center.x + arc.radius * angle.cos(),
            arc.center.y + arc.radius * angle.sin(),
            z,
        ));
        travelled += SAMPLE_STEP;
    }
    visit(to);
}

fn ensure_level(levels: &mut Vec<LevelReport>, z: f64) -> usize {
    if let Some(index) = levels.iter().position(|level| (level.z - z).abs() <= 1e-6) {
        return index;
    }
    levels.push(LevelReport {
        z,
        moves: 0,
        cut_time: 0.0,
        gouges: Vec::new(),
        stock_violations: Vec::new(),
    });
    levels.len() - 1
}

fn fixture_hit(
    fixtures: &[Fixture],
    point: Point3,
    tool_radius: f64,
    tolerance: f64,
) -> Option<(PartId, f64)> {
    fixtures.iter().find_map(|fixture| {
        let required = tool_radius + fixture.clearance - tolerance;
        fixture.blocks.iter().find_map(|block| {
            if point.z > block.top + tolerance {
                return None;
            }
            let gap = block.bounds.distance(point.xy());
            (gap < required).then(|| (fixture.id.clone(), gap))
        })
    })
}

pub fn verify_gcode(program: &VerifyProgram<'_>) -> Result<VerifyReport, CncError> {
    if !(program.tool_radius.is_finite() && program.tool_radius > 0.0) {
        return Err(CncError::NotPositive {
            what: "tool radius",
            value: program.tool_radius,
        });
    }
    if !(program.rapid_feed.is_finite() && program.rapid_feed > 0.0) {
        return Err(CncError::MissingRapidFeed);
    }
    if !(program.tolerance.is_finite() && program.tolerance >= 0.0) {
        return Err(CncError::NotPositive {
            what: "tolerance",
            value: program.tolerance,
        });
    }
    program
        .stock
        .validate()
        .map_err(|_error| CncError::Region {
            reason: "the stock is invalid",
        })?;
    let segments = parse::parse(program.gcode, program.tolerance)?;
    if segments.is_empty() {
        return Err(CncError::EmptyProgram);
    }
    let top = program.stock.top;
    let bottom = program.stock.bottom();
    let tolerance = program.tolerance;
    let mut report = VerifyReport {
        moves: segments.len(),
        min: Point3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        max: Point3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        cycle_time: 0.0,
        rapid_time: 0.0,
        cut_time: 0.0,
        arcs: 0,
        max_arc_radius_error: 0.0,
        gouges: Vec::new(),
        stock_violations: Vec::new(),
        levels: Vec::new(),
    };
    for segment in &segments {
        report.min = report.min.min(segment.from).min(segment.to);
        report.max = report.max.max(segment.from).max(segment.to);
        if let Some(arc) = segment.arc {
            report.arcs += 1;
            report.max_arc_radius_error = report.max_arc_radius_error.max(arc.radius_error);
        }
        let seconds = if segment.rapid {
            let time = segment.length() / program.rapid_feed * 60.0;
            report.rapid_time += time;
            time
        } else {
            let Some(feed) = segment.feed else {
                return Err(CncError::MissingFeed);
            };
            let time = segment.length() / feed * 60.0;
            report.cut_time += time;
            time
        };
        let level = if segment.rapid || segment.to.z >= top - tolerance {
            None
        } else {
            let index = ensure_level(&mut report.levels, segment.to.z);
            if let Some(entry) = report.levels.get_mut(index) {
                entry.moves += 1;
                entry.cut_time += seconds;
            }
            Some(index)
        };

        let ascending = segment.to.z > segment.from.z + tolerance;
        let vertical = (segment.to.x - segment.from.x).abs() <= tolerance
            && (segment.to.y - segment.from.y).abs() <= tolerance;
        let retract = ascending && vertical;

        let mut stock_hit: Option<Point3> = None;
        let mut gouge: Option<(GougeKind, Point3, f64, Option<PartId>)> = None;
        let mut visit = |point: Point3| {
            if stock_hit.is_none()
                && (!program.stock.footprint.contains(point.xy(), 0.0)
                    || point.z < bottom - tolerance
                    || point.z > program.z_max + tolerance)
            {
                stock_hit = Some(point);
            }
            if gouge.is_some() {
                return;
            }
            if let Some((fixture, gap)) =
                fixture_hit(program.fixtures, point, program.tool_radius, tolerance)
            {
                gouge = Some((GougeKind::Fixture, point, gap, Some(fixture)));
                return;
            }
            if point.z >= top - tolerance {
                return;
            }
            let xy = point.xy();
            let clearance = program.pocket.boundary_distance(xy);
            let kind = if segment.rapid {
                if retract {
                    None
                } else {
                    Some(GougeKind::RapidBelowTop)
                }
            } else if !program.pocket.contains(xy) {
                Some(GougeKind::OutsidePocket)
            } else if clearance < program.tool_radius - tolerance {
                Some(GougeKind::TooCloseToWall)
            } else {
                None
            };
            if let Some(kind) = kind {
                gouge = Some((kind, point, clearance, None));
            }
        };
        match segment.arc {
            Some(arc) => sample_arc(segment.from, segment.to, arc, &mut visit),
            None => sample_line(segment.from, segment.to, &mut visit),
        }
        if let Some(at) = stock_hit {
            let violation = StockViolation {
                line: segment.line,
                at,
            };
            report.stock_violations.push(violation);
            if let Some(entry) = level.and_then(|index| report.levels.get_mut(index)) {
                entry.stock_violations.push(violation);
            }
        }
        if let Some((kind, at, clearance, fixture)) = gouge {
            let gouge = Gouge {
                line: segment.line,
                kind,
                at,
                clearance,
                fixture,
            };
            if let Some(entry) = level.and_then(|index| report.levels.get_mut(index)) {
                entry.gouges.push(gouge.clone());
            }
            report.gouges.push(gouge);
        }
    }
    report.cycle_time = report.rapid_time + report.cut_time;
    Ok(report)
}
