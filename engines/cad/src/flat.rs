use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::norm::{THICK, THIN};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}

impl P2 {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn to(self, other: Self) -> f64 {
        let dx = other.x - self.x;
        let dy = other.y - self.y;
        dx.mul_add(dx, dy * dy).sqrt()
    }

    #[must_use]
    pub fn mix(self, other: Self, t: f64) -> Self {
        Self::new(
            (other.x - self.x).mul_add(t, self.x),
            (other.y - self.y).mul_add(t, self.y),
        )
    }

    #[must_use]
    pub fn polar(self, r: f64, angle: f64) -> Self {
        Self::new(
            r.mul_add(angle.cos(), self.x),
            r.mul_add(angle.sin(), self.y),
        )
    }

    #[must_use]
    pub fn shift(self, x: f64, y: f64) -> Self {
        Self::new(self.x + x, self.y + y)
    }

    #[must_use]
    pub fn way(self, other: Self) -> Self {
        let size = self.to(other).max(1e-12);
        Self::new((other.x - self.x) / size, (other.y - self.y) / size)
    }

    #[must_use]
    pub fn along(self, way: Self, by: f64) -> Self {
        Self::new(way.x.mul_add(by, self.x), way.y.mul_add(by, self.y))
    }

    #[must_use]
    pub fn dot(self, other: Self) -> f64 {
        self.x.mul_add(other.x, self.y * other.y)
    }

