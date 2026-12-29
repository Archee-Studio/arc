use crate::ink::flat::{Box2, P2, Path2, bows};

const FLAT: f64 = 1e-12;
const PAD: f64 = 1e-3;
const STEPS: u32 = 48;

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
    use crate::project::view::section::redrawn;

    fn block(low: (f64, f64), high: (f64, f64)) -> Vec<Path2> {
        let corners = [low, (high.0, low.1), high, (low.0, high.1)];
        let next = corners.iter().cycle().skip(1);
        let sides = corners.iter().zip(next);
        sides
            .map(|(a, b)| Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)))
            .collect()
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
}
