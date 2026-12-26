use std::f64::consts::TAU;

use acadrust::types::{Matrix3, Matrix4, Transform, Vector3};
use arc_cad::{P2, Path2, Step, traced};

pub(super) const TINY: f64 = 1e-9;

#[derive(Clone, Copy, Debug)]
pub(super) struct Way(pub(super) [f64; 6]);

impl Way {
    pub(super) fn axes(go: &Transform, at: Vector3, x: Vector3, y: Vector3) -> Self {
        let (o, x, y) = (go.apply(at), go.apply(at + x), go.apply(at + y));
        Self([x.x - o.x, x.y - o.y, y.x - o.x, y.y - o.y, o.x, o.y])
    }

    pub(super) fn plane(go: &Transform, normal: Vector3, z: f64) -> Self {
        let go = lying(go, normal);
        Self::axes(
            &go,
            Vector3::new(0.0, 0.0, z),
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
        )
    }

    pub(super) fn at(&self, x: f64, y: f64) -> P2 {
        let [a, b, c, d, e, f] = self.0;
        P2::new(a.mul_add(x, c.mul_add(y, e)), b.mul_add(x, d.mul_add(y, f)))
    }

    pub(super) fn after(&self, own: [f64; 6]) -> Self {
        let [a, b, c, d, e, f] = own;
        let o = self.at(e, f);
        let (x, y) = (self.at(e + a, f + b), self.at(e + c, f + d));
        Self([x.x - o.x, x.y - o.y, y.x - o.x, y.y - o.y, o.x, o.y])
    }

    pub(super) fn turned(&self, x: f64, y: f64, turn: f64) -> Self {
        let (sin, cos) = turn.sin_cos();
        self.after([cos, sin, -sin, cos, x, y])
    }

    pub(super) fn scale(&self) -> f64 {
        let [a, b, c, d, ..] = self.0;
        a.mul_add(d, -(b * c)).abs().sqrt()
    }

    pub(super) fn put(&self, steps: Vec<Step>) -> Vec<Step> {
        let go = |p: P2| self.at(p.x, p.y);
        steps.into_iter().map(|step| step.moved(go)).collect()
    }
}

pub(super) fn lying(go: &Transform, normal: Vector3) -> Transform {
    if normal.x.abs() < TINY && normal.y.abs() < TINY && normal.z >= 0.0 {
        return *go;
    }
    Transform::from_matrix(Matrix4::from_matrix3(Matrix3::arbitrary_axis(normal))).then(go)
}

pub(super) fn sweep(from: f64, to: f64) -> f64 {
    let sweep = (to - from).rem_euclid(TAU);
    if sweep < TINY { TAU } else { sweep }
}

pub(super) fn round(center: P2, radius: f64, from: f64, sweep: f64) -> Vec<Step> {
    traced(&Path2::Arc {
        center,
        radius,
        from,
        sweep,
    })
}