    #[must_use]
    pub fn left(self) -> Self {
        Self::new(-self.y, self.x)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ink {
    Outline,
    Hidden,
    Center,
    Dim,
    Hatch,
    Text,
    Frame,
    Thin,
    Cut,
    Phantom,
}

impl Ink {
    pub const ALL: [Self; 7] = [
        Self::Outline,
        Self::Hidden,
        Self::Center,
        Self::Dim,
        Self::Hatch,
        Self::Text,
        Self::Frame,
    ];

    pub const RARE: [Self; 3] = [Self::Thin, Self::Cut, Self::Phantom];

    #[must_use]
    pub const fn layer(self) -> &'static str {
        match self {
            Self::Outline => "OUTLINE",
            Self::Hidden => "HIDDEN",
            Self::Center => "CENTER",
            Self::Dim => "DIM",
            Self::Hatch => "HATCH",
            Self::Text => "TEXT",
            Self::Frame => "FRAME",
            Self::Thin => "THIN",
            Self::Cut => "CUT",
            Self::Phantom => "PHANTOM",
        }
    }

    #[must_use]
    pub const fn weight(self) -> f64 {
        match self {
            Self::Outline | Self::Frame | Self::Cut => THICK,
            _ => THIN,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Path2 {
    Line(P2, P2),
    Arc {
        center: P2,
        radius: f64,
        from: f64,
        sweep: f64,
    },
    Ellipse {
        center: P2,
        major: P2,
        ratio: f64,
        from: f64,
        sweep: f64,
    },
    Bend(Vec<(P2, f64)>),
    Poly(Vec<P2>),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub ink: Ink,
    pub path: Path2,
}

#[must_use]
pub(crate) fn bow(a: P2, b: P2, bulge: f64) -> Path2 {
    if !bulge.is_finite() || bulge.abs() < 1e-12 {
        return Path2::Line(a, b);
    }
    let sweep = 4.0 * bulge.atan();
    let reach = a.to(b) * bulge.mul_add(-bulge, 1.0) / (4.0 * bulge);
    let center = a.mix(b, 0.5).along(a.way(b).left(), reach);
    Path2::Arc {
        center,
        radius: center.to(a),
        from: (a.y - center.y).atan2(a.x - center.x),
        sweep,
    }
}

pub(crate) fn bows(points: &[(P2, f64)]) -> impl Iterator<Item = Path2> {
    points.windows(2).filter_map(|pair| match *pair {
        [(a, bulge), (b, _)] => Some(bow(a, b, bulge)),
        _ => None,
    })
}

pub(crate) fn sampled(ring: &[(P2, f64)], steps: u32) -> Vec<P2> {
    let mut closed = ring.to_vec();
    closed.extend(ring.first().copied());
    bows(&closed)
        .flat_map(|bow| {
            let count = if matches!(bow, Path2::Line(..)) {
                1
            } else {
                steps
            };
            (0..count).map(move |index| bow.at(f64::from(index) / f64::from(count)))
        })
        .collect()
}

fn walk(points: &[(P2, f64)], t: f64) -> Option<P2> {
    let whole: f64 = bows(points).map(|piece| piece.length()).sum();
    let mut left = t.clamp(0.0, 1.0) * whole;
    let mut last = None;
    for piece in bows(points) {
        let size = piece.length();
        if left <= size {
            return Some(piece.at(left / size.max(1e-12)));
        }
        left -= size;
        last = Some(piece);
    }
    last.map(|piece| piece.at(1.0))
}

impl Path2 {
    #[must_use]
    pub fn at(&self, t: f64) -> P2 {
        match self {
            Self::Line(a, b) => a.mix(*b, t),
            Self::Arc {
                center,
                radius,
                from,
                sweep,
            } => center.polar(*radius, sweep.mul_add(t, *from)),
            Self::Ellipse {
                center,
                major,
                ratio,
                from,
                sweep,
            } => {
                let (sin, cos) = sweep.mul_add(t, *from).sin_cos();
                center.along(*major, cos).along(major.left(), ratio * sin)
            }
            Self::Bend(points) => walk(points, t).unwrap_or_default(),
            Self::Poly(points) => {
                let total: f64 = points
                    .windows(2)
                    .map(|pair| match pair {
                        [a, b] => a.to(*b),
                        _ => 0.0,
                    })
                    .sum();
                let mut left = t.clamp(0.0, 1.0) * total;
                for pair in points.windows(2) {
                    let [a, b] = *pair else { continue };
                    let size = a.to(b);
                    if left <= size {
                        return a.mix(b, left / size.max(1e-12));
                    }
                    left -= size;
                }
                points.last().copied().unwrap_or_default()
            }
        }
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        match self {
            Self::Line(a, b) => a.to(*b),
            Self::Arc { radius, sweep, .. } => radius * sweep.abs(),
            Self::Ellipse { .. } => {
                let steps = 64_u32;
                let place = |step: u32| self.at(f64::from(step) / f64::from(steps));
                (0..steps).map(|step| place(step).to(place(step + 1))).sum()
            }
            Self::Bend(points) => bows(points).map(|piece| piece.length()).sum(),
            Self::Poly(points) => points
                .windows(2)
                .map(|pair| match pair {
                    [a, b] => a.to(*b),
                    _ => 0.0,
                })
                .sum(),
        }
    }

    #[must_use]
    pub fn closed(&self) -> bool {
        match self {
            Self::Line(..) => false,
            Self::Arc { sweep, .. } | Self::Ellipse { sweep, .. } => {
                sweep.is_finite() && sweep.abs() > TAU - 1e-6
            }
            Self::Bend(points) => points.len() > 2 && self.at(0.0).to(self.at(1.0)) < 1e-9,
            Self::Poly(points) => points.len() > 3 && self.at(0.0).to(self.at(1.0)) < 1e-3,
        }
    }

    #[must_use]
    pub fn moved(&self, scale: f64, turn: f64, by: P2) -> Self {
        let (sin, cos) = turn.sin_cos();
        let go = |p: P2| {
            P2::new(
                scale.mul_add(p.x.mul_add(cos, -(p.y * sin)), by.x),
                scale.mul_add(p.x.mul_add(sin, p.y * cos), by.y),
            )
        };
        match self {
            Self::Line(a, b) => Self::Line(go(*a), go(*b)),
            Self::Arc {
                center,
                radius,
                from,
                sweep,
            } => Self::Arc {
                center: go(*center),
                radius: radius * scale,
                from: from + turn,
                sweep: *sweep,
            },
            Self::Ellipse {
                center,
                major,
                ratio,
                from,
                sweep,
            } => {
                let (tip, middle) = (go(*major), go(P2::default()));
                Self::Ellipse {
                    center: go(*center),
                    major: P2::new(tip.x - middle.x, tip.y - middle.y),
                    ratio: *ratio,
                    from: *from,
                    sweep: *sweep,
                }
            }
            Self::Bend(points) => {
                Self::Bend(points.iter().map(|(p, bulge)| (go(*p), *bulge)).collect())
            }
            Self::Poly(points) => Self::Poly(points.iter().map(|p| go(*p)).collect()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Box2 {
    pub low: P2,
    pub high: P2,
}

impl Box2 {
    #[must_use]
    pub(crate) fn around(points: impl IntoIterator<Item = P2>) -> Option<Self> {
        points.into_iter().fold(None, |found: Option<Self>, p| {
            Some(found.map_or(Self { low: p, high: p }, |b| Self {
                low: P2::new(b.low.x.min(p.x), b.low.y.min(p.y)),
                high: P2::new(b.high.x.max(p.x), b.high.y.max(p.y)),
            }))
        })
    }

    #[must_use]
    pub(crate) fn padded(self, pad: f64) -> Self {
        Self {
            low: P2::new(self.low.x - pad, self.low.y - pad),
            high: P2::new(self.high.x + pad, self.high.y + pad),
        }
    }

    #[must_use]
    pub(crate) fn spanned(a: P2, b: P2) -> Self {
        Self {
            low: P2::new(a.x.min(b.x), a.y.min(b.y)),
            high: P2::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    #[must_use]
    pub(crate) fn segment(a: P2, b: P2) -> Self {
        if !(a.x.is_finite() && a.y.is_finite() && b.x.is_finite() && b.y.is_finite()) {
            return Self {
                low: P2::new(f64::NAN, f64::NAN),
                high: P2::new(f64::NAN, f64::NAN),
            };
        }
        Self::spanned(a, b)
    }

    #[must_use]
    pub(crate) fn joined(self, other: Self) -> Self {
        Self::around([self.low, self.high, other.low, other.high]).unwrap_or(self)
    }

    #[must_use]
    pub(crate) fn meets(self, other: Self) -> bool {
        self.low.x < other.high.x
            && other.low.x < self.high.x
            && self.low.y < other.high.y
            && other.low.y < self.high.y
    }

    #[must_use]
    pub(crate) fn holds(self, p: P2) -> bool {
        (self.low.x..=self.high.x).contains(&p.x) && (self.low.y..=self.high.y).contains(&p.y)
    }
}

impl Ink {
    pub(crate) const fn rank(self) -> u8 {
        match self {
            Ink::Frame => 6,
            Ink::Outline => 5,
            Ink::Hidden => 4,
            Ink::Thin | Ink::Cut | Ink::Phantom => 3,
            Ink::Dim => 2,
            Ink::Text | Ink::Hatch => 1,
            Ink::Center => 0,
        }
    }
}

const QUANT: f64 = 1e7;
const CELL_CLAMP_LOW: f64 = -1_073_741_824.0;
const CELL_CLAMP_HIGH: f64 = 1_073_741_824.0;

pub(crate) fn line_coord(value: f64) -> Option<u64> {
    let rounded = (value * QUANT).round();
    if !rounded.is_finite() {
        return None;
    }
    let norm = if rounded == 0.0 { 0.0 } else { rounded };
    let bits = norm.to_bits();
    Some(if (bits >> 63) != 0 {
        !bits
    } else {
        bits ^ (1_u64 << 63)
    })
}

pub(crate) fn wide_cell(value: f64, inv_size: f64) -> Option<i32> {
    if !value.is_finite() {
        return None;
    }
    let scaled = (value * inv_size).floor();
    if !scaled.is_finite() {
        return None;
    }
    let bits = scaled.clamp(CELL_CLAMP_LOW, CELL_CLAMP_HIGH).to_bits();
    let neg = (bits >> 63) != 0;
    let exp_bits = (bits >> 52) & 0x7ff;
    if exp_bits < 1023 {
        return Some(0);
    }
    let exp = u32::try_from(exp_bits).ok()?;
    let shift = 1075_u32;
    if exp > shift {
        return None;
    }
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let mag = i32::try_from(mant >> (shift - exp)).ok()?;
    Some(if neg { -mag } else { mag })
}

pub(crate) fn cell_coord(value: f64, size: f64) -> Option<i64> {
    if !value.is_finite() || !size.is_finite() || size <= 0.0 {
        return None;
    }
    let scaled = (value / size).floor();
    if !scaled.is_finite() {
        return None;
    }
    let bits = scaled.clamp(-1e12, 1e12).to_bits();
    let neg = (bits >> 63) != 0;
    let exp_bits = (bits >> 52) & 0x7ff;
    if exp_bits < 1023 {
        return Some(0);
    }
    let exp = u32::try_from(exp_bits).ok()?;
    let shift = 1075_u32.checked_sub(exp)?;
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let mag = i64::try_from(mant >> shift).ok()?;
    Some(if neg { -mag } else { mag })
}

#[must_use]
pub(crate) fn bounds(strokes: &[Stroke]) -> Option<Box2> {
    Box2::around(strokes.iter().flat_map(|stroke| {
        let steps = match stroke.path {
            Path2::Line(..) => 1,
            _ => 32,
        };
        (0..=steps).map(move |step| stroke.path.at(f64::from(step) / f64::from(steps)))
    }))
}
