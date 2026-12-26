use std::f64::consts::TAU;

use super::Shape;
use crate::outline::RingKind;
use crate::vector::V3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Analytic {
    Box {
        length: f64,
        y0: f64,
        y1: f64,
        z0: f64,
        z1: f64,
    },
    Cylinder {
        length: f64,
        cy: f64,
        cz: f64,
        r2: f64,
    },
    TurnTube {
        x0: f64,
        x1: f64,
        r0_sq: f64,
        r1_sq: f64,
    },
}

fn slab_open(o: f64, d: f64, lo: f64, hi: f64) -> Option<(f64, f64)> {
    if d.abs() < 1e-12 {
        return (o > lo && o < hi).then_some((f64::NEG_INFINITY, f64::INFINITY));
    }
    let inv = 1.0 / d;
    let t0 = (lo - o) * inv;
    let t1 = (hi - o) * inv;
    Some((t0.min(t1), t0.max(t1)))
}

fn slab_half(o: f64, d: f64, lo: f64, hi: f64) -> Option<(f64, f64)> {
    if d.abs() < 1e-12 {
        return (o >= lo && o < hi).then_some((f64::NEG_INFINITY, f64::INFINITY));
    }
    let inv = 1.0 / d;
    let t0 = (lo - o) * inv;
    let t1 = (hi - o) * inv;
    Some((t0.min(t1), t0.max(t1)))
}

fn circle_slab(dy: f64, dz: f64, wy: f64, wz: f64, r2: f64) -> Option<(f64, f64)> {
    let a = wy.mul_add(wy, wz * wz);
    let c = dy.mul_add(dy, dz * dz) - r2;
    if a < 1e-24 {
        return (c < 0.0).then_some((f64::NEG_INFINITY, f64::INFINITY));
    }
    let half_b = dy.mul_add(wy, dz * wz);
    let disc = half_b.mul_add(half_b, -(a * c));
    if disc <= 0.0 {
        return None;
    }
    let sq = disc.sqrt();
    let inv = 1.0 / a;
    Some(((-half_b - sq) * inv, (-half_b + sq) * inv))
}

impl Analytic {
    pub(crate) fn detect(shape: &Shape, kind: RingKind) -> Option<Self> {
        match (shape, kind) {
            (Shape::Extrude { length, .. }, RingKind::Rect { x0, x1, y0, y1 }) => Some(Self::Box {
                length: *length,
                y0: x0,
                y1: x1,
                z0: y0,
                z1: y1,
            }),
            (Shape::Extrude { length, .. }, RingKind::Circle { cx, cy, r2, .. }) => {
                Some(Self::Cylinder {
                    length: *length,
                    cy: cx,
                    cz: cy,
                    r2,
                })
            }
            (Shape::Turn { sweep, .. }, RingKind::Rect { x0, x1, y0, y1 })
                if *sweep >= TAU && y0 >= 0.0 && y1 > y0 =>
            {
                Some(Self::TurnTube {
                    x0,
                    x1,
                    r0_sq: y0 * y0,
                    r1_sq: y1 * y1,
                })
            }
            _ => None,
        }
    }

    pub(crate) fn contains(self, p: V3) -> bool {
        match self {
            Self::Box {
                length,
                y0,
                y1,
                z0,
                z1,
            } => p.x > 0.0 && p.x < length && p.y >= y0 && p.y < y1 && p.z >= z0 && p.z < z1,
            Self::Cylinder { length, cy, cz, r2 } => {
                if !(p.x > 0.0 && p.x < length) {
                    return false;
                }
                let dy = p.y - cy;
                let dz = p.z - cz;
                dy.mul_add(dy, dz * dz) < r2
            }
            Self::TurnTube {
                x0,
                x1,
                r0_sq,
                r1_sq,
            } => {
                if !(p.x >= x0 && p.x < x1) {
                    return false;
                }
                let r2 = p.y.mul_add(p.y, p.z * p.z);
                r2 >= r0_sq && r2 < r1_sq
            }
        }
    }

