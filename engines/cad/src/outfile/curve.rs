use acadrust::entities::Spline;
use acadrust::types::Vector3;

const LEAST: usize = 5;
const GENTLE_COS: f64 = 0.5;

fn between(a: Vector3, b: Vector3, by: f64) -> Vector3 {
    Vector3::new(
        (b.x - a.x).mul_add(by, a.x),
        (b.y - a.y).mul_add(by, a.y),
        0.0,
    )
}

fn far(a: Vector3, b: Vector3) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn gentle(points: &[Vector3]) -> bool {
    points.windows(3).all(|triple| {
        let [a, b, c] = *triple else { return true };
        let (dx1, dy1) = (b.x - a.x, b.y - a.y);
        let (dx2, dy2) = (c.x - b.x, c.y - b.y);
        let (l1, l2) = (dx1.hypot(dy1), dx2.hypot(dy2));
        l1 < 1e-12 || l2 < 1e-12 || dx1.mul_add(dx2, dy1 * dy2) >= GENTLE_COS * l1 * l2
    })
}

fn slope(before: Vector3, at: Vector3, after: Vector3) -> Vector3 {
    let (a, b) = (far(before, at).max(1e-12), far(at, after).max(1e-12));
    let part = |low: f64, mid: f64, high: f64| {
        let (first, last) = ((mid - low) / a, (high - mid) / b);
        first.mul_add(b, last * a) / (a + b)
    };
    Vector3::new(
        part(before.x, at.x, after.x),
        part(before.y, at.y, after.y),
        0.0,
    )
}

pub(super) fn curve(points: &[Vector3]) -> Option<Spline> {
    if points.len() < LEAST || !gentle(points) {
        return None;
    }
    let (first, last) = (*points.first()?, *points.last()?);
    let slopes: Vec<Vector3> = points
        .iter()
        .enumerate()
        .map(|(index, at)| {
            let before = index.checked_sub(1).and_then(|index| points.get(index));
            let after = points.get(index + 1);
            match (before, after) {
                (Some(before), Some(after)) => slope(*before, *at, *after),
                (None, Some(other)) => slope(*at, between(*at, *other, 0.5), *other),
                (Some(other), None) => slope(*other, between(*other, *at, 0.5), *at),
                (None, None) => Vector3::new(0.0, 0.0, 0.0),
            }
        })
        .collect();
    let mut control = vec![first];
    let mut knots = vec![0.0; 4];
    let mut run = 0.0;
    for (pair, slope) in points.windows(2).zip(slopes.windows(2)) {
        let ([a, b], [s, t]) = (pair, slope) else {
            continue;
        };
        let long = far(*a, *b);
        let third = long / 3.0;
        control.push(Vector3::new(
            s.x.mul_add(third, a.x),
            s.y.mul_add(third, a.y),
            0.0,
        ));
        control.push(Vector3::new(
            t.x.mul_add(-third, b.x),
            t.y.mul_add(-third, b.y),
            0.0,
        ));
        control.push(*b);
        run += long;
        knots.extend([run; 3]);
    }
    knots.push(run);
    let mut spline = Spline::new();
    spline.degree = 3;
    spline.flags.planar = true;
    spline.flags.closed = far(first, last) < 1e-9;
    spline.knots = knots;
    spline.control_points = control;
    Some(spline)
}

#[cfg(test)]
#[path = "curve.test.rs"]
mod tests;
