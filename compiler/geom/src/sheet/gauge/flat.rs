use std::ops::{Add, Mul, Sub};

use super::super::{Lettering, Mark, Run};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct At {
    pub(crate) x: f64,
    pub(crate) y: f64,
}

impl At {
    pub(crate) const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub(crate) const fn of([x, y]: [f64; 2]) -> Self {
        Self { x, y }
    }

    pub(crate) const fn pair(self) -> [f64; 2] {
        [self.x, self.y]
    }

    pub(crate) fn turned(degrees: f64) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Self { x: cos, y: sin }
    }

    pub(crate) fn dot(self, other: Self) -> f64 {
        self.x.mul_add(other.x, self.y * other.y)
    }

    pub(crate) const fn left(self) -> Self {
        Self {
            x: -self.y,
            y: self.x,
        }
    }

    pub(crate) fn long(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub(crate) fn degrees(self) -> f64 {
        self.y.atan2(self.x).to_degrees()
    }
}

impl Add for At {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for At {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f64> for At {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

pub(super) fn near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

pub(super) fn half_turn(degrees: f64) -> f64 {
    let turn = (degrees + 180.0).rem_euclid(360.0) - 180.0;
    if turn > 90.0 + 1e-6 {
        turn - 180.0
    } else if turn <= -90.0 + 1e-6 {
        turn + 180.0
    } else {
        turn
    }
}

const PITCH: f64 = 5.0 / 3.0;
const WIDE: f64 = 0.72;

fn weight(text: &str) -> f64 {
    text.chars()
        .map(|letter| {
            if matches!(letter, '.' | ',' | ' ' | '\'' | ':' | ';' | '|') {
                0.5
            } else {
                1.0
            }
        })
        .sum()
}

pub(super) fn wide(text: &Lettering) -> f64 {
    let line = |runs: &Vec<Run>| -> f64 {
        runs.iter()
            .map(|run| match run {
                Run::Text { text, height } => weight(text) * height,
                Run::Stack {
                    upper,
                    lower,
                    height,
                    ..
                } => weight(upper).max(weight(lower)) * height,
            })
            .sum()
    };
    let most = match &text.runs {
        Some(lines) => lines.iter().map(line).fold(0.0, f64::max),
        None => text
            .text
            .split('\n')
            .map(|own| weight(own) * text.height)
            .fold(0.0, f64::max),
    };
    most * WIDE * text.factor.abs()
}

fn tall(text: &Lettering) -> f64 {
    let more = text.text.matches('\n').count();
    (0..more).fold(text.height, |sum, _| PITCH.mul_add(text.height, sum))
}

pub(super) fn centre(text: &Lettering) -> At {
    let anchor = text.anchor.unwrap_or(7).clamp(1, 9) - 1;
    let along = match anchor % 3 {
        0 => 0.5,
        1 => 0.0,
        _ => -0.5,
    };
    let up = match anchor / 3 {
        0 => -0.5,
        1 => 0.0,
        _ => 0.5,
    };
    let way = At::turned(text.rotation);
    At::of(text.at) + way * (along * wide(text)) + way.left() * (up * tall(text))
}

pub(super) fn spots(mark: &Mark) -> Vec<At> {
    let pairs = |flat: &[f64]| {
        flat.as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(At::of)
            .collect()
    };
    match mark {
        Mark::Line(ends) => pairs(ends),
        Mark::Poly { points, .. } | Mark::Solid(points) => pairs(points),
        Mark::Circle { centre, .. } | Mark::Arc { centre, .. } => vec![At::of(*centre)],
        Mark::Hatch(fill) => fill.loops.iter().flat_map(|ring| pairs(ring)).collect(),
        Mark::Point(at) => vec![At::of(*at)],
        Mark::Insert(placed) => vec![At::of(placed.at)],
        _ => Vec::new(),
    }
}
