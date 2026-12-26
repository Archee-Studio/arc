use super::curve::{Curve, NEAR, Spot, crossings};
use super::path::{Part, Path};

fn met(a: &Curve, b: &Curve, corner: Spot) -> Option<(f64, f64)> {
    if a.at(1.0).far(b.at(0.0)) < NEAR {
        return Some((1.0, 0.0));
    }
    let found = crossings(a, b).into_iter();
    let nearest = found.min_by(|p, q| {
        let gap = |pair: &(f64, f64)| a.at(pair.0).far(corner);
        gap(p).total_cmp(&gap(q))
    });
    let close = |all: Vec<f64>, to: f64| {
        let all = all.into_iter();
        all.min_by(|p, q| (p - to).abs().total_cmp(&(q - to).abs()))
    };
    let (u, v) = nearest?;
    Some((close(a.shares(u), 1.0)?, close(b.shares(v), 0.0)?))
}

fn whole(path: &Path, by: f64) -> Option<Path> {
    let mut held: Vec<(Part, Spot)> = path
        .parts
        .iter()
        .filter_map(|part| {
            let curve = part.curve.beside(by)?;
            Some((Part { curve, ..*part }, part.curve.at(1.0)))
        })
        .collect();
    if path.closed && path.parts.len() == 1 {
        let parts: Vec<Part> = held.into_iter().map(|(part, _)| part).collect();
        return (!parts.is_empty()).then_some(Path {
            parts,
            closed: true,
        });
    }
    loop {
        let count = held.len();
        let flat = held
            .iter()
            .all(|(part, _)| matches!(part.curve, Curve::Line(..)));
        if count
            < if !path.closed {
                1
            } else if flat {
                3
            } else {
                2
            }
        {
            return None;
        }
        let mut ends = vec![(0.0, 1.0); count];
        let joints = if path.closed { count } else { count - 1 };
        for at in 0..joints {
            let next = (at + 1) % count;
            let (a, b) = (held.get(at)?, held.get(next)?);
            let (u, v) = met(&a.0.curve, &b.0.curve, a.1)?;
            ends.get_mut(at)?.1 = u;
            ends.get_mut(next)?.0 = v;
        }
        let worst = ends
            .iter()
            .enumerate()
            .filter(|(_, (from, to))| to - from <= 1e-9)
            .min_by(|(_, a), (_, b)| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
            .map(|(at, _)| at);
        if let Some(at) = worst {
            held.remove(at);
            continue;
        }
        let parts = held.iter().zip(&ends);
        let parts = parts.map(|((part, _), (from, to))| part.cut(*from, *to));
        return Some(Path {
            parts: parts.collect(),
            closed: path.closed,
        });
    }
}

fn clean(path: &Path, was: &Path, by: f64) -> bool {
    let count = path.parts.len();
    let inside = |u: f64| (1e-6..=1.0 - 1e-6).contains(&u);
    let crossed = path.parts.iter().enumerate().any(|(at, a)| {
        let rest = path.parts.iter().enumerate().skip(at + 2);
        let rest = rest.filter(|(other, _)| !(path.closed && at == 0 && other + 1 == count));
        rest.map(|(_, b)| b).any(|b| {
            let found = crossings(&a.curve, &b.curve);
            found.into_iter().any(|(u, v)| inside(u) && inside(v))
        })
    });
    let near = path
        .parts
        .iter()
        .any(|part| was.gap(part.curve.at(0.5)) < by.abs() - 1e-6);
    !crossed && !near
}

impl Path {
    pub(in crate::change) fn side(&self, toward: Spot) -> Option<f64> {
        let stop = self.near(toward);
        let spot = self.spot(stop);
        let part = self.parts.get(stop.part)?;
        let last = self.parts.len() - 1;
        let other = if stop.u <= 1e-9 {
            let before = stop.part.checked_sub(1);
            let before = before.or_else(|| self.closed.then_some(last));
            before
                .and_then(|at| self.parts.get(at))
                .map(|own| own.curve.way(1.0))
        } else if stop.u >= 1.0 - 1e-9 {
            let after = if stop.part < last {
                Some(stop.part + 1)
            } else {
                self.closed.then_some(0)
            };
            after
                .and_then(|at| self.parts.get(at))
                .map(|own| own.curve.way(0.0))
        } else {
            None
        };
        let way = part.curve.way(stop.u);
        let way = other.map_or(way, |other| way + other);
        let side = way.cross(toward - spot);
        (side.abs() > NEAR).then_some(side.signum())
    }

    pub(in crate::change) fn beside(&self, by: f64) -> Result<Self, String> {
        if self.parts.iter().any(|part| !part.curve.plain()) {
            return Err(
                "a line beside an ellipse is no ellipse, so it has no exact `offset`".to_owned(),
            );
        }
        let tried = |by: f64| whole(self, by).filter(|path| clean(path, self, by));
        tried(by).ok_or_else(|| {
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..40 {
                let middle = f64::midpoint(low, high);
                if tried(by * middle).is_some() {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            let most = low.mul_add(by.abs() * 1000.0, -1e-6).floor() / 1000.0;
            let size = by.abs();
            if most > 0.0 {
                format!("an offset of {size} mm does not fit on that side; up to {most} mm does")
            } else {
                "no offset fits on that side".to_owned()
            }
        })
    }
}
