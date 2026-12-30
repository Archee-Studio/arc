use arc_kernel::solid::{Body, Leaf, Shape, V3};

use crate::project::view::sight::line::Line;
use crate::project::view::sight::ring::LOOSE;

const SIDE_ON: f64 = 0.1;
const FACING: f64 = 1e-3;
const WIDE: f64 = 1.5;

fn bend(room: &Leaf, p: V3) -> Option<(V3, f64)> {
    let Shape::Extrude { outline, .. } = &room.shape else {
        return None;
    };
    let own = room.back.apply(p);
    let found = outline
        .edges()
        .filter_map(|edge| edge.round())
        .find(|round| {
            let off = (own.y - round.center.0, own.z - round.center.1);
            let along = (off.1.atan2(off.0) - round.from) * round.sweep.signum();
            let turn = along.rem_euclid(std::f64::consts::TAU);
            (off.0.hypot(off.1) - round.radius).abs() < LOOSE && turn < round.sweep.abs() + LOOSE
        })?;
    let to = V3::new(0.0, found.center.0 - own.y, found.center.1 - own.z);
    Some((room.pose.turn(to).unit(), found.radius))
}

pub(crate) struct Mouth<'a> {
    room: &'a Leaf,
    wide: f64,
    toward: V3,
}

pub(crate) fn mouth<'a>(body: &'a Body, line: &Line, toward: V3) -> Option<Mouth<'a>> {
    let [Some(one), Some(two)] = line.owners else {
        return None;
    };
    let (one, two) = (body.leaves.get(one)?, body.leaves.get(two)?);
    let hole = |leaf: &Leaf| {
        matches!(leaf.shape, Shape::Turn { .. }) && leaf.pose.x.dot(toward).abs() < SIDE_ON
    };
    let (room, drill) = if hole(two) { (one, two) } else { (two, one) };
    let wide = drill.shape.outline().bounds().1.1;
    (one.cut && two.cut && hole(drill)).then_some(Mouth { room, wide, toward })
}

pub(crate) fn fillet_wall(body: &Body, p: V3, toward: V3) -> bool {
    for leaf in body.leaves.iter().filter(|leaf| leaf.cut && !leaf.fill) {
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            continue;
        };
        if *sweep < std::f64::consts::TAU - 1e-3 || leaf.pose.x.dot(toward).abs() >= SIDE_ON {
            continue;
        }
        let (low, high) = outline.bounds();
        if low.1 <= 0.05 {
            continue;
        }
        let axis = leaf.pose.x.unit();
        let up = axis.cross(toward).unit();
        if !up.x.is_finite() {
            continue;
        }
        let off = p - leaf.pose.at;
        let along = off.dot(axis);
        let r_2d = off.dot(up).abs();
        for edge in outline.edges() {
            let Some(round) = edge.round() else { continue };
            let (cx, cy, r) = (round.center.0, round.center.1, round.radius);
            if r <= 0.05 || cy <= r + 0.05 {
                continue;
            }
            if (high.0 - low.0) > 2.5 * r + 2.0 || (high.1 - low.1) > 2.5 * r + 2.0 {
                continue;
            }
            let bore_r = cy - r;
            let mid = edge.at(0.5);
            if mid.1 >= cy - 1e-3 {
                continue;
            }
            let wall_x = if (edge.a.1 - cy).abs() < 0.05 && (edge.a.0 - cx).abs() > 0.5 * r {
                edge.a.0
            } else if (edge.b.1 - cy).abs() < 0.05 && (edge.b.0 - cx).abs() > 0.5 * r {
                edge.b.0
            } else {
                continue;
            };
            if (along - wall_x).abs() < 0.05 && r_2d >= bore_r - 0.05 && r_2d < cy - 0.05 {
                return true;
            }
        }
    }
    false
}

impl Mouth<'_> {
    pub(crate) fn in_floor(&self, p: V3) -> bool {
        bend(self.room, p).is_some_and(|(face, r)| r < WIDE * self.wide && face.dot(self.toward) > FACING)
    }
}

#[cfg(test)]
mod tests {
    use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

    use super::fillet_wall;

    fn v(x: f64, y: f64, bulge: f64) -> Vertex {
        Vertex { x, y, bulge }
    }

    fn body_with(outline: Outline) -> Body {
        let leaf = Leaf::new(
            "cut",
            Shape::Turn {
                outline,
                sweep: std::f64::consts::TAU,
            },
            Pose::new(V3::default(), V3::X, V3::Y),
        )
        .hole();
        Body {
            path: "part".to_owned(),
            leaves: vec![leaf],
        }
    }

    #[test]
    fn fillet_wall_omits_hollow_mouth_round_and_keeps_solid_hole_fillet() {
        let hollow = Outline {
            vertices: vec![
                v(0.0, 66.0, 0.0),
                v(5.0, 66.0, 0.0),
                v(5.0, 71.0, 0.0),
                v(4.0, 71.0, 0.0),
                v(4.0, 71.0, -(std::f64::consts::SQRT_2 - 1.0)),
                v(0.0, 67.0, 0.0),
            ],
        };
        let solid_hole = Outline {
            vertices: vec![
                v(0.0, 0.0, 0.0),
                v(30.0, 0.0, 0.0),
                v(30.0, 24.0, 0.0),
                v(30.0, 24.0, -(std::f64::consts::SQRT_2 - 1.0)),
                v(26.0, 20.0, 0.0),
                v(0.0, 20.0, 0.0),
            ],
        };
        let p_hollow = V3::new(4.0, 0.0, 69.0);
        assert!(fillet_wall(&body_with(hollow), p_hollow, V3::Y));
        let p_solid = V3::new(30.0, 0.0, 22.0);
        assert!(!fillet_wall(&body_with(solid_hole), p_solid, V3::Y));
    }
}
