use crate::geom::{Point2, Point3};
use crate::toolpath::{Move, MoveKind, Turn};

use crate::cnc::analysis::{AnalyzeParams, Simulator};
use crate::cnc::error::CncError;
use crate::cnc::geom::{PassRing, Region};

use super::{CLEARANCE_TOLERANCE, MAX_PASSES, PocketParams, PocketPass, arc_to};

fn feed_move(point: Point2, z: f64, feed: f64) -> Move {
    Move::new(MoveKind::Feed, Point3::new(point.x, point.y, z), Some(feed))
}

fn wall_moves(ring: &PassRing, z: f64, feed: f64) -> Vec<Move> {
    let mut moves = Vec::new();
    match ring {
        PassRing::Polyline(points) => {
            if points.len() >= 2
                && let Some(first) = points.first()
            {
                moves.push(feed_move(*first, z, feed));
                for point in points.iter().skip(1) {
                    moves.push(feed_move(*point, z, feed));
                }
                moves.push(feed_move(*first, z, feed));
            }
        }
        PassRing::Circle(circle) => {
            let radial = Point2::new(1.0, 0.0);
            let start = circle.point_at(0.0);
            let opposite = circle.center.minus(radial.scale(circle.radius));
            for (from, to) in [(start, opposite), (opposite, start)] {
                if let Ok(arc) = arc_to(from, to, circle.center, Turn::CounterClockwise) {
                    moves.push(Move::circular(
                        MoveKind::Feed,
                        Point3::new(to.x, to.y, z),
                        Some(feed),
                        arc,
                    ));
                }
            }
        }
    }
    moves
}

pub fn finish_step(params: &PocketParams) -> f64 {
    params.tool_radius * 1.8
}

fn line_samples(start: Point2, end: Point2, step: f64) -> Vec<Point2> {
    let length = start.distance(end);
    let mut points = Vec::new();
    if length.is_nan() || length <= 0.0 {
        points.push(end);
        return points;
    }
    let mut travelled = 0.0;
    while travelled < length {
        points.push(start.plus(end.minus(start).scale(travelled / length)));
        travelled += step;
    }
    points.push(end);
    points
}

fn engagement_runs(
    simulator: &Simulator,
    span: (Point2, Point2),
    z: f64,
    feed: f64,
    allowance: f64,
) -> Vec<(Point2, Point2)> {
    let mut pieces = vec![(span.0, span.1, 4u32)];
    let mut kept = Vec::new();
    while let Some((a, b, depth)) = pieces.pop() {
        let mov = feed_move(b, z, feed);
        if simulator.peek_move(Point3::new(a.x, a.y, z), &mov) <= allowance + 1e-9 {
            kept.push((a, b));
        } else if depth > 0 {
            let mid = Point2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            pieces.push((mid, b, depth - 1));
            pieces.push((a, mid, depth - 1));
        }
    }
    kept
}

fn commit(simulator: &mut Simulator, span: (Point2, Point2), z: f64, feed: f64) {
    let (from, to) = span;
    let mov = feed_move(to, z, feed);
    simulator.cut_move(Point3::new(from.x, from.y, z), &mov);
}

pub fn cleanup_runs(
    region: &Region,
    params: &PocketParams,
    rough: &[PocketPass],
) -> Result<Vec<Vec<Point2>>, CncError> {
    let analyze = AnalyzeParams {
        tool_radius: params.tool_radius,
        cell: params.tool_radius / 4.0,
        max_engagement: params.max_engagement,
    };
    let mut simulator = Simulator::new(region, &analyze)?;
    simulator.reset_level();
    let Some(first_z) = rough.first().map(|pass| pass.z) else {
        return Ok(Vec::new());
    };
    for pass in rough
        .iter()
        .filter(|pass| (pass.z - first_z).abs() <= CLEARANCE_TOLERANCE)
    {
        for ring in &pass.rings {
            simulator.mark_entry();
            let mut previous: Option<Point3> = None;
            for mov in wall_moves(ring, pass.z, params.feed) {
                let from = previous.unwrap_or(mov.to);
                simulator.cut_move(from, &mov);
                previous = Some(mov.to);
            }
        }
    }
    let patches = simulator.coverage().patches;
    let wanted = params
        .cleanup_step
        .unwrap_or_else(|| finish_step(params))
        .clamp(params.tool_radius * 0.25, params.tool_radius * 2.0);
    let fine = params.tool_radius / 8.0;
    let mut runs = Vec::new();
    let mut lines: usize = 0;
    for patch in &patches {
        if patch.area <= analyze.cell * analyze.cell {
            continue;
        }
        let horizontal = patch.bounds.width() >= patch.bounds.height();
        let (along_min, along_max, across_min, across_max) = if horizontal {
            (
                patch.bounds.min.x,
                patch.bounds.max.x,
                patch.bounds.min.y,
                patch.bounds.max.y,
            )
        } else {
            (
                patch.bounds.min.y,
                patch.bounds.max.y,
                patch.bounds.min.x,
                patch.bounds.max.x,
            )
        };
        let short = (across_max - across_min).max(0.0);
        let step = if short > 0.0 {
            short / (short / wanted).ceil().max(1.0)
        } else {
            wanted
        };
        let mut across = across_min;
        while across <= across_max {
            lines += 1;
            if lines > MAX_PASSES {
                return Err(CncError::BeyondLimit {
                    what: "cleanup lines",
                    limit: MAX_PASSES,
                });
            }
            let (start, end) = if horizontal {
                (
                    Point2::new(along_min, across),
                    Point2::new(along_max, across),
                )
            } else {
                (
                    Point2::new(across, along_min),
                    Point2::new(across, along_max),
                )
            };
            let mut span: Option<(Point2, Point2)> = None;
            for point in line_samples(start, end, fine) {
                let keep = region.contains(point)
                    && region.boundary_distance(point) >= params.tool_radius - CLEARANCE_TOLERANCE
                    && simulator.uncut_within(point, params.tool_radius);
                if keep {
                    if let Some((_, last)) = &mut span {
                        *last = point;
                    } else {
                        span = Some((point, point));
                    }
                } else if let Some((first, last)) = span.take()
                    && first.distance(last) >= fine
                {
                    for piece in engagement_runs(
                        &simulator,
                        (first, last),
                        first_z,
                        params.feed,
                        params.max_engagement,
                    ) {
                        commit(&mut simulator, piece, first_z, params.feed);
                        runs.push(vec![piece.0, piece.1]);
                    }
                }
            }
            if let Some((first, last)) = span
                && first.distance(last) >= fine
            {
                for piece in engagement_runs(
                    &simulator,
                    (first, last),
                    first_z,
                    params.feed,
                    params.max_engagement,
                ) {
                    commit(&mut simulator, piece, first_z, params.feed);
                    runs.push(vec![piece.0, piece.1]);
                }
            }
            across += step;
        }
    }
    Ok(runs)
}
