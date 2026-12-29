use crate::solid::shade::cell;
use crate::solid::vector::{Box3, Pose, V3};

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line {
        a: V3,
        b: V3,
    },
    Arc {
        center: V3,
        u: V3,
        v: V3,
        sweep: f64,
    },
    Trace(Vec<V3>),
}

fn count(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::MAX, f64::from)
}

fn round(before: Option<V3>, (a, b): (V3, V3), after: Option<V3>, t: f64) -> V3 {
    let chord = b - a;
    let calm = |p: V3| p.unit().dot(chord.unit()) > 0.95;
    let (Some(p), Some(q)) = (before, after) else {
        let bend = match (before, after) {
            (Some(p), None) if calm(a - p) => (a - p) - chord,
            (None, Some(q)) if calm(q - b) => chord - (q - b),
            _ => return a.mix(b, t),
        };
        return a.mix(b, t) + bend * (0.5 * t * (1.0 - t));
    };
    if !calm(a - p) || !calm(q - b) {
        return a.mix(b, t);
    }
    let (start, end) = ((b - p) * 0.5, (q - a) * 0.5);
    let left = 1.0 - t;
    a.mix(b, t) + ((start - chord) * left - (end - chord) * t) * (t * left)
}

impl Curve {
    #[must_use]
    pub fn bounds(&self) -> Option<Box3> {
        match self {
            Self::Line { a, b } => Box3::around([*a, *b]),
            Self::Arc { center, u, v, .. } => {
                let e = V3::new(u.x.hypot(v.x), u.y.hypot(v.y), u.z.hypot(v.z));
                Some(Box3 {
                    low: *center - e,
                    high: *center + e,
                })
            }
            Self::Trace(points) => {
                let mut area = Box3::around(points.iter().copied())?;
                let mut max_step = 0.0_f64;
                for pair in points.windows(2) {
                    if let [a, b] = *pair {
                        max_step = max_step.max((b - a).size());
                    }
                }
                let pad = max_step * 0.5 + 1e-3;
                let grow = V3::new(pad, pad, pad);
                area.low = area.low - grow;
                area.high = area.high + grow;
                Some(area)
            }
        }
    }

    #[must_use]
    pub fn stops(&self, from: f64, to: f64) -> Vec<f64> {
        let steps = match self {
            Self::Trace(points) => points.len().saturating_sub(1),
            _ => 64,
        };
        let whole = matches!(self, Self::Trace(_));
        let mut out = vec![from];
        for step in 0..=steps {
            let t = count(step) / count(steps.max(1));
            let t = if whole {
                t
            } else {
                (to - from).mul_add(t, from)
            };
            if t > from + 1e-9 && t < to - 1e-9 {
                out.push(t);
            }
        }
        out.push(to);
        out
    }

    #[must_use]
    pub fn at(&self, t: f64) -> V3 {
        match self {
            Self::Line { a, b } => a.mix(*b, t),
            Self::Arc {
                center,
                u,
                v,
                sweep,
            } => {
                let (sin, cos) = (sweep * t).sin_cos();
                *center + *u * cos + *v * sin
            }
            Self::Trace(points) => {
                let last = points.len().saturating_sub(1);
                let at = t.clamp(0.0, 1.0) * count(last);
                let index = cell((at - 1.0).ceil(), last);
                if let Some([a, b]) = points.get(index..index + 2) {
                    let before = index.checked_sub(1).and_then(|index| points.get(index));
                    let after = points.get(index + 2);
                    return round(before.copied(), (*a, *b), after.copied(), at - count(index));
                }
                points.last().copied().unwrap_or_default()
            }
        }
    }

    #[must_use]
    pub fn exact(&self, t: f64) -> f64 {
        match self {
            Self::Trace(points) if points.len() > 1 => {
                let steps = count(points.len() - 1);
                (t * steps).round() / steps
            }
            _ => t,
        }
    }

    #[must_use]
    pub fn tangent(&self, t: f64) -> V3 {
        match self {
            Self::Line { a, b } => (*b - *a).unit(),
            Self::Arc { u, v, sweep, .. } => {
                let (sin, cos) = (sweep * t).sin_cos();
                (*v * cos - *u * sin).unit()
            }
            Self::Trace(points) => {
                let step = 0.25 / count(points.len().max(2));
                (self.at(t + step) - self.at(t - step)).unit()
            }
        }
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        match self {
            Self::Line { a, b } => (*b - *a).size(),
            Self::Arc { u, sweep, .. } => u.size() * sweep.abs(),
            Self::Trace(points) => points
                .windows(2)
                .map(|pair| match pair {
                    [a, b] => (*b - *a).size(),
                    _ => 0.0,
                })
                .sum(),
        }
    }

    #[must_use]
    pub fn moved(&self, pose: &Pose) -> Self {
        match self {
            Self::Line { a, b } => Self::Line {
                a: pose.apply(*a),
                b: pose.apply(*b),
            },
            Self::Arc {
                center,
                u,
                v,
                sweep,
            } => Self::Arc {
                center: pose.apply(*center),
                u: pose.turn(*u),
                v: pose.turn(*v),
                sweep: *sweep,
            },
            Self::Trace(points) => Self::Trace(points.iter().map(|p| pose.apply(*p)).collect()),
        }
    }
}
