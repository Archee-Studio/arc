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

impl Mouth<'_> {
    pub(crate) fn in_floor(&self, p: V3) -> bool {
        bend(self.room, p).is_some_and(|(face, r)| r < WIDE * self.wide && face.dot(self.toward) > FACING)
    }
}
