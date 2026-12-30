use arc_kernel::solid::{Outline, Pose, Shape};

use super::clip::SEAM;
use super::face::Rim;
use super::fill::{Fill, Run, Site};

const PEEK: f64 = 0.05;
const HALF: [f64; 3] = [0.25, 0.5, 0.9];
const NEAR: f64 = 1e-3;
const HALVES: i32 = 40;
const DEPTHS: [f64; 7] = [0.1, 0.25, 0.5, 1.0, 1.5, 2.5, 4.0];

pub(super) struct Heel {
    pub(super) to: f64,
    pub(super) fill: Fill,
}

fn last(most: f64, holds: impl Fn(f64) -> bool) -> f64 {
    if holds(most) {
        return most;
    }
    let (mut low, mut high) = (0.0, most);
    for _ in 0..HALVES {
        let middle = f64::midpoint(low, high);
        if holds(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

pub(super) fn seam(rim: &Rim, run: Run) -> Fill {
    let (a, b, up) = (rim.at(run.from), rim.at(run.to), rim.up());
    let x = (b - a).unit();
    let corners = [(0.0, -SEAM), (SEAM, -SEAM), (SEAM, SEAM), (0.0, SEAM)];
    let shape = Shape::Extrude {
        outline: Outline::polygon(&corners),
        length: (b - a).size(),
    };
    Fill::new(shape, Pose::new(a, x, up))
}

impl Site<'_> {
    pub(super) fn heel(&self, rim: &Rim, run: Run, (end, wide): (f64, f64)) -> Option<Heel> {
        if rim.edge.round().is_some() || !rim.upright() {
            return None;
        }
        let (from, to) = if end > 0.5 {
            (run.from, run.to)
        } else {
            (run.to, run.from)
        };
        let (tip, way) = (rim.at(to), (rim.at(to) - rim.at(from)).unit());
        let met = (end > 0.5 && to >= 1.0) || (end < 0.5 && to <= 0.0);
        if met {
            return None;
        }
        let (out, up) = (rim.out(0.5), rim.up());
        let toe = tip + out * (self.r - NEAR);
        let most = 4.0 * self.r;
        let reach = |deep: f64| last(most, |far| self.host.contains(toe + way * far - up * deep));
        let ends = DEPTHS.map(|part| (reach(part * self.r), part * self.r));
        let (far, low) = ends
            .into_iter()
            .fold((0.0, 0.0), |a, b| if b.0 > a.0 + NEAR { b } else { a });
        if far < 0.1 || far >= most {
            return None;
        }
        let edge = toe + way * (far - NEAR);
        let deep = low - last(low, |rise| self.host.contains(edge - up * (low - rise)));
        let above = |part: &f64| {
            self.rest
                .contains(tip + way * (far * part) + (out + up) * PEEK)
        };
        if HALF.iter().any(above) {
            return None;
        }
        let stands = |by: f64| self.own.contains(tip + way * by - out * NEAR + up * NEAR);
        if !stands(far - 2.0 * NEAR) || !stands(0.5 * far) {
            return None;
        }
        let back = (0.5 * wide).max(0.5 * self.r);
        let corners = [(-back, -deep), (self.r, -deep), (self.r, 0.0), (-back, 0.0)];
        let x = out.cross(up);
        let (seat, corners) = if x.dot(way) > 0.0 {
            (Pose::new(tip, x, out), corners)
        } else {
            (Pose::new(tip + way * far, x, out), corners)
        };
        let shape = Shape::Extrude {
            outline: Outline::polygon(&corners),
            length: far,
        };
        let long = rim.length().max(NEAR);
        let shift = (rim.at(1.0) - rim.at(0.0)).dot(way).signum();
        Some(Heel {
            to: shift.mul_add(far / long, to),
            fill: Fill::new(shape, seat),
        })
    }
}
