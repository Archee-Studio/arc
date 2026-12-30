use crate::ink::flat::{Box2, P2, Path2, bows};

const FLAT: f64 = 1e-12;
const PAD: f64 = 1e-3;
const STEPS: u32 = 48;
const TRUE: f64 = 1e-4;
const TURN: f64 = 0.3;
const RUNS: usize = 4;

fn bound(path: &Path2) -> Option<Box2> {
    match path {
        Path2::Line(a, b) => Some(Box2::spanned(*a, *b)),
        Path2::Arc { center, radius, .. } => Some(Box2 {
            low: center.shift(-radius, -radius),
            high: center.shift(*radius, *radius),
        }),
        _ => None,
    }
}

fn apart(a: Box2, b: Box2) -> bool {
    a.high.x + PAD < b.low.x
        || b.high.x + PAD < a.low.x
        || a.high.y + PAD < b.low.y
        || b.high.y + PAD < a.low.y
}

fn lines((a, b): (P2, P2), (c, d): (P2, P2)) -> Option<P2> {
    let (p, q) = (P2::new(b.x - a.x, b.y - a.y), P2::new(d.x - c.x, d.y - c.y));
    let det = p.x.mul_add(q.y, -(p.y * q.x));
    if det.abs() < FLAT {
        return None;
    }
    let by = P2::new(c.x - a.x, c.y - a.y);
    Some(a.mix(b, by.x.mul_add(q.y, -(by.y * q.x)) / det))
}

fn line_ring((a, b): (P2, P2), (center, radius): (P2, f64)) -> Vec<P2> {
    let way = a.way(b);
    let along = P2::new(center.x - a.x, center.y - a.y).dot(way);
    let foot = a.along(way, along);
    let left = radius.mul_add(radius, -foot.to(center).powi(2));
    if left < 0.0 {
        return Vec::new();
    }
    [left.sqrt(), -left.sqrt()]
        .map(|by| foot.along(way, by))
        .to_vec()
}

fn rings((a, r): (P2, f64), (b, s): (P2, f64)) -> Vec<P2> {
    let far = a.to(b);
    if far < PAD {
        return Vec::new();
    }
    let along = (far.mul_add(far, r * r) - s * s) / (2.0 * far);
    let left = r.mul_add(r, -(along * along));
    if left < 0.0 {
        return Vec::new();
    }
    let way = a.way(b);
    let foot = a.along(way, along);
    [left.sqrt(), -left.sqrt()]
        .map(|by| foot.along(way.left(), by))
        .to_vec()
}

fn met(one: &Path2, two: &Path2) -> Vec<P2> {
    match (one, two) {
        (Path2::Line(a, b), Path2::Line(c, d)) => lines((*a, *b), (*c, *d)).into_iter().collect(),
        (Path2::Line(a, b), Path2::Arc { center, radius, .. })
        | (Path2::Arc { center, radius, .. }, Path2::Line(a, b)) => {
            line_ring((*a, *b), (*center, *radius))
        }
        (
            Path2::Arc { center, radius, .. },
            Path2::Arc {
                center: other,
                radius: wide,
                ..
            },
        ) => rings((*center, *radius), (*other, *wide)),
        _ => Vec::new(),
    }
}

fn chords(points: &[P2]) -> Vec<Path2> {
    let pairs = points.windows(2).filter_map(|pair| match *pair {
        [a, b] => Some(Path2::Line(a, b)),
        _ => None,
    });
    pairs.collect()
}

fn run(points: &[P2]) -> usize {
    let mut end = 1;
    while let (Some(a), Some(b)) = (points.first(), points.get(end + 1)) {
        let side = a.way(*b).left();
        let off = |p: &P2| P2::new(p.x - a.x, p.y - a.y).dot(side).abs();
        if points.iter().take(end + 1).any(|p| off(p) > TRUE) {
            break;
        }
        end += 1;
    }
    end
}

fn sides(points: &[P2]) -> Option<Vec<(P2, P2)>> {
    let mut out = Vec::new();
    let mut left = points;
    while !left.is_empty() {
        let end = run(left);
        if end < 2 || out.len() == RUNS {
            return None;
        }
        out.push((*left.first()?, *left.get(end)?));
        left = left.get(end + 1..)?;
    }
    Some(out)
}

