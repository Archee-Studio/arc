use std::f64::consts::TAU;

use arc_design::Quantity;
use arc_solid::{Pose, V3};

use super::{CLOSE, Seat, Tape};
use crate::surface::touches;

const SKIN: f64 = 1e-4;
const LEAST: f64 = 0.05;
const TURNS: u8 = 72;
const STEPS: u8 = 10;

type Corner = (f64, f64);
type Ring = ((f64, f64), f64);
type Runs = Vec<(f64, f64)>;

fn long(runs: &[(f64, f64)]) -> f64 {
    runs.iter().map(|(a, b)| b - a).sum()
}

fn shared(one: &[(f64, f64)], two: &[(f64, f64)]) -> f64 {
    let both = one
        .iter()
        .flat_map(|(a, b)| two.iter().map(move |(c, d)| b.min(*d) - a.max(*c)));
    both.filter(|by| *by > 0.0).sum()
}

impl Tape<'_> {
    fn ringed(&self, seat: &Seat<'_>, (x, r): Corner) -> bool {
        let Some(body) = self.body else {
            return true;
        };
        let poses = || std::iter::once(&seat.pose).chain(seat.twins);
        (0..TURNS).any(|turn| {
            let (sin, cos) = (TAU * f64::from(turn) / f64::from(TURNS)).sin_cos();
            poses().any(|pose| touches(body, pose.apply(V3::new(x, r * cos, r * sin))))
        })
    }

    fn met(&self, seat: &Seat<'_>, start: Corner, stop: Corner) -> bool {
        let far = (stop.0 - start.0).hypot(stop.1 - start.1);
        let Some(body) = self.body.filter(|_| far > CLOSE) else {
            return true;
        };
        let runs = |pose: &Pose, (sin, cos): (f64, f64), by: f64| -> Runs {
            let point = |(x, r): Corner| pose.apply(V3::new(x, (r + by) * cos, (r + by) * sin));
            let (from, to) = (point(start), point(stop));
            let found = body.spans(from, (to - from) * far.recip()).into_iter();
            found
                .map(|(a, b)| (a.max(0.0), b.min(far)))
                .filter(|(a, b)| b > a)
                .collect()
        };
        (0..TURNS).any(|turn| {
            let way = (TAU * f64::from(turn) / f64::from(TURNS)).sin_cos();
            let mut poses = std::iter::once(&seat.pose).chain(seat.twins);
            poses.any(|pose| {
                let (inner, outer) = (runs(pose, way, -SKIN), runs(pose, way, SKIN));
                long(&inner) + long(&outer) - 2.0 * shared(&inner, &outer) > LEAST
            })
        })
    }

    pub(super) fn bored(&self, seat: &Seat<'_>, own: &Quantity, length: f64) -> bool {
        let tip = seat.number("d_end").unwrap_or(own);
        let ends = ((0.0, own.base / 2.0), (length, tip.base / 2.0));
        !seat.node.cut || self.met(seat, ends.0, ends.1)
    }

    pub(super) fn turned(&self, seat: &Seat<'_>, corners: &[Corner], (ends, r): Ring) -> bool {
        !seat.node.cut
            || self.met(seat, (ends.0, r), (ends.1, r))
            || self.sharp(seat, corners, (ends, r))
    }

    fn sharp(&self, seat: &Seat<'_>, corners: &[Corner], (ends, r): Ring) -> bool {
        let x = f64::midpoint(ends.0, ends.1);
        let same = |p: &Corner| (p.0 - x).abs() < CLOSE && (p.1 - r).abs() < CLOSE;
        let faced = |other: Corner| {
            (1..STEPS).any(|step| {
                let by = f64::from(step) / f64::from(STEPS);
                [by, -by].into_iter().any(|by| {
                    let at = ((other.0 - x).mul_add(by, x), (other.1 - r).mul_add(by, r));
                    at.1 > CLOSE && self.ringed(seat, at)
                })
            })
        };
        let count = corners.len();
        let Some(index) = corners.iter().position(same) else {
            return false;
        };
        let beside = [(index + 1) % count, (index + count - 1) % count];
        beside
            .into_iter()
            .all(|other| corners.get(other).is_some_and(|own| faced(*own)))
    }
}

#[cfg(test)]
#[path = "real.test.rs"]
mod tests;
