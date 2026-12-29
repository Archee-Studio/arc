use std::f64::consts::PI;

pub(crate) use crate::ink::flat::{P2, Path2, Stroke};

pub(crate) const LEAN: f64 = 1.1;
const NEAR: f64 = 0.1;
const TURNS: [f64; 7] = [0.0, -0.3, 0.3, -0.6, 0.6, -0.9, 0.9];

fn holds(path: &Path2, p: P2) -> bool {
    match path {
        Path2::Line(a, b) => {
            let way = a.way(*b);
            let s = P2::new(p.x - a.x, p.y - a.y).dot(way).clamp(0.0, a.to(*b));
            a.along(way, s).to(p) < NEAR
        }
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => {
            let turn = (p.y - center.y).atan2(p.x - center.x);
            let by = (turn - from) * sweep.signum();
            (center.to(p) - radius).abs() < NEAR && by.rem_euclid(2.0 * PI) <= sweep.abs() + 1e-9
        }
        _ => {
            let long = path.length();
            if !long.is_finite() || long < 0.0 {
                return false;
            }
            let mut s = 0.0;
            while s <= long {
                if path.at(s / long.max(1e-9)).to(p) < 0.3 {
                    return true;
                }
                let next = s + 0.4;
                if !next.is_finite() || next <= s {
                    break;
                }
                s = next;
            }
            false
        }
    }
}

pub(crate) fn rest(strokes: &[Stroke], (center, r): (P2, f64), (dx, dy): (f64, f64)) -> Vec<P2> {
    let up = if dx > 0.0 { LEAN } else { PI - LEAN };
    let spot = |by: f64| center.polar(r, (up + by).copysign(dy));
    let on = |p: P2| strokes.iter().any(|stroke| holds(&stroke.path, p));
    if r < 1e-6 {
        return vec![spot(0.0)];
    }
    let drawn = |stroke: &Stroke| {
        matches!(stroke.path, Path2::Arc { center: at, radius, .. }
        if at.to(center) < NEAR && (radius - r).abs() < NEAR)
    };
    if !strokes.iter().any(drawn) {
        return vec![spot(0.0)];
    }
    TURNS
        .iter()
        .map(|by| spot(*by))
        .filter(|p| on(*p))
        .collect()
}