pub(crate) fn cornered(path: &Path2) -> Vec<Path2> {
    let whole = || vec![path.clone()];
    let Path2::Poly(points) = path else {
        return whole();
    };
    let Some(sides) = sides(points).filter(|sides| sides.len() > 1) else {
        return whole();
    };
    let corner = |pair: &[(P2, P2)]| match *pair {
        [a, b] if a.0.way(a.1).dot(b.0.way(b.1)).abs() < TURN.cos() => lines(a, b),
        _ => None,
    };
    let Some(corners) = sides.windows(2).map(corner).collect::<Option<Vec<P2>>>() else {
        return whole();
    };
    let ends = (points.first().copied(), points.last().copied());
    let stops: Vec<P2> = ends.0.into_iter().chain(corners).chain(ends.1).collect();
    chords(&stops)
}

pub(crate) fn plain(path: &Path2) -> Vec<Path2> {
    match path {
        Path2::Line(..) | Path2::Arc { .. } => vec![path.clone()],
        Path2::Bend(points) => bows(points).collect(),
        Path2::Poly(points) => chords(points),
        Path2::Ellipse { .. } => {
            let at = |step: u32| path.at(f64::from(step) / f64::from(STEPS));
            chords(&(0..=STEPS).map(at).collect::<Vec<_>>())
        }
    }
}

pub(crate) fn crossings(paths: &[Path2]) -> Vec<P2> {
    let boxes: Vec<Option<Box2>> = paths.iter().map(bound).collect();
    let mut out = Vec::new();
    for (index, (one, own)) in paths.iter().zip(&boxes).enumerate() {
        for (two, other) in paths.iter().zip(&boxes).skip(index + 1) {
            if let (Some(own), Some(other)) = (own, other)
                && !apart(*own, *other)
            {
                out.extend(met(one, two));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::ink::flat::{P2, Path2};
    use crate::project::view::section::{closed, redrawn};

    fn block(low: (f64, f64), high: (f64, f64)) -> Vec<Path2> {
        let corners = [low, (high.0, low.1), high, (low.0, high.1)];
        let next = corners.iter().cycle().skip(1);
        let sides = corners.iter().zip(next);
        sides
            .map(|(a, b)| Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)))
            .collect()
    }

    #[test]
    fn a_trace_around_a_corner_is_two_straight_sides() {
        let step = |index: i32| f64::from(index) * 0.13;
        let flat = (0..20).map(|index| P2::new(-2.5 + step(index), 0.0));
        let slope = (1..15).map(|index| P2::new(step(index), step(index)));
        let trace = Path2::Poly(flat.chain(slope).collect());
        let sides = super::cornered(&trace);
        assert_eq!(sides.len(), 2);
        assert!(sides.iter().all(|side| matches!(side, Path2::Line(..))));
        assert!(
            sides
                .iter()
                .any(|side| side.at(1.0).to(P2::new(0.0, 0.0)) < 1e-6)
        );
    }

    #[test]
    fn a_round_trace_stays_one_curve() {
        let turn = |index: i32| f64::from(index) * 0.05;
        let trace = Path2::Poly(
            (0..30)
                .map(|i| P2::new(9.0 * turn(i).cos(), 9.0 * turn(i).sin()))
                .collect(),
        );
        assert_eq!(super::cornered(&trace).len(), 1);
    }

    #[test]
    fn a_face_stays_closed_when_a_neighbour_runs_into_it() {
        let hub = block((0.0, 10.0), (50.0, 30.0));
        let collar = block((-20.0, -14.0), (1.4, 14.0));
        let open = |p: P2| {
            let hub = p.x > 0.0 && p.x < 50.0 && p.y > 10.0 && p.y < 30.0;
            hub && !(p.x < 1.4 && p.y < 14.0)
        };
        let face = redrawn(&hub, &collar, &open).unwrap_or_default();
        let long: f64 = face.iter().map(|path| path.at(0.0).to(path.at(1.0))).sum();
        assert!((long - 140.0).abs() < 1e-6, "{face:?}");
    }

    #[test]
    fn a_face_stays_closed_when_a_side_ends_a_little_short_of_its_corner() {
        let mut face = block((0.0, 0.0), (10.0, 10.0));
        face.truncate(3);
        let left = [(0.0, 10.2), (0.3, 5.0), (0.0, 0.0)];
        face.push(Path2::Poly(left.iter().map(|p| P2::new(p.0, p.1)).collect()));
        assert!(closed(&face));
    }
}
