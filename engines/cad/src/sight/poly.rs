use crate::flat::{P2, Path2, Stroke};

pub(crate) const POLY_TOL: f64 = 0.05;
const COINCIDENT: f64 = 1e-4;

fn dedup(points: Vec<P2>) -> Vec<P2> {
    if points.len() <= 2 {
        return points;
    }
    let Some(&last) = points.last() else {
        return points;
    };
    let mut out: Vec<P2> = Vec::with_capacity(points.len());
    for (index, p) in points.iter().copied().enumerate() {
        if index == 0 || out.last().is_some_and(|prev| prev.to(p) >= COINCIDENT) {
            out.push(p);
        }
    }
    if out.len() >= 2
        && out.last().is_some_and(|prev| *prev != last)
        && let Some(tail) = out.last_mut()
    {
        *tail = last;
    }
    out
}

fn segment_dist_sq(p: P2, a: P2, b: P2) -> f64 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let span2 = dx.mul_add(dx, dy * dy);
    let (px, py) = if span2 < 1e-24 {
        (a.x, a.y)
    } else {
        let t = ((p.x - a.x).mul_add(dx, (p.y - a.y) * dy) / span2).clamp(0.0, 1.0);
        (t.mul_add(dx, a.x), t.mul_add(dy, a.y))
    };
    let ex = p.x - px;
    let ey = p.y - py;
    ex.mul_add(ex, ey * ey)
}

pub(crate) fn simplify_poly(points: Vec<P2>, tol: f64) -> Vec<P2> {
    let clean = dedup(points);
    if clean.len() <= 2 {
        return clean;
    }
    let last = clean.len() - 1;
    let tol = tol.max(0.0);
    let tol2 = tol * tol;
    let mut keep = vec![false; clean.len()];
    if let Some(slot) = keep.first_mut() {
        *slot = true;
    }
    if let Some(slot) = keep.last_mut() {
        *slot = true;
    }
    let mut stack = vec![(0, last)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let (Some(&a), Some(&b)) = (clean.get(start), clean.get(end)) else {
            continue;
        };
        let Some(mid) = clean.get(start + 1..end) else {
            continue;
        };
        let (mut best_off, mut best_d2) = (0, -1.0);
        for (off, &p) in mid.iter().enumerate() {
            let d2 = segment_dist_sq(p, a, b);
            if d2 > best_d2 {
                best_d2 = d2;
                best_off = off;
            }
        }
        if best_d2 > tol2 {
            let split = start + 1 + best_off;
            if let Some(slot) = keep.get_mut(split) {
                *slot = true;
            }
            stack.push((split, end));
            stack.push((start, split));
        }
    }
    clean
        .into_iter()
        .zip(keep)
        .filter_map(|(p, kept)| kept.then_some(p))
        .collect()
}

pub(crate) fn simplify_points(points: Vec<P2>) -> Vec<P2> {
    simplify_poly(points, POLY_TOL)
}

pub(crate) fn to_path(points: Vec<P2>) -> Option<Path2> {
    let simplified = simplify_points(points);
    match simplified.as_slice() {
        [] | [_] => None,
        [a, b] if a.to(*b) <= COINCIDENT => None,
        _ => Some(Path2::Poly(simplified)),
    }
}

pub(crate) fn simplify(strokes: &mut Vec<Stroke>) {
    strokes.retain_mut(|stroke| match &mut stroke.path {
        Path2::Poly(points) => {
            let Some(path) = to_path(std::mem::take(points)) else {
                return false;
            };
            stroke.path = path;
            true
        }
        _ => true,
    });
}

#[cfg(test)]
#[path = "poly.test.rs"]
mod tests;
