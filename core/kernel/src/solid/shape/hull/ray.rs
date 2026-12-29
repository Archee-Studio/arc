use std::f64::consts::TAU;

use super::{Hull, square};
use crate::solid::outline::{Outline, batch};
use crate::solid::vector::V3;

const SAG: f64 = 1e-3;
const SLACK: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
enum ChordKind {
    Flat { r2: f64 },
    Vertical { x: f64 },
    Taper { x: f64, r: f64, slope: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Chord {
    kind: ChordKind,
    low: f64,
    high: f64,
    top_sq: f64,
}

impl Chord {
    fn new(((x0, r0), (x1, r1)): ((f64, f64), (f64, f64))) -> Self {
        let dx = x1 - x0;
        let (kind, spill) = if dx.abs() < 1e-12 {
            (ChordKind::Vertical { x: x0 }, f64::INFINITY)
        } else if (r1 - r0).abs() < 1e-12 {
            (ChordKind::Flat { r2: r0 * r0 }, SLACK)
        } else {
            let slope = (r1 - r0) / dx;
            (
                ChordKind::Taper {
                    x: x0,
                    r: r0,
                    slope,
                },
                (2.0 * slope.abs() + 1.0) * SLACK,
            )
        };
        let top = r0.abs().max(r1.abs()) + spill;
        Self {
            kind,
            low: x0.min(x1) - SLACK,
            high: x0.max(x1) + SLACK,
            top_sq: if top.is_finite() {
                top * top
            } else {
                f64::INFINITY
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Batch {
    low: f64,
    high: f64,
    top_sq: f64,
    chords: Vec<Chord>,
}

impl Batch {
    fn new(chords: &[Chord]) -> Self {
        Self {
            low: chords
                .iter()
                .map(|chord| chord.low)
                .fold(f64::MAX, f64::min),
            high: chords
                .iter()
                .map(|chord| chord.high)
                .fold(f64::MIN, f64::max),
            top_sq: chords.iter().map(|chord| chord.top_sq).fold(0.0, f64::max),
            chords: chords.to_vec(),
        }
    }
}

pub(super) fn build_chords(outline: &Outline) -> Vec<Batch> {
    let chords: Vec<Chord> = outline.chords(SAG).into_iter().map(Chord::new).collect();
    chords.chunks(batch(chords.len())).map(Batch::new).collect()
}

impl Hull {
    pub(super) fn prism(&self, length: f64, from: V3, way: V3, out: &mut Vec<f64>) {
        let (t_lo, t_hi) = if way.x.abs() > 1e-12 {
            let inv_x = 1.0 / way.x;
            let t0 = -from.x * inv_x;
            let t1 = (length - from.x) * inv_x;
            out.push(t0);
            out.push(t1);
            (t0.min(t1) - 1e-9, t0.max(t1) + 1e-9)
        } else if from.x > 0.0 && from.x < length {
            (f64::NEG_INFINITY, f64::INFINITY)
        } else {
            return;
        };
        let round = way.y.mul_add(way.y, way.z * way.z);
        let size = from.y.abs() + from.z.abs() + self.bounds.size().size() + 1.0;
        if round.sqrt() * 4.0 * size < 1e-14 {
            return;
        }
        let inv_round = if round > 1e-24 { 1.0 / round } else { 0.0 };
        for side in self.ring.across((from.y, from.z), (way.y, way.z)) {
            if let Some((center, radius)) = side.disc {
                let (y, z) = (from.y - center.0, from.z - center.1);
                let half_b = y.mul_add(way.y, z * way.z);
                let c = y.mul_add(y, z * z) - radius * radius;
                let disc = half_b.mul_add(half_b, -(round * c));
                if disc < 0.0 {
                    continue;
                }
                let sq = disc.sqrt();
                for t in [(-half_b - sq) * inv_round, (-half_b + sq) * inv_round] {
                    if t >= t_lo
                        && t <= t_hi
                        && side.holds(t.mul_add(way.y, from.y), t.mul_add(way.z, from.z))
                    {
                        out.push(t);
                    }
                }
            } else {
                let (a, b) = (side.edge.a, side.edge.b);
                let (ey, ez) = (b.0 - a.0, b.1 - a.1);
                let across = way.y.mul_add(ez, -(way.z * ey));
                if across.abs() <= 1e-12 * side.long {
                    continue;
                }
                let (dy, dz) = (a.0 - from.y, a.1 - from.z);
                let u_num = dy.mul_add(way.z, -(dz * way.y));
                let slack = SLACK * across.abs().max(1.0);
                let on_seg = if across > 0.0 {
                    u_num >= -slack && u_num <= across + slack
                } else {
                    u_num <= slack && u_num >= across - slack
                };
                if !on_seg {
                    continue;
                }
                let t = dy.mul_add(ez, -(dz * ey)) / across;
                if t >= t_lo
                    && t <= t_hi
                    && side.holds(t.mul_add(way.y, from.y), t.mul_add(way.z, from.z))
                {
                    out.push(t);
                }
            }
        }
    }

    pub(super) fn turned(&self, sweep: f64, from: V3, way: V3, out: &mut Vec<f64>) {
        let a = way.y.mul_add(way.y, way.z * way.z);
        let half_b = from.y.mul_add(way.y, from.z * way.z);
        let b = 2.0 * half_b;
        let c = from.y.mul_add(from.y, from.z * from.z);
        let inv_a = if a > 1e-12 { 1.0 / a } else { 0.0 };
        let off = if a > 1e-12 {
            (half_b * half_b).mul_add(-inv_a, c)
        } else {
            0.0
        };
        let off = off.mul_add(1.0 - 1e-9, c.mul_add(-1e-12, -1e-6));
        let level = way.x.abs() < f64::MIN_POSITIVE;
        let has_wx = way.x.abs() > 1e-12;
        let inv_wx = if has_wx { 1.0 / way.x } else { 0.0 };
        let missed = |low: f64, high: f64, top_sq: f64| {
            top_sq < off || (level && !(low..=high).contains(&from.x))
        };
        let batches = self
            .chords
            .iter()
            .filter(|batch| !missed(batch.low, batch.high, batch.top_sq));
        for chord in batches.flat_map(|batch| &batch.chords) {
            if missed(chord.low, chord.high, chord.top_sq) {
                continue;
            }
            let held = chord.low..=chord.high;
            match chord.kind {
                ChordKind::Vertical { x } => {
                    if has_wx {
                        let t = (x - from.x) * inv_wx;
                        if held.contains(&t.mul_add(way.x, from.x)) {
                            out.push(t);
                        }
                    }
                }
                ChordKind::Flat { r2 } => {
                    if a > 1e-14 {
                        let disc = half_b.mul_add(half_b, -(a * (c - r2)));
                        if disc >= 0.0 {
                            let sq = disc.sqrt();
                            let t0 = (-half_b - sq) * inv_a;
                            let t1 = (-half_b + sq) * inv_a;
                            if held.contains(&t0.mul_add(way.x, from.x)) {
                                out.push(t0);
                            }
                            if held.contains(&t1.mul_add(way.x, from.x)) {
                                out.push(t1);
                            }
                        }
                    }
                }
                ChordKind::Taper { x, r, slope } => {
                    let base = slope.mul_add(from.x - x, r);
                    let rate = slope * way.x;
                    let [t0, t1] = square(
                        rate.mul_add(-rate, a),
                        (2.0 * base).mul_add(-rate, b),
                        base.mul_add(-base, c),
                    );
                    if let Some(t) = t0
                        && held.contains(&t.mul_add(way.x, from.x))
                    {
                        out.push(t);
                    }
                    if let Some(t) = t1
                        && held.contains(&t.mul_add(way.x, from.x))
                    {
                        out.push(t);
                    }
                }
            }
        }
        if sweep < TAU {
            for angle in [0.0, sweep] {
                let (sin, cos) = angle.sin_cos();
                let rate = way.z.mul_add(cos, -(way.y * sin));
                if rate.abs() > 1e-12 {
                    out.push(-from.z.mul_add(cos, -(from.y * sin)) / rate);
                }
            }
        }
    }
}
