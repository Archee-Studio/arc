use std::f64::consts::{PI, TAU};

use crate::flat::{P2, Path2, Stroke};

const NEAR: f64 = 0.03;
const CRUMB: f64 = 0.3;
const SAME: f64 = 1e-6;

#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    First,
    Last,
}

#[derive(Clone, Copy)]
enum Carrier {
    Line(P2, P2),
    Arc(P2, f64),
}

fn carrier(path: &Path2) -> Option<Carrier> {
    match path {
        Path2::Line(a, b) => Some(Carrier::Line(*a, a.way(*b))),
        Path2::Arc { center, radius, .. } => Some(Carrier::Arc(*center, *radius)),
        _ => None,
    }
}

fn less(a: P2, b: P2) -> P2 {
    P2::new(a.x - b.x, a.y - b.y)
}

impl Carrier {
    fn foot(self, p: P2) -> P2 {
        match self {
            Self::Line(at, way) => at.along(way, less(p, at).dot(way)),
            Self::Arc(center, radius) => center.along(center.way(p), radius),
        }
    }

    fn way(self, p: P2) -> P2 {
        match self {
            Self::Line(_, way) => way,
            Self::Arc(center, _) => center.way(p).left(),
        }
    }
}

fn nearest(a: P2, b: P2, near: P2) -> P2 {
    if a.to(near) <= b.to(near) { a } else { b }
}

fn cross(one: Carrier, two: Carrier, near: P2) -> Option<P2> {
    match (one, two) {
        (Carrier::Line(a, u), Carrier::Line(b, v)) => {
            let down = u.left().dot(v);
            (down.abs() > 1e-6).then(|| a.along(u, less(b, a).dot(v.left()) / u.dot(v.left())))
        }
        (Carrier::Line(a, u), Carrier::Arc(center, radius))
        | (Carrier::Arc(center, radius), Carrier::Line(a, u)) => {
            let foot = a.along(u, less(center, a).dot(u));
            let off = center.to(foot);
            if (off - radius).abs() < SAME {
                return Some(foot);
            }
            let half = radius.mul_add(radius, -(off * off));
            (half > 0.0).then(|| {
                nearest(
                    foot.along(u, half.sqrt()),
                    foot.along(u, -half.sqrt()),
                    near,
                )
            })
        }
        (Carrier::Arc(a, r), Carrier::Arc(b, s)) => {
            let apart = a.to(b);
            if apart < SAME {
                return None;
            }
            let way = a.way(b);
            let along = (s.mul_add(-s, apart.mul_add(apart, r * r))) / (2.0 * apart);
            let half = r.mul_add(r, -(along * along));
            if (apart - r - s).abs() < SAME || (apart - (r - s).abs()).abs() < SAME {
                return Some(a.along(way, r.copysign(along)));
            }
            let foot = a.along(way, along);
            let side = way.left();
            (half > 0.0).then(|| {
                nearest(
                    foot.along(side, half.sqrt()),
                    foot.along(side, -half.sqrt()),
                    near,
                )
            })
        }
    }
}

fn meeting(carriers: &[Carrier], near: P2) -> P2 {
    let mut best: Option<(f64, P2)> = None;
    for (index, one) in carriers.iter().enumerate() {
        for two in carriers.iter().skip(index + 1) {
            let Some(p) = cross(*one, *two, near).filter(|p| p.to(near) < 3.0 * NEAR) else {
                continue;
            };
            let sharp = one.way(p).left().dot(two.way(p)).abs();
            if best.is_none_or(|(known, _)| sharp > known + 1e-9) {
                best = Some((sharp, p));
            }
        }
    }
    best.map_or_else(
        || carriers.first().map_or(near, |carrier| carrier.foot(near)),
        |(_, p)| p,
    )
}

fn passes(path: &Path2, p: P2) -> bool {
    let Some(carrier) = carrier(path) else {
        return false;
    };
    if carrier.foot(p).to(p) > NEAR {
        return false;
    }
    match path {
        Path2::Line(a, b) => {
            let along = less(p, *a).dot(a.way(*b));
            (-NEAR..=a.to(*b) + NEAR).contains(&along)
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let slack = NEAR / radius.max(NEAR);
            let start = if *sweep < 0.0 { from + sweep } else { *from };
            let angle = less(p, *center);
            (angle.y.atan2(angle.x) - start + slack).rem_euclid(TAU) <= sweep.abs() + 2.0 * slack
        }
        _ => false,
    }
}

fn set(path: &mut Path2, end: End, p: P2) {
    let Some(held) = carrier(path) else {
        if let Path2::Poly(points) = path
            && let Some(spot) = if end == End::Last {
                points.last_mut()
            } else {
                points.first_mut()
            }
        {
            *spot = p;
        }
        return;
    };
    let foot = held.foot(p);
    let p = if foot.to(p) < 1e-5 { p } else { foot };
    match path {
        Path2::Line(a, b) => *(if end == End::Last { b } else { a }) = p,
        Path2::Arc {
            center,
            from,
            sweep,
            ..
        } => {
            let angle = (p.y - center.y).atan2(p.x - center.x);
            let now = if end == End::Last {
                *from + *sweep
            } else {
                *from
            };
            let by = (angle - now + PI).rem_euclid(TAU) - PI;
            if end == End::Last {
                *sweep += by;
            } else {
                *from += by;
                *sweep -= by;
            }
        }
        _ => {}
    }
}

pub(crate) fn weld(strokes: &mut Vec<Stroke>) {
    strokes.retain(|stroke| stroke.path.length() > NEAR);
    let ends: Vec<(usize, End, P2)> = strokes
        .iter()
        .enumerate()
        .filter(|(_, stroke)| !stroke.path.closed())
        .flat_map(|(index, stroke)| {
            [
                (index, End::First, stroke.path.at(0.0)),
                (index, End::Last, stroke.path.at(1.0)),
            ]
        })
        .collect();
    let mut done = vec![false; ends.len()];
    let before = strokes.clone();
    for (index, (_, _, near)) in ends.iter().enumerate() {
        if done.get(index).copied().unwrap_or(true) {
            continue;
        }
        let group: Vec<usize> = (index..ends.len())
            .filter(|other| {
                !done.get(*other).copied().unwrap_or(true)
                    && ends.get(*other).is_some_and(|(_, _, p)| p.to(*near) < NEAR)
            })
            .collect();
        let carriers: Vec<Carrier> = before
            .iter()
            .filter(|stroke| passes(&stroke.path, *near))
            .filter_map(|stroke| carrier(&stroke.path))
            .collect();
        let p = meeting(&carriers, *near);
        for other in group {
            if let Some(flag) = done.get_mut(other) {
                *flag = true;
            }
            if let Some((stroke, end, _)) = ends.get(other)
                && let Some(stroke) = strokes.get_mut(*stroke)
            {
                set(&mut stroke.path, *end, p);
            }
        }
    }
    strokes.retain(|stroke| stroke.path.length() > NEAR);
    sweep(strokes);
}

fn sweep(strokes: &mut Vec<Stroke>) {
    let all = strokes.clone();
    let mut index = 0;
    strokes.retain(|stroke| {
        let own = index;
        index += 1;
        stroke.path.length() > CRUMB
            || all.iter().enumerate().any(|(other, held)| {
                other != own
                    && (passes(&held.path, stroke.path.at(0.0))
                        || passes(&held.path, stroke.path.at(1.0)))
            })
    });
}

#[cfg(test)]
#[path = "weld.test.rs"]
mod tests;
