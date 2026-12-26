use crate::EPSILON;
use crate::path::push_unique;
use crate::piece::Piece;
use crate::segment::Point;
use crate::shape::Shape;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    Perpendicular,
    Tangent,
    Quadrant,
    Nearest,
}

fn on_piece(piece: Piece, p: Point) -> bool {
    piece.contains(piece.param(p, 0.5))
}

fn push_perpendicular(piece: Piece, from: Point, out: &mut Vec<Point>) {
    match piece {
        Piece::Line(_) => {
            let p = piece.at(piece.param(from, 0.5));
            if on_piece(piece, p) {
                push_unique(out, p);
            }
        }
        Piece::Round { center, radius, .. } => {
            let d = from.distance(center);
            if d <= EPSILON {
                return;
            }
            let (ux, uy) = ((from.x - center.x) / d, (from.y - center.y) / d);
            for p in [
                Point::new(center.x + radius * ux, center.y + radius * uy),
                Point::new(center.x - radius * ux, center.y - radius * uy),
            ] {
                if on_piece(piece, p) {
                    push_unique(out, p);
                }
            }
        }
    }
}

fn push_tangent(piece: Piece, from: Point, out: &mut Vec<Point>) {
    let Some((center, radius)) = piece.circle() else {
        return;
    };
    let d = from.distance(center);
    let slack = EPSILON * radius.max(1.0);
    if d < radius - slack {
        return;
    }
    if d <= radius + slack {
        if on_piece(piece, from) {
            push_unique(out, from);
        }
    } else {
        let base = (from.y - center.y).atan2(from.x - center.x);
        let spread = (radius / d).acos();
        for angle in [base + spread, base - spread] {
            let p = Point::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            );
            if on_piece(piece, p) {
                push_unique(out, p);
            }
        }
    }
}

fn push_quadrant(piece: Piece, out: &mut Vec<Point>) {
    let Some((center, radius)) = piece.circle() else {
        return;
    };
    for p in [
        Point::new(center.x + radius, center.y),
        Point::new(center.x, center.y + radius),
        Point::new(center.x - radius, center.y),
        Point::new(center.x, center.y - radius),
    ] {
        if on_piece(piece, p) {
            push_unique(out, p);
        }
    }
}

#[must_use]
pub fn snap_points(kind: SnapKind, shape: &Shape, from: Point) -> Vec<Point> {
    if shape.validate().is_err() || !from.x.is_finite() || !from.y.is_finite() {
        return Vec::new();
    }
    let path = shape.path();
    if kind == SnapKind::Nearest {
        return path.nearest(from).map(|n| n.2).into_iter().collect();
    }
    let mut out = Vec::new();
    for piece in &path.pieces {
        match kind {
            SnapKind::Perpendicular => push_perpendicular(*piece, from, &mut out),
            SnapKind::Tangent => push_tangent(*piece, from, &mut out),
            SnapKind::Quadrant => push_quadrant(*piece, &mut out),
            SnapKind::Nearest => {}
        }
    }
    out
}