pub(super) fn bent(a: P2, b: P2, bulge: f64) -> Vec<Step> {
    if bulge.abs() < TINY || a.to(b) < TINY {
        return vec![Step::Move(a), Step::Line(b)];
    }
    let reach = a.to(b) * bulge.mul_add(-bulge, 1.0) / (4.0 * bulge);
    let center = a.mix(b, 0.5).along(a.way(b).left(), reach);
    let from = (a.y - center.y).atan2(a.x - center.x);
    round(center, center.to(a), from, 4.0 * bulge.atan())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ends {
    Open,
    Shut,
}

impl From<bool> for Ends {
    fn from(shut: bool) -> Self {
        if shut { Self::Shut } else { Self::Open }
    }
}

pub(super) fn straight(points: &[P2], ends: Ends) -> Vec<Step> {
    let step = |(index, p): (usize, &P2)| {
        if index == 0 {
            Step::Move(*p)
        } else {
            Step::Line(*p)
        }
    };
    let mut out: Vec<Step> = points.iter().enumerate().map(step).collect();
    if ends == Ends::Shut {
        out.push(Step::Close);
    }
    out
}

fn count(value: f64) -> u32 {
    (1..200_u32)
        .find(|count| f64::from(*count) >= value)
        .unwrap_or(200)
}

pub(super) fn flat(steps: &[Step], fine: f64) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for step in steps {
        match *step {
            Step::Move(p) | Step::Line(p) => out.push(p),
            Step::Curve(a, b, p) => {
                let Some(from) = out.last().copied() else {
                    continue;
                };
                let long = from.to(a) + a.to(b) + b.to(p);
                let parts = count((20.0 * long * fine).sqrt().max(4.0));
                for index in 1..=parts {
                    let t = f64::from(index) / f64::from(parts);
                    let (ab, bc, cd) = (from.mix(a, t), a.mix(b, t), b.mix(p, t));
                    out.push(ab.mix(bc, t).mix(bc.mix(cd, t), t));
                }
            }
            Step::Close => out.extend(out.first().copied()),
        }
    }
    out
}

pub(super) fn smooth(points: &[P2]) -> Vec<Step> {
    let mut out = straight(points.get(..1).unwrap_or(&[]), Ends::Open);
    for index in 1..points.len() {
        let get = |index: usize| points.get(index.min(points.len() - 1)).copied();
        let (Some(a), Some(b)) = (get(index - 1), get(index)) else {
            continue;
        };
        let before = get(index.saturating_sub(2)).unwrap_or(a);
        let next = get(index + 1).unwrap_or(b);
        let long = a.to(b);
        let lean = |p: P2, q: P2, by: f64, from: P2| {
            if p.to(q) < TINY {
                from
            } else {
                from.along(p.way(q), by)
            }
        };
        out.push(Step::Curve(
            lean(before, b, long / 3.0, a),
            lean(a, next, -long / 3.0, b),
            b,
        ));
    }
    out
}

pub(super) struct Curve<'c> {
    pub(super) degree: usize,
    pub(super) knots: &'c [f64],
    pub(super) points: Vec<P2>,
    pub(super) weights: &'c [f64],
}

impl Curve<'_> {
    fn spot(&self, span: usize, t: f64) -> Option<P2> {
        let mut row: Vec<[f64; 3]> = Vec::new();
        for index in span.checked_sub(self.degree)?..=span {
            let p = self.points.get(index)?;
            let weight = self.weights.get(index).copied().filter(|w| *w > 0.0);
            let weight = weight.unwrap_or(1.0);
            row.push([p.x * weight, p.y * weight, weight]);
        }
        for level in 1..=self.degree {
            for index in (level..=self.degree).rev() {
                let low = span + index - self.degree;
                let (from, to) = (
                    *self.knots.get(low)?,
                    *self.knots.get(low + self.degree + 1 - level)?,
                );
                let part = if to - from < TINY {
                    0.0
                } else {
                    (t - from) / (to - from)
                };
                let before = *row.get(index - 1)?;
                let own = row.get_mut(index)?;
                for (own, before) in own.iter_mut().zip(before) {
                    *own = part.mul_add(*own, (1.0 - part) * before);
                }
            }
        }
        let [x, y, w] = *row.last()?;
        Some(P2::new(x / w, y / w))
    }

    pub(super) fn line(&self) -> Option<Vec<P2>> {
        let count = self.points.len();
        if count <= self.degree || self.knots.len() < count + self.degree + 1 {
            return None;
        }
        let mut out = Vec::new();
        for span in self.degree..count {
            let (from, to) = (*self.knots.get(span)?, *self.knots.get(span + 1)?);
            if to - from < TINY {
                continue;
            }
            let start = u32::from(!out.is_empty());
            for index in start..=12 {
                let t = (to - from).mul_add(f64::from(index) / 12.0, from);
                out.push(self.spot(span, t)?);
            }
        }
        Some(out)
    }
}
