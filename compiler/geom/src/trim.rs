use crate::boxes::BBox;
use crate::error::GeomError;
use crate::intersect::{curve_points, piece_hits};
use crate::path::{Closure, Path, count};
use crate::piece::{MERGE, Piece};
use crate::segment::Point;
use crate::shape::Shape;

fn cuts(path: &Path, edges: &[Shape]) -> Vec<(f64, Point)> {
    let mut found: Vec<(f64, Point)> = Vec::new();
    let n = path.pieces.len();
    let piece_boxes: Vec<BBox> = path
        .pieces
        .iter()
        .map(|p| BBox::of_piece(*p).grown(MERGE))
        .collect();
    let Some(target_box) = piece_boxes.iter().copied().reduce(BBox::union) else {
        return Vec::new();
    };
    let use_index = n >= 16;
    let mut order = Vec::new();
    let mut sorted_min_x = Vec::new();
    let mut prefix_max_x = Vec::new();
    if use_index {
        order = (0..n).collect();
        order.sort_unstable_by(|&i, &j| {
            let xi = piece_boxes.get(i).map_or(0.0, |b| b.min.x);
            let xj = piece_boxes.get(j).map_or(0.0, |b| b.min.x);
            xi.total_cmp(&xj).then_with(|| i.cmp(&j))
        });
        sorted_min_x.reserve(n);
        prefix_max_x.reserve(n);
        let mut running_max = f64::NEG_INFINITY;
        for &idx in &order {
            if let Some(pb) = piece_boxes.get(idx) {
                sorted_min_x.push(pb.min.x);
                running_max = running_max.max(pb.max.x);
                prefix_max_x.push(running_max);
            }
        }
    }
    for edge in edges {
        if edge.validate().is_err() {
            continue;
        }
        let edge = edge.path();
        for q in &edge.pieces {
            let qb = BBox::of_piece(*q).grown(MERGE);
            if !target_box.intersects(qb) {
                continue;
            }
            if use_index {
                let upper = sorted_min_x.partition_point(|&x| x <= qb.max.x);
                for pos in (0..upper).rev() {
                    if prefix_max_x.get(pos).is_some_and(|&mx| mx < qb.min.x) {
                        break;
                    }
                    if let Some(&i) = order.get(pos)
                        && let (Some(piece), Some(&pb)) = (path.pieces.get(i), piece_boxes.get(i))
                        && pb.intersects(qb)
                    {
                        for hit in piece_hits(piece, q) {
                            let t = piece.param(hit, 0.5).clamp(0.0, 1.0);
                            found.push((count(i) + t, hit));
                        }
                    }
                }
            } else {
                for ((i, piece), &pb) in path.pieces.iter().enumerate().zip(&piece_boxes) {
                    if !pb.intersects(qb) {
                        continue;
                    }
                    for hit in piece_hits(piece, q) {
                        let t = piece.param(hit, 0.5).clamp(0.0, 1.0);
                        found.push((count(i) + t, hit));
                    }
                }
            }
        }
    }
    found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let ends = (path.start_point(), path.end_point());
    let merge_sq = MERGE * MERGE;
    let mut out: Vec<(f64, Point)> = Vec::new();
    for (s, p) in found {
        let at_end = !path.closed
            && (ends.0.is_some_and(|e| e.distance_sq(p) <= merge_sq)
                || ends.1.is_some_and(|e| e.distance_sq(p) <= merge_sq));
        let repeat = out
            .last()
            .is_some_and(|(_, q)| q.distance_sq(p) <= merge_sq);
        if !at_end && !repeat {
            out.push((s, p));
        }
    }
    if path.closed
        && out.len() > 1
        && let (Some(first), Some(last)) = (out.first(), out.last())
        && first.1.distance_sq(last.1) <= merge_sq
    {
        out.pop();
    }
    out
}

pub fn trim(target: &Shape, edges: &[Shape], pick: Point) -> Result<Vec<Shape>, GeomError> {
    target.validate()?;
    if !pick.x.is_finite() || !pick.y.is_finite() {
        return Err(GeomError::BadShape("pick"));
    }
    let path = target.path();
    let cuts = cuts(&path, edges);
    let (_, s_pick, _, _) = path
        .nearest(pick)
        .ok_or(GeomError::BadShape("empty shape"))?;
    let before = cuts.iter().rev().find(|c| c.0 <= s_pick).map(|c| c.0);
    let after = cuts.iter().find(|c| c.0 > s_pick).map(|c| c.0);
    let kept: Vec<Vec<Piece>> = if path.closed {
        let (Some(first), Some(last)) = (cuts.first(), cuts.last()) else {
            return Err(GeomError::NoCut);
        };
        if cuts.len() < 2 {
            return Err(GeomError::NoCut);
        }
        let lo = before.unwrap_or(last.0);
        let hi = after.unwrap_or(first.0);
        vec![path.forward(hi, lo)]
    } else {
        if cuts.is_empty() {
            return Err(GeomError::NoCut);
        }
        let mut parts = Vec::new();
        if let Some(lo) = before {
            parts.push(path.slice(0.0, lo));
        }
        if let Some(hi) = after {
            parts.push(path.slice(hi, path.len()));
        }
        parts
    };
    Ok(kept
        .iter()
        .filter_map(|pieces| path.shape_of(pieces, Closure::Open))
        .collect())
}

pub fn extend(target: &Shape, bounds: &[Shape], pick: Point) -> Result<Shape, GeomError> {
    target.validate()?;
    if !pick.x.is_finite() || !pick.y.is_finite() {
        return Err(GeomError::BadShape("pick"));
    }
    let path = target.path();
    if path.closed {
        return Err(GeomError::Unsupported(
            "a closed shape has no end to extend",
        ));
    }
    let (Some(start), Some(end)) = (path.start_point(), path.end_point()) else {
        return Err(GeomError::BadShape("empty shape"));
    };
    let at_start = pick.distance(start) < pick.distance(end);
    let mut working = if at_start { path.reversed() } else { path };
    let Some(last) = working.pieces.last().copied() else {
        return Err(GeomError::BadShape("empty shape"));
    };
    let period = last.period();
    let hint = if period.is_finite() {
        f64::midpoint(1.0, period)
    } else {
        2.0
    };
    let slack = last.slack();
    let reach = bounds
        .iter()
        .filter(|b| b.validate().is_ok())
        .flat_map(|b| b.path().pieces)
        .flat_map(|q| {
            curve_points(&last, &q)
                .into_iter()
                .filter(move |p| q.contains(q.param(*p, 0.5)))
                .collect::<Vec<_>>()
        })
        .map(|p| last.param(p, hint))
        .filter(|t| *t > 1.0 + slack && *t < period)
        .min_by(f64::total_cmp)
        .ok_or(GeomError::NoBoundary)?;
    let mut pieces = std::mem::take(&mut working.pieces);
    pieces.pop();
    pieces.push(last.slice(0.0, reach));
    let grown = working.with(pieces, Closure::Open);
    let result = if at_start {
        let reversed = grown.reversed();
        reversed.shape_of(&reversed.pieces, Closure::Open)
    } else {
        grown.shape_of(&grown.pieces, Closure::Open)
    };
    result.ok_or(GeomError::NoSolution("nothing is left"))
}
