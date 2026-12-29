use arc_kernel::solid::{Edge, Outline};

pub(crate) type Pair = (f64, f64);

const CLOSE: f64 = 0.02;
const SLIVER: f64 = 0.02;
const LOOSE: f64 = 0.03;

pub(crate) fn tidy(value: f64) -> bool {
    (value * 100.0 - (value * 100.0).round()).abs() < LOOSE
}

pub(crate) fn round(value: f64) -> f64 {
    (value.mul_add(100.0, 1e-6)).round() / 100.0
}

pub(crate) fn far(a: Pair, b: Pair) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[derive(Clone, Copy, Debug)]
struct Curve {
    at: Pair,
    r: f64,
    sweep: f64,
}

fn real(outline: &Outline) -> Vec<Edge> {
    let long = outline.edges().filter(|edge| edge.length() > CLOSE);
    long.collect()
}

fn curves(edges: &[Edge]) -> Vec<Curve> {
    let mut out: Vec<Curve> = Vec::new();
    for round in edges.iter().filter_map(Edge::round) {
        let next = Curve {
            at: round.center,
            r: round.radius,
            sweep: round.sweep,
        };
        match out.last_mut().filter(|last| joined(last, &next)) {
            Some(last) => last.sweep += next.sweep,
            None => out.push(next),
        }
    }
    if let (Some(first), Some(last)) = (out.first().copied(), out.last().copied())
        && out.len() > 1
        && joined(&first, &last)
    {
        out.pop();
        if let Some(first) = out.first_mut() {
            first.sweep += last.sweep;
        }
    }
    out
}

fn joined(a: &Curve, b: &Curve) -> bool {
    far(a.at, b.at) < CLOSE && (a.r - b.r).abs() < CLOSE && a.sweep * b.sweep > 0.0
}

pub(crate) fn end(outline: &Outline) -> Option<f64> {
    let mut edges = real(outline);
    let whole: f64 = edges.iter().map(Edge::length).sum();
    edges.retain(|edge| edge.length() > SLIVER * whole);
    if edges.iter().any(|edge| edge.round().is_none()) {
        return None;
    }
    let curves = curves(&edges);
    let [a, b, c, d] = *curves.as_slice() else {
        return None;
    };
    let rows = [(a, c, [b, d]), (b, d, [a, c])];
    let found = rows.into_iter().find(|(one, two, [first, last])| {
        let wide = (one.r - two.r).abs();
        far(one.at, two.at) <= 2.0 * CLOSE
            && one.sweep * two.sweep <= 0.0
            && (first.r - last.r).abs() <= CLOSE
            && 2.0f64.mul_add(-first.r, wide).abs() <= 0.05
    });
    found.map(|(_, _, [first, _])| first.r)
}

fn alike(a: &[Edge], b: &[Edge]) -> bool {
    let same = |(a, b): (&Edge, &Edge)| {
        (a.length() - b.length()).abs() < LOOSE && (a.bulge - b.bulge).abs() < CLOSE
    };
    a.len() == b.len() && a.iter().zip(b).all(same)
}

pub(crate) fn twins(a: &Outline, b: &Outline) -> bool {
    let (a, mut b) = (real(a), real(b));
    a.len() == b.len()
        && (0..a.len()).any(|_| {
            b.rotate_left(1);
            alike(&a, &b)
        })
}
