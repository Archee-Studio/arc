use crate::geom::{Point2, Point3};
use crate::id::PartId;
use crate::toolpath::{Arc, Move, MoveKind, Toolpath, Turn};
use serde::{Deserialize, Serialize};

use crate::cnc::error::CncError;
use crate::cnc::geom::{Circle, PassRing, Region};

mod cleanup;

pub use cleanup::{cleanup_runs, finish_step};

const CLEARANCE_TOLERANCE: f64 = 1e-6;

const MAX_PASSES: usize = 100_000;

const MAX_LEVELS: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PocketParams {
    pub tool_radius: f64,
    pub stepover: f64,
    pub stepdown: f64,
    pub depth: f64,
    pub top: f64,
    pub clearance: f64,
    pub feed: f64,
    pub plunge_feed: f64,
    pub lead_in: f64,
    pub max_engagement: f64,
    pub cleanup_step: Option<f64>,
}

impl PocketParams {
    fn validate(&self, region: &Region) -> Result<(), CncError> {
        for (what, value) in [
            ("tool radius", self.tool_radius),
            ("stepover", self.stepover),
            ("stepdown", self.stepdown),
            ("depth", self.depth),
            ("feed", self.feed),
            ("plunge feed", self.plunge_feed),
        ] {
            if !(value.is_finite() && value > 0.0) {
                return Err(CncError::NotPositive { what, value });
            }
        }
        if !self.top.is_finite() {
            return Err(CncError::NotFinite {
                what: "stock top",
                value: self.top,
            });
        }
        if !(self.clearance.is_finite() && self.clearance >= 0.0) {
            return Err(CncError::NotPositive {
                what: "clearance",
                value: self.clearance,
            });
        }
        if !(self.lead_in.is_finite() && self.lead_in >= 0.0) {
            return Err(CncError::NotPositive {
                what: "lead-in",
                value: self.lead_in,
            });
        }
        if !(self.max_engagement.is_finite()
            && self.max_engagement > 0.0
            && self.max_engagement <= std::f64::consts::PI)
        {
            return Err(CncError::Engagement(self.max_engagement));
        }
        if let Some(step) = self.cleanup_step
            && !(step.is_finite() && step > 0.0)
        {
            return Err(CncError::NotPositive {
                what: "cleanup step",
                value: step,
            });
        }
        let diameter = self.tool_radius * 2.0;
        if self.stepover > diameter {
            return Err(CncError::StepoverTooLarge {
                stepover: self.stepover,
                diameter,
            });
        }
        region.validate()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PocketPass {
    pub z: f64,
    pub offset: f64,
    pub rings: Vec<PassRing>,
    pub open: Vec<Vec<Point2>>,
}

fn z_levels(params: &PocketParams) -> Result<Vec<f64>, CncError> {
    let mut levels = Vec::new();
    let mut cut = 0.0;
    while cut < params.depth {
        if levels.len() >= MAX_LEVELS {
            return Err(CncError::BeyondLimit {
                what: "pocket",
                limit: MAX_LEVELS,
            });
        }
        cut = (cut + params.stepdown).min(params.depth);
        levels.push(params.top - cut);
    }
    Ok(levels)
}

pub fn pocket_passes(region: &Region, params: &PocketParams) -> Result<Vec<PocketPass>, CncError> {
    params.validate(region)?;
    let mut passes = Vec::new();
    for z in z_levels(params)? {
        let mut offset = params.tool_radius;
        let mut count: usize = 0;
        loop {
            if count >= MAX_PASSES {
                return Err(CncError::BeyondLimit {
                    what: "pocket",
                    limit: MAX_PASSES,
                });
            }
            let Some(rings) = region.offset(offset) else {
                break;
            };
            passes.push(PocketPass {
                z,
                offset,
                rings,
                open: Vec::new(),
            });
            count += 1;
            offset += params.stepover;
        }
        if count == 0 {
            return Err(CncError::NoPass);
        }
    }
    Ok(passes)
}

fn rapid(point: Point2, z: f64) -> Move {
    Move::new(MoveKind::Rapid, Point3::new(point.x, point.y, z), None)
}

fn plunge(point: Point2, z: f64, feed: f64) -> Move {
    Move::new(
        MoveKind::Plunge,
        Point3::new(point.x, point.y, z),
        Some(feed),
    )
}

fn retract(point: Point2, z: f64) -> Move {
    Move::new(MoveKind::Retract, Point3::new(point.x, point.y, z), None)
}

fn linear_feed(moves: &mut Vec<Move>, point: Point2, z: f64, feed: f64) {
    moves.push(Move::new(
        MoveKind::Feed,
        Point3::new(point.x, point.y, z),
        Some(feed),
    ));
}

fn arc_to(from: Point2, to: Point2, center: Point2, turn: Turn) -> Result<Arc, CncError> {
    let start = from.distance(center);
    let end = to.distance(center);
    if !(start.is_finite() && start > 0.0) {
        return Err(CncError::Arc {
            reason: "the arc has no radius",
        });
    }
    if (start - end).abs() > CLEARANCE_TOLERANCE * start.max(1.0) {
        return Err(CncError::Arc {
            reason: "the endpoints are not on one circle",
        });
    }
    Ok(Arc::new(center.x - from.x, center.y - from.y, turn))
}

fn append_polyline(
    moves: &mut Vec<Move>,
    region: &Region,
    ring: &[Point2],
    z: f64,
    safe_z: f64,
    params: &PocketParams,
) -> Result<(), CncError> {
    let (Some(first), Some(second)) = (ring.first(), ring.get(1)) else {
        return Ok(());
    };
    let lead = choose_lead(region, *first, second.minus(*first), params.lead_in);
    moves.push(rapid(lead, safe_z));
    moves.push(plunge(lead, z, params.plunge_feed));
    if lead.distance(*first) > 1e-9 {
        linear_feed(moves, *first, z, params.feed);
    }
    for point in ring.iter().skip(1) {
        linear_feed(moves, *point, z, params.feed);
    }
    linear_feed(moves, *first, z, params.feed);
    moves.push(retract(*first, safe_z));
    Ok(())
}

fn append_circle(
    moves: &mut Vec<Move>,
    circle: &Circle,
    z: f64,
    safe_z: f64,
    params: &PocketParams,
) -> Result<(), CncError> {
    let radial = Point2::new(1.0, 0.0);
    let start = circle.point_at(0.0);
    if params.lead_in > 0.0 {
        let lead_center = start.plus(radial.scale(params.lead_in));
        let tangent = Point2::new(-radial.y, radial.x);
        let approach = lead_center.plus(tangent.scale(params.lead_in));
        moves.push(rapid(approach, safe_z));
        moves.push(plunge(approach, z, params.plunge_feed));
        let arc = arc_to(approach, start, lead_center, Turn::CounterClockwise)?;
        moves.push(Move::circular(
            MoveKind::Feed,
            Point3::new(start.x, start.y, z),
            Some(params.feed),
            arc,
        ));
    } else {
        moves.push(rapid(start, safe_z));
        moves.push(plunge(start, z, params.plunge_feed));
    }
    let opposite = circle.center.minus(radial.scale(circle.radius));
    for (from, to) in [(start, opposite), (opposite, start)] {
        let arc = arc_to(from, to, circle.center, Turn::CounterClockwise)?;
        moves.push(Move::circular(
            MoveKind::Feed,
            Point3::new(to.x, to.y, z),
            Some(params.feed),
            arc,
        ));
    }
    moves.push(retract(start, safe_z));
    Ok(())
}

fn append_ring(
    moves: &mut Vec<Move>,
    region: &Region,
    ring: &PassRing,
    z: f64,
    safe_z: f64,
    params: &PocketParams,
) -> Result<(), CncError> {
    match ring {
        PassRing::Polyline(points) => append_polyline(moves, region, points, z, safe_z, params),
        PassRing::Circle(circle) => append_circle(moves, circle, z, safe_z, params),
    }
}

fn choose_lead(region: &Region, start: Point2, edge: Point2, lead_in: f64) -> Point2 {
    let mut lead = start;
    let mut best = region.boundary_distance(start);
    let Some(inward) = edge.left_unit() else {
        return lead;
    };
    let tangent = edge.normalized().unwrap_or(inward);
    for direction in [inward, inward.scale(-1.0), tangent, tangent.scale(-1.0)] {
        let candidate = start.plus(direction.scale(lead_in));
        if !region.contains(candidate) {
            continue;
        }
        let clearance = region.boundary_distance(candidate);
        if clearance > best {
            best = clearance;
            lead = candidate;
        }
    }
    lead
}

fn append_open_run(
    moves: &mut Vec<Move>,
    run: &[Point2],
    z: f64,
    safe_z: f64,
    params: &PocketParams,
) -> Result<(), CncError> {
    let Some(first) = run.first() else {
        return Ok(());
    };
    moves.push(rapid(*first, safe_z));
    moves.push(plunge(*first, z, params.plunge_feed));
    for point in run.iter().skip(1) {
        linear_feed(moves, *point, z, params.feed);
    }
    if let Some(last) = run.last() {
        moves.push(retract(*last, safe_z));
    }
    Ok(())
}

fn assemble(
    region: &Region,
    params: &PocketParams,
    id: PartId,
    operation: PartId,
    rough: &[PocketPass],
    cleanup: Option<&[Vec<Point2>]>,
) -> Result<Toolpath, CncError> {
    let safe_z = params.top + params.clearance;
    let mut levels: Vec<f64> = Vec::new();
    for pass in rough {
        if !levels
            .iter()
            .any(|z| (*z - pass.z).abs() <= CLEARANCE_TOLERANCE)
        {
            levels.push(pass.z);
        }
    }
    let mut moves = Vec::new();
    for z in &levels {
        for pass in rough
            .iter()
            .filter(|pass| (pass.z - z).abs() <= CLEARANCE_TOLERANCE)
        {
            for ring in &pass.rings {
                append_ring(&mut moves, region, ring, pass.z, safe_z, params)?;
            }
        }
        if let Some(cleanup) = cleanup {
            for run in cleanup {
                append_open_run(&mut moves, run, *z, safe_z, params)?;
            }
        }
    }
    for mov in &moves {
        if !mov.kind.is_cut() {
            continue;
        }
        let point = mov.to.xy();
        let clearance = region.boundary_distance(point);
        if !region.contains(point) || clearance < params.tool_radius - CLEARANCE_TOLERANCE {
            return Err(CncError::Gouge {
                x: point.x,
                y: point.y,
            });
        }
    }
    let toolpath = Toolpath {
        id,
        operation,
        moves,
    };
    toolpath
        .validate()
        .map_err(|_error| CncError::MissingFeed)?;
    Ok(toolpath)
}

pub fn rough_toolpath(
    region: &Region,
    params: &PocketParams,
    id: PartId,
    operation: PartId,
) -> Result<Toolpath, CncError> {
    let rough = pocket_passes(region, params)?;
    assemble(region, params, id, operation, &rough, None)
}

pub fn pocket_toolpath(
    region: &Region,
    params: &PocketParams,
    id: PartId,
    operation: PartId,
) -> Result<Toolpath, CncError> {
    let rough = pocket_passes(region, params)?;
    let cleanup = cleanup_runs(region, params, &rough)?;
    assemble(region, params, id, operation, &rough, Some(&cleanup))
}