    pub(crate) fn contains_batch4(self, lx: [f64; 4], ly: [f64; 4], lz: [f64; 4]) -> [bool; 4] {
        match self {
            Self::Box {
                length,
                y0,
                y1,
                z0,
                z1,
            } => [
                (lx[0] > 0.0)
                    & (lx[0] < length)
                    & (ly[0] >= y0)
                    & (ly[0] < y1)
                    & (lz[0] >= z0)
                    & (lz[0] < z1),
                (lx[1] > 0.0)
                    & (lx[1] < length)
                    & (ly[1] >= y0)
                    & (ly[1] < y1)
                    & (lz[1] >= z0)
                    & (lz[1] < z1),
                (lx[2] > 0.0)
                    & (lx[2] < length)
                    & (ly[2] >= y0)
                    & (ly[2] < y1)
                    & (lz[2] >= z0)
                    & (lz[2] < z1),
                (lx[3] > 0.0)
                    & (lx[3] < length)
                    & (ly[3] >= y0)
                    & (ly[3] < y1)
                    & (lz[3] >= z0)
                    & (lz[3] < z1),
            ],
            Self::Cylinder { length, cy, cz, r2 } => {
                let dy = [ly[0] - cy, ly[1] - cy, ly[2] - cy, ly[3] - cy];
                let dz = [lz[0] - cz, lz[1] - cz, lz[2] - cz, lz[3] - cz];
                let d2 = [
                    dy[0].mul_add(dy[0], dz[0] * dz[0]),
                    dy[1].mul_add(dy[1], dz[1] * dz[1]),
                    dy[2].mul_add(dy[2], dz[2] * dz[2]),
                    dy[3].mul_add(dy[3], dz[3] * dz[3]),
                ];
                [
                    (lx[0] > 0.0) & (lx[0] < length) & (d2[0] < r2),
                    (lx[1] > 0.0) & (lx[1] < length) & (d2[1] < r2),
                    (lx[2] > 0.0) & (lx[2] < length) & (d2[2] < r2),
                    (lx[3] > 0.0) & (lx[3] < length) & (d2[3] < r2),
                ]
            }
            Self::TurnTube {
                x0,
                x1,
                r0_sq,
                r1_sq,
            } => {
                let r2 = [
                    ly[0].mul_add(ly[0], lz[0] * lz[0]),
                    ly[1].mul_add(ly[1], lz[1] * lz[1]),
                    ly[2].mul_add(ly[2], lz[2] * lz[2]),
                    ly[3].mul_add(ly[3], lz[3] * lz[3]),
                ];
                [
                    (lx[0] >= x0) & (lx[0] < x1) & (r2[0] >= r0_sq) & (r2[0] < r1_sq),
                    (lx[1] >= x0) & (lx[1] < x1) & (r2[1] >= r0_sq) & (r2[1] < r1_sq),
                    (lx[2] >= x0) & (lx[2] < x1) & (r2[2] >= r0_sq) & (r2[2] < r1_sq),
                    (lx[3] >= x0) & (lx[3] < x1) & (r2[3] >= r0_sq) & (r2[3] < r1_sq),
                ]
            }
        }
    }

