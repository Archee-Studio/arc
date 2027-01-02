use std::f64::consts::FRAC_PI_2;

use arc_machine::{Node, Piece, bevel};
use arc_kernel::solid::{Box3, Edge, Pose, Shape, V3};

use crate::layout::marks::edge::arcs;
use crate::layout::marks::measure::{Seat, Tape, near};

fn spots(piece: &Piece) -> Vec<(V3, V3)> {
    let arc = |s: f64| {
        let edge = piece.shape.outline().edges().nth(1);
        edge.map_or((0.0, 0.0), |edge| edge.at(s))
    };
    let shares = [0.5, 0.35, 0.65];
    match &piece.shape {
        Shape::Extrude { length, .. } => [*length, 0.0, 0.5 * length, 0.9 * length, 0.1 * length]
            .into_iter()
            .flat_map(|x| shares.map(|s| (V3::new(x, arc(s).0, arc(s).1), V3::X)))
            .collect(),
        Shape::Turn { sweep, .. } => (0..4)
            .map(|quarter| f64::from(quarter) * FRAC_PI_2)
            .filter(|turn| *turn <= *sweep + 1e-9)
            .flat_map(|turn| {
                let (sin, cos) = turn.sin_cos();
                shares.map(|s| {
                    let (x, r) = arc(s);
                    (V3::new(x, r * cos, r * sin), V3::new(0.0, -sin, cos))
                })
            })
            .collect(),
        Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => Vec::new(),
    }
}

impl Tape<'_> {
    pub(crate) fn blended(&mut self, node: &Node, pose: &Pose) {
        let cut = node.fact("size").and_then(bevel);
        for round in &node.rounds {
            let square = |v: f64| v.abs() > 0.999;
            let rank = |normal: V3| {
                let way = pose.turn(normal);
                match (square(way.y), square(way.x) || square(way.z)) {
                    (true, _) => 0,
                    (_, true) => 1,
                    _ => 2,
                }
            };
            let seen = round.pieces.iter().flat_map(|piece| {
                spots(piece).into_iter().filter_map(|(at, normal)| {
                    let (at, normal) = (piece.pose.apply(at), piece.pose.turn(normal));
                    let at = self.left(pose, &|_| at)?;
                    Some((at, normal))
                })
            });
            let Some((at, normal)) = seen.min_by_key(|(_, normal)| rank(*normal)) else {
                continue;
            };
            let own = Seat {
                node,
                pose: *pose,
                around: Box3 { low: at, high: at },
                twins: &[],
            };
            match &cut {
                Some(cut) => self.cut(&own, cut, None, at, normal),
                None if self.notes.iter().any(|note| near(note, round.size)) => {}
                None => self.note(&own, "fillet", round.size, at, normal),
            }
        }
    }

    pub(crate) fn cast(&mut self, node: &Node, pose: &Pose, around: Box3) {
        for round in &node.rounds {
            let known = self.notes.iter().any(|note| near(note, round.size));
            let straight = |piece: &&Piece| matches!(piece.shape, Shape::Extrude { .. });
            let first = round.pieces.iter().find(straight);
            let Some(piece) = first.or(round.pieces.first()).filter(|_| !known) else {
                continue;
            };
            let (at, normal) = match &piece.shape {
                Shape::Extrude { outline, length } => {
                    let arc = outline
                        .edges()
                        .nth(1)
                        .map_or((0.0, 0.0), |edge| edge.at(0.5));
                    (V3::new(*length, arc.0, arc.1), piece.pose.x)
                }
                Shape::Turn { outline, .. } => {
                    let arc = outline
                        .edges()
                        .nth(1)
                        .map_or((0.0, 0.0), |edge| edge.at(0.5));
                    (V3::new(arc.0, arc.1, 0.0), piece.pose.z)
                }
                Shape::Loft { .. } | Shape::Sweep { .. } | Shape::Shell { .. } => continue,
            };
            let own = Seat {
                node,
                pose: *pose,
                around,
                twins: &[],
            };
            self.note(&own, "fillet", round.size, piece.pose.apply(at), normal);
        }
    }

    pub(crate) fn cornered(&mut self, seat: &Seat<'_>) {
        let Some(piece) = seat.node.pieces.first() else {
            return;
        };
        let Shape::Extrude { length, .. } = &piece.shape else {
            return;
        };
        let pose = seat.pose.then(&piece.pose);
        let spot = |edge: &Edge| {
            [*length, 0.0].into_iter().find_map(|x| {
                let at = |t: f64| V3::new(x, edge.at(t).0, edge.at(t).1);
                self.left(&pose, &at).map(|at| (at.y, at.z))
            })
        };
        for (r, tips) in arcs(&piece.shape, &spot) {
            for (u, v) in tips {
                let at = piece.pose.apply(V3::new(*length, u, v));
                self.note(seat, "fillet", r, at, piece.pose.x);
                if let Some(note) = self.notes.iter_mut().find(|note| near(note, r)) {
                    note.twins.push(seat.pose.apply(at));
                }
            }
        }
    }
}
