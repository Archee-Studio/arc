use arc_geom::sheet::Curve;

const SPANS: u8 = 24;
const TRUE: f64 = 0.004;

fn spot(own: &Curve, at: f64) -> Option<[f64; 2]> {
    let degree = usize::try_from(own.degree).ok()?;
    let (points, _) = own.control.as_chunks::<2>();
    let last = points.len().checked_sub(1)?;
    let span = (degree..=last)
        .rev()
        .find(|index| own.knots.get(*index).is_some_and(|knot| *knot <= at))?;
    let mut near = points.get(span.checked_sub(degree)?..=span)?.to_vec();
    for level in 1..=degree {
        for index in (level..=degree).rev() {
            let low = *own.knots.get(span + index - degree)?;
            let high = *own.knots.get(span + index + 1 - level)?;
            let part = if high > low {
                (at - low) / (high - low)
            } else {
                0.0
            };
            let ([ax, ay], [bx, by]) = (*near.get(index - 1)?, *near.get(index)?);
            *near.get_mut(index)? = [(bx - ax).mul_add(part, ax), (by - ay).mul_add(part, ay)];
        }
    }
    near.last().copied()
}

pub(super) fn traced(own: &Curve) -> Option<Vec<[f64; 2]>> {
    let degree = usize::try_from(own.degree).ok()?;
    let plain = own.weights.iter().all(|weight| (weight - 1.0).abs() < 1e-9);
    let count = own.control.len() / 2;
    if !plain || degree == 0 || own.knots.len() != count + degree + 1 {
        return None;
    }
    let (from, to) = (*own.knots.get(degree)?, *own.knots.get(count)?);
    (0..=SPANS)
        .map(|step| {
            let part = f64::from(step) / f64::from(SPANS);
            spot(own, (to - from).mul_add(part, from))
        })
        .collect()
}

pub(super) fn round(points: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    let (first, rest) = points.split_first()?;
    let last = rest.last()?;
    let mut low = *first;
    let mut high = *first;
    for [x, y] in rest {
        low = [low[0].min(*x), low[1].min(*y)];
        high = [high[0].max(*x), high[1].max(*y)];
    }
    let centre = [
        f64::midpoint(low[0], high[0]),
        f64::midpoint(low[1], high[1]),
    ];
    let radius = (high[0] - low[0] + high[1] - low[1]) / 4.0;
    let slack = radius * TRUE;
    let shut = (first[0] - last[0]).hypot(first[1] - last[1]) <= slack;
    let even = points
        .iter()
        .all(|[x, y]| ((x - centre[0]).hypot(y - centre[1]) - radius).abs() <= slack);
    (radius > 0.0 && shut && even).then_some((centre, radius))
}
