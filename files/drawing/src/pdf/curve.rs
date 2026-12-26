use std::f64::consts::{PI, TAU};

use arc_cad::{P2, Path2};

pub(super) const CHORD_TOL: f64 = 0.05;
pub(super) const TINY: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DashKind {
    Solid,
    Hidden,
    Center,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Seg {
    Line(P2, P2),
    Cubic(P2, P2, P2, P2),
}

pub(super) fn classify_dash(pattern: &[f64]) -> DashKind {
    let positive: Vec<f64> = pattern
        .iter()
        .copied()
        .filter(|value| value.is_finite() && *value > TINY)
        .collect();
    if positive.is_empty() {
        return DashKind::Solid;
    }
    let doubled: Vec<f64> = if pattern.len() % 2 == 1 {
        pattern.iter().chain(pattern.iter()).copied().collect()
    } else {
        pattern.to_vec()
    };
    let has_gap = doubled
        .iter()
        .skip(1)
        .step_by(2)
        .any(|value| value.is_finite() && *value > TINY);
    if !has_gap {
        return DashKind::Solid;
    }
    let dashes: Vec<f64> = doubled
        .iter()
        .step_by(2)
        .copied()
        .filter(|value| value.is_finite() && *value > TINY)
        .collect();
    if dashes.len() >= 2 {
        let low = dashes.iter().copied().fold(f64::INFINITY, f64::min);
        let high = dashes.iter().copied().fold(0.0, f64::max);
        if low > TINY && high / low >= 2.0 {
            return DashKind::Center;
        }
    }
    DashKind::Hidden
}

fn cubic_at(p0: P2, p1: P2, p2: P2, p3: P2, t: f64) -> P2 {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let w0 = uu * u;
    let w1 = 3.0 * uu * t;
    let w2 = 3.0 * u * tt;
    let w3 = tt * t;
    P2::new(
        w0.mul_add(p0.x, w1.mul_add(p1.x, w2.mul_add(p2.x, w3 * p3.x))),
        w0.mul_add(p0.y, w1.mul_add(p1.y, w2.mul_add(p2.y, w3 * p3.y))),
    )
}

fn point_to_line(p: P2, a: P2, b: P2) -> f64 {
    let len = a.to(b);
    if len < TINY {
        return a.to(p);
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let cross = (p.x - a.x).mul_add(dy, -((p.y - a.y) * dx));
    cross.abs() / len
}

fn circle_from_3(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let acx = c.x - a.x;
    let acy = c.y - a.y;
    let det = 2.0 * abx.mul_add(acy, -(aby * acx));
    if det.abs() < 1e-9 {
        return None;
    }
    let b2 = abx.mul_add(abx, aby * aby);
    let c2 = acx.mul_add(acx, acy * acy);
    let cx = a.x + acy.mul_add(b2, -(aby * c2)) / det;
    let cy = a.y + abx.mul_add(c2, -(acx * b2)) / det;
    let center = P2::new(cx, cy);
    let radius = center.to(a);
    (radius.is_finite() && radius > CHORD_TOL && radius < 1e6).then_some((center, radius))
}

fn fit_arc(p0: P2, p1: P2, p2: P2, p3: P2) -> Option<Path2> {
    let mid = cubic_at(p0, p1, p2, p3, 0.5);
    let (center, radius) = circle_from_3(p0, mid, p3)?;
    let mut prev = (p0.y - center.y).atan2(p0.x - center.x);
    let from = prev;
    let mut sweep = 0.0;
    let mut sign = 0.0;
    for step in 1_u32..=8 {
        let t = f64::from(step) / 8.0;
        let sample = cubic_at(p0, p1, p2, p3, t);
        if (center.to(sample) - radius).abs() > CHORD_TOL {
            return None;
        }
        let angle = (sample.y - center.y).atan2(sample.x - center.x);
        let mut delta = angle - prev;
        if delta > PI {
            delta -= TAU;
        } else if delta < -PI {
            delta += TAU;
        }
        if step == 1 {
            sign = delta.signum();
        } else if delta * sign < -1e-4 {
            return None;
        }
        sweep += delta;
        prev = angle;
    }
    let abs_sweep = sweep.abs();
    (abs_sweep > 1e-4 && abs_sweep <= PI + 0.1).then_some(Path2::Arc {
        center,
        radius,
        from,
        sweep,
    })
}

fn flatten_cubic(p0: P2, p1: P2, p2: P2, p3: P2, depth: usize, out: &mut Vec<Path2>) {
    let d1 = point_to_line(p1, p0, p3);
    let d2 = point_to_line(p2, p0, p3);
    if depth >= 10 || d1.max(d2) <= CHORD_TOL {
        if p0.to(p3) > TINY {
            out.push(Path2::Line(p0, p3));
        }
        return;
    }
    let p01 = p0.mix(p1, 0.5);
    let p12 = p1.mix(p2, 0.5);
    let p23 = p2.mix(p3, 0.5);
    let p012 = p01.mix(p12, 0.5);
    let p123 = p12.mix(p23, 0.5);
    let p0123 = p012.mix(p123, 0.5);
    flatten_cubic(p0, p01, p012, p0123, depth + 1, out);
    flatten_cubic(p0123, p123, p23, p3, depth + 1, out);
}

fn push_arc(out: &mut Vec<Path2>, candidate: Path2) {
    let Path2::Arc {
        center,
        radius,
        from,
        sweep,
    } = candidate
    else {
        out.push(candidate);
        return;
    };
    if let Some(Path2::Arc {
        center: prev_c,
        radius: prev_r,
        from: prev_from,
        sweep: prev_sweep,
    }) = out.last_mut()
    {
        let prev_end = prev_c.polar(*prev_r, *prev_from + *prev_sweep);
        let next_start = center.polar(radius, from);
        let same_circle = prev_c.to(center) <= CHORD_TOL && (*prev_r - radius).abs() <= CHORD_TOL;
        let touches = prev_end.to(next_start) <= CHORD_TOL;
        let same_dir = *prev_sweep * sweep > 0.0;
        let combined = (*prev_sweep + sweep).abs();
        if same_circle && touches && same_dir && combined <= TAU + 0.02 {
            *prev_sweep = if (combined - TAU).abs() < 0.02 {
                TAU * prev_sweep.signum()
            } else {
                *prev_sweep + sweep
            };
            return;
        }
    }
    out.push(candidate);
}

pub(super) fn convert_segs(segs: &[Seg]) -> Vec<Path2> {
    let mut out = Vec::new();
    for seg in segs {
        match *seg {
            Seg::Line(a, b) if a.to(b) > TINY => out.push(Path2::Line(a, b)),
            Seg::Line(..) => {}
            Seg::Cubic(p0, p1, p2, p3) => {
                if point_to_line(p1, p0, p3).max(point_to_line(p2, p0, p3)) <= CHORD_TOL {
                    if p0.to(p3) > TINY {
                        out.push(Path2::Line(p0, p3));
                    }
                } else if let Some(arc) = fit_arc(p0, p1, p2, p3) {
                    push_arc(&mut out, arc);
                } else {
                    flatten_cubic(p0, p1, p2, p3, 0, &mut out);
                }
            }
        }
    }
    out
}
