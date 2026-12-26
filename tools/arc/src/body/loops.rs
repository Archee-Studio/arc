use std::collections::BTreeSet;

use arc_design::{Design, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, touch};

use crate::Cause;
use crate::Problem;
use crate::body::twice::gives;

const TOUCH: f64 = 0.2;
const GRID: u32 = 48;
const ROUND: u32 = 12;
const FAR: f64 = 1e5;

struct Ring {
    at: V3,
    way: V3,
}

fn ring(body: &Body) -> Option<Ring> {
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let bulk = |leaf: &Leaf| {
        let size = leaf.bounds.size();
        size.x * size.y * size.z
    };
    let leaf = solid.max_by(|a, b| bulk(a).total_cmp(&bulk(b)))?;
    let span = body.bounds()?;
    Some(Ring {
        at: V3::new(
            f64::midpoint(span.low.x, span.high.x),
            f64::midpoint(span.low.y, span.high.y),
            f64::midpoint(span.low.z, span.high.z),
        ),
        way: leaf.pose.x,
    })
}

fn inner(body: &Body, ring: &Ring) -> Vec<V3> {
    let reach = body.bounds().map_or(0.0, |span| span.size().size() / 2.0);
    let (u, v) = (ring.way.normal(), ring.way.cross(ring.way.normal()));
    let step = |i: u32| (f64::from(i) + 0.5).mul_add(2.0 * reach / f64::from(GRID), -reach);
    let spots = (0..GRID).flat_map(|i| (0..GRID).map(move |j| (step(i), step(j))));
    let spots = spots.map(|(a, b)| ring.at + u * a + v * b);
    let shut = |spot: &V3| {
        !body.contains(*spot)
            && (0..ROUND).all(|turn| {
                let (sin, cos) =
                    (std::f64::consts::TAU * f64::from(turn) / f64::from(ROUND)).sin_cos();
                body.blocks(*spot, u * cos + v * sin)
            })
    };
    spots.filter(shut).collect()
}

fn half(body: &Body, ring: &Ring, way: V3) -> Body {
    let outline = Outline::polygon(&[(-FAR, -FAR), (FAR, -FAR), (FAR, FAR), (-FAR, FAR)]);
    let shape = Shape::Extrude {
        outline,
        length: FAR,
    };
    let away = Leaf::new("", shape, Pose::new(ring.at, -way, way.normal())).hole();
    let mut kept = body.clone();
    kept.leaves.push(away);
    kept
}

fn grown(bodies: &[Body], start: usize, among: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut group = BTreeSet::from([start]);
    let mut open = vec![start];
    while let Some(now) = open.pop() {
        for other in among {
            let met = match (bodies.get(now), bodies.get(*other)) {
                (Some(a), Some(b)) if !group.contains(other) => touch(a, b, TOUCH),
                _ => false,
            };
            if met {
                group.insert(*other);
                open.push(*other);
            }
        }
    }
    group
}

fn groups(bodies: &[Body], among: &BTreeSet<usize>) -> Vec<BTreeSet<usize>> {
    let mut out: Vec<BTreeSet<usize>> = Vec::new();
    for one in among {
        if !out.iter().any(|group| group.contains(one)) {
            out.push(grown(bodies, *one, among));
        }
    }
    out
}

fn trapped(bodies: &[Body], index: usize, hard: &BTreeSet<usize>) -> Option<(usize, usize, usize)> {
    let body = bodies.get(index)?;
    let ring = ring(body)?;
    let spots = inner(body, &ring);
    let inside = |other: &usize| {
        let other = bodies.get(*other);
        other.is_some_and(|other| spots.iter().any(|spot| other.contains(*spot)))
    };
    let core: BTreeSet<usize> = hard
        .iter()
        .copied()
        .filter(|one| *one != index && inside(one))
        .collect();
    let rest: BTreeSet<usize> = hard
        .iter()
        .copied()
        .filter(|one| *one != index && !core.contains(one))
        .collect();
    let held = groups(bodies, &rest);
    for middle in groups(bodies, &core) {
        for outer in &held {
            let find = |way: V3| {
                middle.iter().find_map(|one| {
                    let near = half(bodies.get(*one)?, &ring, way);
                    let mut each = outer.iter().copied();
                    let met = |other: &usize| {
                        bodies
                            .get(*other)
                            .is_some_and(|other| touch(&near, other, TOUCH))
                    };
                    each.find(met).map(|other| (*one, other))
                })
            };
            if let Some(((through, low), (_, high))) = find(-ring.way).zip(find(ring.way)) {
                return Some((through, low, high));
            }
        }
    }
    None
}

pub(crate) fn loops(design: &Design, bodies: &[Body]) -> Vec<Problem> {
    let endless = |body: &Body| {
        let own = body.path.split('#').next().unwrap_or("");
        let node = design.root.walk().find(|node| node.path == own);
        node.and_then(|node| node.fact("endless"))
            .and_then(Value::flag)
            == Some(true)
    };
    let known: Vec<usize> = (0..bodies.len())
        .filter(|index| bodies.get(*index).is_some_and(endless))
        .collect();
    if known.is_empty() {
        return Vec::new();
    }
    let firm = |index: &usize| {
        bodies
            .get(*index)
            .is_some_and(|body| !gives(design, body) && !endless(body))
    };
    let hard: BTreeSet<usize> = (0..bodies.len()).filter(firm).collect();
    let name = |index: usize| bodies.get(index).map_or("", |body| body.path.as_str());
    let each = known.into_iter().filter_map(|index| {
        let (through, low, high) = trapped(bodies, index, &hard)?;
        let own = name(index).split('#').next().unwrap_or("");
        let (file, line) = design.line(own).unwrap_or((design.file.as_str(), 1));
        let ends = if low == high {
            format!("{} holds it on both sides", name(low))
        } else {
            format!("{} and {} hold it, one on each side, and are joined to each other", name(low), name(high))
        };
        Some(Problem {
            cause: Cause::Clash,
            file: file.to_owned(),
            line,
            at: own.to_owned(),
            message: format!("{} cannot come off: it runs round {}, and {ends}", name(index), name(through)),
            fix: "carry that part from one side only, so the loop slips off its free end; or choose a loop that is joined in place, and leave out `endless`".to_owned(),
        })
    });
    each.collect()
}
