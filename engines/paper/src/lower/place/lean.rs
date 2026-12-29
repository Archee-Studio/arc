use arc_kernel::solid::{Pose, V3};

use super::Placer;
use super::stand::{Look, Stand};
use super::types::{Found, Wrong};
use crate::lower::kind::lean as lean_of;

const FLAT: f64 = 0.999;

impl Placer<'_> {
    pub(super) fn met(&self, stand: &Stand, poses: &[Pose]) -> Found<Option<Wrong>> {
        if self.cuts(stand.mover.id)? != Some(false) {
            return Ok(None);
        }
        let lift = stand.fields.list(2).first().copied().unwrap_or(0.0);
        for (base, pose) in stand.hosts.iter().zip(poses) {
            let Look::Side(way) = base.look else {
                continue;
            };
            let Some((up, deep)) = lean_of(&self.sizes(base.spot.id)?) else {
                continue;
            };
            let pull = pose
                .then(&base.spot.pose)
                .turn(if up { V3::Z } else { V3::X });
            if pull.dot(way.out()).abs() > FLAT || lift <= -deep {
                continue;
            }
            let need = (deep * 10.0).ceil() / 10.0;
            return Ok(Some(Wrong::new(
                format!(
                    "`{}` leans by its draft, so a flat foot on it leaves a gap",
                    base.name
                ),
                format!(
                    "sink the foot into the wall: lift = -{need} mm, and make it that much longer"
                ),
            )));
        }
        Ok(None)
    }
}
