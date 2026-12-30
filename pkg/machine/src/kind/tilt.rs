use std::f64::consts::PI;

use arc_kernel::solid::{FeatureKind, Outline, Pose, Shape, V3, Vertex};

use super::Raw;
use crate::value::Wrong;

const OVER: f64 = 1.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct Face {
    pub(super) at: V3,
    pub(super) out: V3,
}

fn meet(a: Face, b: Face, c: Face) -> Option<V3> {
    let (bc, ca, ab) = (b.out.cross(c.out), c.out.cross(a.out), a.out.cross(b.out));
    let size = a.out.dot(bc);
    let far = bc * a.out.dot(a.at) + ca * b.out.dot(b.at) + ab * c.out.dot(c.at);
    (size.abs() > 1e-9).then(|| far * size.recip())
}

fn strip(wall: Face, end: Face, (from, to): (V3, V3), r: f64) -> Raw {
    let way = (to - from).unit();
    let inner = PI - wall.out.dot(end.out).clamp(-1.0, 1.0).acos();
    let reach = r / (inner / 2.0).tan();
    let into = |face: Face, other: Face| {
        let along = face.out.cross(way).unit();
        if along.dot(other.out) > 0.0 { -along } else { along }
    };
    let (low, high) = (into(wall, end) * reach, into(end, wall) * reach);
    let more = 2.0 * reach + OVER;
    let pose = Pose::new(from - way * more, way, wall.out);
    let flat = |v: V3| (v.dot(pose.y), v.dot(pose.z));
    let ((ax, ay), (bx, by)) = (flat(low), flat(high));
    let side = (by - ay).mul_add(ax, -((bx - ax) * ay));
    let bulge = ((PI - inner) / 4.0).tan() * -side.signum();
    let spots = [
        (low, bulge),
        (high, 0.0),
        (high + end.out * OVER, 0.0),
        ((wall.out + end.out) * (2.0 * OVER), 0.0),
        (low + wall.out * OVER, 0.0),
    ];
    let vertices = spots.map(|(at, bulge)| {
        let (x, y) = flat(at);
        Vertex { x, y, bulge }
    });
    let mut edge_kinds = vec![FeatureKind::Plain; spots.len()];
    if let Some(first) = edge_kinds.first_mut() {
        *first = FeatureKind::Round;
    }
    Raw {
        shape: Shape::Extrude {
            outline: Outline {
                vertices: vertices.to_vec(),
            },
            length: 2.0_f64.mul_add(more, (to - from).size()),
        },
        pose,
        hollow: true,
        trims: Vec::new(),
        kind: FeatureKind::Round,
        edge_kinds,
    }
}

pub(super) fn rounded(walls: &[Face], end: Face, r: f64) -> Result<Vec<Raw>, Wrong> {
    let next = walls.iter().cycle().skip(1);
    let corners: Option<Vec<V3>> = walls
        .iter()
        .zip(next)
        .map(|(one, two)| meet(*one, *two, end))
        .collect();
    let corners = corners.ok_or_else(|| {
        Wrong::new(
            "an end that leans with `pull` \"up\" has no even round where the outline is round",
            "keep the corners of the outline sharp, or pull along the axis and draw the outline from above",
        )
    })?;
    let before = corners.iter().cycle().skip(corners.len().saturating_sub(1));
    let sides = walls.iter().zip(before.zip(&corners));
    Ok(sides
        .map(|(wall, (from, to))| strip(*wall, end, (*from, *to), r))
        .collect())
}
