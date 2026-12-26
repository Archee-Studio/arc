use std::f64::consts::TAU;
use std::sync::LazyLock;

use arc_solid::{Near, V3};

pub(super) const RING: i32 = 24;
const RING_LEN: usize = 24;
const LOOK: i32 = 12;
const LOOK_LEN: usize = 12;
pub(super) const NEAR: f64 = 2e-3;
pub(super) const LOOSE: f64 = 0.2;

pub(super) struct Ring {
    pub(super) inside: i32,
    pub(super) smooth: bool,
}

pub(super) type Slot = (f64, (f64, f64));

fn ring_slots(shift: f64) -> [Slot; RING_LEN] {
    std::array::from_fn(|index| {
        let angle = (f64::from(u32::try_from(index).unwrap_or(0)) + shift) * TAU / f64::from(RING);
        (angle, angle.sin_cos())
    })
}

fn look_slots(shift: f64) -> [Slot; LOOK_LEN] {
    const ORDER: [u32; LOOK_LEN] = [0, 6, 3, 9, 1, 7, 4, 10, 2, 8, 5, 11];
    std::array::from_fn(|index| {
        let slot = ORDER.get(index).copied().unwrap_or(0);
        let angle = (f64::from(slot) + shift) * TAU / f64::from(LOOK);
        (angle, angle.sin_cos())
    })
}

static AROUND: LazyLock<[Slot; RING_LEN]> = LazyLock::new(|| ring_slots(0.37));
pub(super) static PEEKS: LazyLock<[Slot; LOOK_LEN]> = LazyLock::new(|| look_slots(0.21));

#[inline]
fn trisect(lo: (f64, f64), hi: (f64, f64)) -> ((f64, f64), (f64, f64)) {
    let s1 = 2.0_f64.mul_add(lo.0, hi.0);
    let c1 = 2.0_f64.mul_add(lo.1, hi.1);
    let i1 = 1.0 / s1.mul_add(s1, c1 * c1).sqrt();
    let s2 = 2.0_f64.mul_add(hi.0, lo.0);
    let c2 = 2.0_f64.mul_add(hi.1, lo.1);
    let i2 = 1.0 / s2.mul_add(s2, c2 * c2).sqrt();
    ((s1 * i1, c1 * i1), (s2 * i2, c2 * i2))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Check {
    Full,
    SplitOnly,
}

pub(super) fn ring_near(near: &Near<'_>, p: V3, tangent: V3, bend: f64, check: Check) -> Ring {
    hoop_near(near, (p, NEAR), tangent, bend, check)
}

pub(super) fn hoop_near(
    near: &Near<'_>,
    (p, r): (V3, f64),
    tangent: V3,
    bend: f64,
    check: Check,
) -> Ring {
    let need_smooth = check == Check::Full;
    let a = tangent.normal();
    let b = tangent.cross(a);
    let ra = a * r;
    let rb = b * r;
    let mut flags = [false; RING_LEN];
    let mut inside = 0_i32;
    let mut total = 0_i32;
    for (flag_chunk, &[s0, s1, s2, s3]) in flags
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(AROUND.as_chunks::<4>().0.iter())
    {
        let pts = [
            p + ra * s0.1.1 + rb * s0.1.0,
            p + ra * s1.1.1 + rb * s1.1.0,
            p + ra * s2.1.1 + rb * s2.1.0,
            p + ra * s3.1.1 + rb * s3.1.0,
        ];
        let hits = near.contains_batch4(pts);
        *flag_chunk = hits;
        inside += i32::from(hits[0]) + i32::from(hits[1]) + i32::from(hits[2]) + i32::from(hits[3]);
        total += 4;
        if !need_smooth && inside > 0 && inside < total {
            return Ring {
                inside,
                smooth: false,
            };
        }
    }
    if !need_smooth {
        return Ring {
            inside,
            smooth: false,
        };
    }
    let mut turns = [(0_usize, false); 2];
    let mut turn_count = 0_usize;
    let first = flags[0];
    for (idx, &held) in flags.iter().enumerate() {
        let next_held = flags.get(idx + 1).copied().unwrap_or(first);
        if held != next_held {
            if let Some(slot) = turns.get_mut(turn_count) {
                *slot = (idx, held);
            }
            turn_count += 1;
        }
    }
    let smooth = if turn_count == 2 && (inside - RING / 2).abs() <= 2 {
        let (idx0, held0) = turns[0];
        let (idx1, held1) = turns[1];
        let next0 = if idx0 + 1 < RING_LEN { idx0 + 1 } else { 0 };
        let next1 = if idx1 + 1 < RING_LEN { idx1 + 1 } else { 0 };
        let mut lo0 = AROUND.get(idx0).map_or((0.0, 1.0), |s| s.1);
        let mut hi0 = AROUND.get(next0).map_or((0.0, 1.0), |s| s.1);
        let mut lo1 = AROUND.get(idx1).map_or((0.0, 1.0), |s| s.1);
        let mut hi1 = AROUND.get(next1).map_or((0.0, 1.0), |s| s.1);
        for _ in 0..8 {
            let (m0a, m0b) = trisect(lo0, hi0);
            let (m1a, m1b) = trisect(lo1, hi1);
            let hits = near.contains_batch4([
                p + ra * m0a.1 + rb * m0a.0,
                p + ra * m0b.1 + rb * m0b.0,
                p + ra * m1a.1 + rb * m1a.0,
                p + ra * m1b.1 + rb * m1b.0,
            ]);
            if hits[0] != held0 {
                hi0 = m0a;
            } else if hits[1] != held0 {
                lo0 = m0a;
                hi0 = m0b;
            } else {
                lo0 = m0b;
            }
            if hits[2] != held1 {
                hi1 = m1a;
            } else if hits[3] != held1 {
                lo1 = m1a;
                hi1 = m1b;
            } else {
                lo1 = m1b;
            }
        }
        let dot = lo0.0.mul_add(lo1.0, lo0.1 * lo1.1);
        dot < -bend.cos()
    } else {
        false
    };
    Ring { inside, smooth }
}

pub(super) fn smooth_near(near: &Near<'_>, p: V3, tangent: V3) -> bool {
    ring_near(near, p, tangent, LOOSE, Check::Full).smooth
}

#[cfg(test)]
fn hoop(body: &arc_solid::Body, (p, r): (V3, f64), tangent: V3, bend: f64) -> Ring {
    let near = body.near(p, 2.0 * r);
    hoop_near(&near, (p, r), tangent, bend, Check::Full)
}

#[cfg(test)]
#[path = "ring.test.rs"]
mod tests;