    pub(crate) fn spans_pair(self, from: V3, way: V3) -> ([(f64, f64); 2], usize) {
        let mut arr = [(0.0, 0.0); 2];
        let mut n = 0_usize;
        match self {
            Self::Box {
                length,
                y0,
                y1,
                z0,
                z1,
            } => {
                let (Some((tx0, tx1)), Some((ty0, ty1)), Some((tz0, tz1))) = (
                    slab_open(from.x, way.x, 0.0, length),
                    slab_half(from.y, way.y, y0, y1),
                    slab_half(from.z, way.z, z0, z1),
                ) else {
                    return (arr, 0);
                };
                let lo = tx0.max(ty0).max(tz0);
                let hi = tx1.min(ty1).min(tz1);
                if hi - lo >= 1e-10 {
                    arr[0] = (lo, hi);
                    n = 1;
                }
            }
            Self::Cylinder { length, cy, cz, r2 } => {
                let Some((tx0, tx1)) = slab_open(from.x, way.x, 0.0, length) else {
                    return (arr, 0);
                };
                let Some((tc0, tc1)) = circle_slab(from.y - cy, from.z - cz, way.y, way.z, r2)
                else {
                    return (arr, 0);
                };
                let lo = tx0.max(tc0);
                let hi = tx1.min(tc1);
                if hi - lo >= 1e-10 {
                    arr[0] = (lo, hi);
                    n = 1;
                }
            }
            Self::TurnTube {
                x0,
                x1,
                r0_sq,
                r1_sq,
            } => {
                let Some((tx0, tx1)) = slab_half(from.x, way.x, x0, x1) else {
                    return (arr, 0);
                };
                let Some((to0, to1)) = circle_slab(from.y, from.z, way.y, way.z, r1_sq) else {
                    return (arr, 0);
                };
                let lo = tx0.max(to0);
                let hi = tx1.min(to1);
                if hi - lo < 1e-10 {
                    return (arr, 0);
                }
                if r0_sq <= 0.0 {
                    arr[0] = (lo, hi);
                    return (arr, 1);
                }
                let Some((ti0, ti1)) = circle_slab(from.y, from.z, way.y, way.z, r0_sq) else {
                    arr[0] = (lo, hi);
                    return (arr, 1);
                };
                let cut_lo = ti0.max(lo);
                let cut_hi = ti1.min(hi);
                if cut_hi <= cut_lo {
                    arr[0] = (lo, hi);
                    return (arr, 1);
                }
                if cut_lo - lo >= 1e-10 {
                    if let Some(slot) = arr.get_mut(n) {
                        *slot = (lo, cut_lo);
                    }
                    n += 1;
                }
                if hi - cut_hi >= 1e-10 {
                    if let Some(slot) = arr.get_mut(n) {
                        *slot = (cut_hi, hi);
                    }
                    n += 1;
                }
            }
        }
        (arr, n)
    }

    pub(crate) fn spans_into(self, from: V3, way: V3, out: &mut Vec<(f64, f64)>) {
        let (arr, n) = self.spans_pair(from, way);
        if n > 0 {
            out.push(arr[0]);
            if n > 1 {
                out.push(arr[1]);
            }
        }
    }
}

const DEEP: f64 = 1e-5;

#[inline]
fn span_deep(a: f64, b: f64) -> bool {
    b - a.max(0.0) > DEEP
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OrthoSlab {
    lo: f64,
    hi: f64,
    inv: f64,
    parallel: bool,
    open_lo: bool,
}

impl OrthoSlab {
    fn open(d: f64, lo: f64, hi: f64) -> Self {
        let parallel = d.abs() < 1e-12;
        Self {
            lo,
            hi,
            inv: if parallel { 0.0 } else { 1.0 / d },
            parallel,
            open_lo: true,
        }
    }

    fn half(d: f64, lo: f64, hi: f64) -> Self {
        let parallel = d.abs() < 1e-12;
        Self {
            lo,
            hi,
            inv: if parallel { 0.0 } else { 1.0 / d },
            parallel,
            open_lo: false,
        }
    }

    #[inline]
    fn hit(self, o: f64) -> Option<(f64, f64)> {
        if self.parallel {
            let inside = if self.open_lo {
                o > self.lo && o < self.hi
            } else {
                o >= self.lo && o < self.hi
            };
            return inside.then_some((f64::NEG_INFINITY, f64::INFINITY));
        }
        let t0 = (self.lo - o) * self.inv;
        let t1 = (self.hi - o) * self.inv;
        Some((t0.min(t1), t0.max(t1)))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OrthoCircle {
    wy: f64,
    wz: f64,
    a: f64,
    inv_a: f64,
    parallel: bool,
}

impl OrthoCircle {
    fn new(wy: f64, wz: f64) -> Self {
        let a = wy.mul_add(wy, wz * wz);
        let parallel = a < 1e-24;
        Self {
            wy,
            wz,
            a,
            inv_a: if parallel { 0.0 } else { 1.0 / a },
            parallel,
        }
    }

    #[inline]
    fn hit(self, dy: f64, dz: f64, r2: f64) -> Option<(f64, f64)> {
        let c = dy.mul_add(dy, dz * dz) - r2;
        if self.parallel {
            return (c < 0.0).then_some((f64::NEG_INFINITY, f64::INFINITY));
        }
        let half_b = dy.mul_add(self.wy, dz * self.wz);
        let disc = half_b.mul_add(half_b, -(self.a * c));
        if disc <= 0.0 {
            return None;
        }
        let sq = disc.sqrt();
        Some(((-half_b - sq) * self.inv_a, (-half_b + sq) * self.inv_a))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum OrthoAnalytic {
    Box {
        sx: OrthoSlab,
        sy: OrthoSlab,
        sz: OrthoSlab,
    },
    Cylinder {
        sx: OrthoSlab,
        cy: f64,
        cz: f64,
        r2: f64,
        circle: OrthoCircle,
    },
    TurnTube {
        sx: OrthoSlab,
        r0_sq: f64,
        r1_sq: f64,
        circle: OrthoCircle,
    },
}

impl OrthoAnalytic {
    pub(crate) fn prepare(analytic: Analytic, way: V3) -> Self {
        match analytic {
            Analytic::Box {
                length,
                y0,
                y1,
                z0,
                z1,
            } => Self::Box {
                sx: OrthoSlab::open(way.x, 0.0, length),
                sy: OrthoSlab::half(way.y, y0, y1),
                sz: OrthoSlab::half(way.z, z0, z1),
            },
            Analytic::Cylinder { length, cy, cz, r2 } => Self::Cylinder {
                sx: OrthoSlab::open(way.x, 0.0, length),
                cy,
                cz,
                r2,
                circle: OrthoCircle::new(way.y, way.z),
            },
            Analytic::TurnTube {
                x0,
                x1,
                r0_sq,
                r1_sq,
            } => Self::TurnTube {
                sx: OrthoSlab::half(way.x, x0, x1),
                r0_sq,
                r1_sq,
                circle: OrthoCircle::new(way.y, way.z),
            },
        }
    }

    #[inline]
    pub(crate) fn spans_pair(self, from: V3) -> ([(f64, f64); 2], usize) {
        let mut arr = [(0.0, 0.0); 2];
        let mut n = 0_usize;
        match self {
            Self::Box { sx, sy, sz } => {
                let (Some((tx0, tx1)), Some((ty0, ty1)), Some((tz0, tz1))) =
                    (sx.hit(from.x), sy.hit(from.y), sz.hit(from.z))
                else {
                    return (arr, 0);
                };
                let lo = tx0.max(ty0).max(tz0);
                let hi = tx1.min(ty1).min(tz1);
                if hi - lo >= 1e-10 {
                    arr[0] = (lo, hi);
                    n = 1;
                }
            }
            Self::Cylinder {
                sx,
                cy,
                cz,
                r2,
                circle,
            } => {
                let Some((tx0, tx1)) = sx.hit(from.x) else {
                    return (arr, 0);
                };
                let Some((tc0, tc1)) = circle.hit(from.y - cy, from.z - cz, r2) else {
                    return (arr, 0);
                };
                let lo = tx0.max(tc0);
                let hi = tx1.min(tc1);
                if hi - lo >= 1e-10 {
                    arr[0] = (lo, hi);
                    n = 1;
                }
            }
            Self::TurnTube {
                sx,
                r0_sq,
                r1_sq,
                circle,
            } => {
                let Some((tx0, tx1)) = sx.hit(from.x) else {
                    return (arr, 0);
                };
                let Some((to0, to1)) = circle.hit(from.y, from.z, r1_sq) else {
                    return (arr, 0);
                };
                let lo = tx0.max(to0);
                let hi = tx1.min(to1);
                if hi - lo < 1e-10 {
                    return (arr, 0);
                }
                if r0_sq <= 0.0 {
                    arr[0] = (lo, hi);
                    return (arr, 1);
                }
                let Some((ti0, ti1)) = circle.hit(from.y, from.z, r0_sq) else {
                    arr[0] = (lo, hi);
                    return (arr, 1);
                };
                let cut_lo = ti0.max(lo);
                let cut_hi = ti1.min(hi);
                if cut_hi <= cut_lo {
                    arr[0] = (lo, hi);
                    return (arr, 1);
                }
                if cut_lo - lo >= 1e-10 {
                    if let Some(slot) = arr.get_mut(n) {
                        *slot = (lo, cut_lo);
                    }
                    n += 1;
                }
                if hi - cut_hi >= 1e-10 {
                    if let Some(slot) = arr.get_mut(n) {
                        *slot = (cut_hi, hi);
                    }
                    n += 1;
                }
            }
        }
        (arr, n)
    }

    #[inline]
    pub(crate) fn spans_pair_rev(self, from: V3) -> ([(f64, f64); 2], usize) {
        let (arr, n) = self.spans_pair(from);
        match n {
            0 => (arr, 0),
            1 => ([(-arr[0].1, -arr[0].0), (0.0, 0.0)], 1),
            _ => ([(-arr[1].1, -arr[1].0), (-arr[0].1, -arr[0].0)], 2),
        }
    }

    #[inline]
    pub(crate) fn blocks_batch4(self, pts: [V3; 4]) -> [bool; 4] {
        match self {
            Self::Box { sx, sy, sz } if !sx.parallel && !sy.parallel && !sz.parallel => {
                let mut out = [false; 4];
                for (slot, p) in out.iter_mut().zip(pts) {
                    let tx0 = (sx.lo - p.x) * sx.inv;
                    let tx1 = (sx.hi - p.x) * sx.inv;
                    let ty0 = (sy.lo - p.y) * sy.inv;
                    let ty1 = (sy.hi - p.y) * sy.inv;
                    let tz0 = (sz.lo - p.z) * sz.inv;
                    let tz1 = (sz.hi - p.z) * sz.inv;
                    let lo = tx0.min(tx1).max(ty0.min(ty1)).max(tz0.min(tz1));
                    let hi = tx0.max(tx1).min(ty0.max(ty1)).min(tz0.max(tz1));
                    *slot = (hi - lo >= 1e-10) & span_deep(lo, hi);
                }
                out
            }
            Self::Cylinder {
                sx,
                cy,
                cz,
                r2,
                circle,
            } if !sx.parallel && !circle.parallel => {
                let mut out = [false; 4];
                for (slot, p) in out.iter_mut().zip(pts) {
                    let tx0 = (sx.lo - p.x) * sx.inv;
                    let tx1 = (sx.hi - p.x) * sx.inv;
                    let dy = p.y - cy;
                    let dz = p.z - cz;
                    let c = dy.mul_add(dy, dz * dz) - r2;
                    let half_b = dy.mul_add(circle.wy, dz * circle.wz);
                    let disc = half_b.mul_add(half_b, -(circle.a * c));
                    let sq = disc.max(0.0).sqrt();
                    let tc0 = (-half_b - sq) * circle.inv_a;
                    let tc1 = (-half_b + sq) * circle.inv_a;
                    let lo = tx0.min(tx1).max(tc0);
                    let hi = tx0.max(tx1).min(tc1);
                    *slot = (disc > 0.0) & (hi - lo >= 1e-10) & span_deep(lo, hi);
                }
                out
            }
            _ => pts.map(|p| {
                let (arr, n) = self.spans_pair(p);
                arr.iter().take(n).any(|&(a, b)| span_deep(a, b))
            }),
        }
    }
}

#[cfg(test)]
#[path = "fast.test.rs"]
mod tests;
