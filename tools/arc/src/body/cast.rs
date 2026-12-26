use arc_design::{Design, Node, Value};
use arc_solid::{Body, Leaf, Shape, V3};

use crate::Cause;
use crate::Problem;
use crate::body::face::faces;
use crate::body::seat::size;
use crate::body::twice::place;
use crate::gap::unchecked::{Skip, Unchecked, skip};

const GRIDS: [usize; 2] = [40, 160];
const SKIN: f64 = 0.01;
const LEAST: f64 = 0.5;
const ROUND: usize = 24;
const ALONG: usize = 5;

struct Gap {
    from: f64,
    to: f64,
    out: bool,
    root: usize,
}

fn top(gaps: &[Gap], mut at: usize) -> usize {
    while let Some(gap) = gaps.get(at).filter(|gap| gap.root != at) {
        at = gap.root;
    }
    at
}

fn joined(gaps: &mut [Gap], one: usize, two: usize) {
    let (one, two) = (top(gaps, one), top(gaps, two));
    let (low, high) = (one.min(two), one.max(two));
    let out = [low, high]
        .iter()
        .any(|at| gaps.get(*at).is_some_and(|gap| gap.out));
    if let Some(gap) = gaps.get_mut(high) {
        gap.root = low;
    }
    if let Some(gap) = gaps.get_mut(low) {
        gap.out = out;
    }
}

fn middle(low: f64, high: f64, index: usize, count: usize) -> f64 {
    let whole = |n: usize| u32::try_from(n).map_or(0.0, f64::from);
    (high - low).mul_add((whole(index) + 0.5) / whole(count), low)
}

fn shut(body: &Body, count: usize) -> Option<V3> {
    let span = body.bounds()?;
    let whole = span.size();
    let cells = u32::try_from(count).map_or(1.0, f64::from);
    let pad = V3::new(0.0, 2.0 * whole.y / cells, 2.0 * whole.z / cells);
    let (low, high) = (span.low - pad, span.high + pad);
    let mut gaps: Vec<Gap> = Vec::new();
    let mut spots: Vec<V3> = Vec::new();
    let mut last: Vec<std::ops::Range<usize>> = vec![0..0; count];
    for i in 0..count {
        let mut beside = 0..0;
        for j in 0..count {
            let from = V3::new(
                low.x - 1.0,
                middle(low.y, high.y, i, count),
                middle(low.z, high.z, j, count),
            );
            let start = gaps.len();
            let mut at = 0.0;
            let mut push = |from_x: f64, to: f64, out: bool| {
                if to - from_x > SKIN {
                    let root = gaps.len();
                    gaps.push(Gap {
                        from: from_x,
                        to,
                        out,
                        root,
                    });
                    spots.push(from + V3::X * f64::midpoint(from_x, to));
                }
            };
            let end = high.x - low.x + 2.0;
            for (a, b) in body.spans(from, V3::X) {
                push(at, a, at <= 0.0);
                at = b.max(at);
            }
            push(at, end, true);
            let own = start..gaps.len();
            let above = last.get(j).cloned().unwrap_or(0..0);
            for one in own.clone() {
                for two in above.clone().chain(beside.clone()) {
                    let meets = matches!((gaps.get(one), gaps.get(two)), (Some(a), Some(b)) if a.from < b.to && b.from < a.to);
                    if meets {
                        joined(&mut gaps, one, two);
                    }
                }
            }
            if let Some(slot) = last.get_mut(j) {
                *slot = own.clone();
            }
            beside = own;
        }
    }
    let mut wide: Vec<(f64, usize)> = Vec::new();
    for at in 0..gaps.len() {
        let root = top(&gaps, at);
        let Some(gap) = gaps.get(at) else { continue };
        if gaps.get(root).is_some_and(|gap| !gap.out) {
            wide.push((gap.to - gap.from, at));
        }
    }
    let best = wide.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    (best.0 > LEAST).then(|| spots.get(best.1).copied())?
}

fn round(leaf: &Leaf) -> Vec<(V3, V3)> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return Vec::new();
    };
    let level = outline.edges().filter(|edge| {
        edge.bulge.abs() < 1e-9 && (edge.a.1 - edge.b.1).abs() < 1e-9 && edge.a.1 > SKIN
    });
    let each = level.flat_map(|edge| {
        (0..ROUND)
            .flat_map(move |i| (0..ALONG).map(move |j| (i, edge.at(middle(0.0, 1.0, j, ALONG)))))
    });
    let each = each.flat_map(|(i, (x, r))| {
        let (sin, cos) = middle(0.0, *sweep, i, ROUND).sin_cos();
        let out = V3::new(0.0, cos, sin);
        let spot = leaf.pose.apply(V3::new(x, 0.0, 0.0) + out * r);
        let way = leaf.pose.turn(out);
        [(spot, way), (spot, -way)]
    });
    each.collect()
}

fn thinnest(body: &Body) -> Option<(f64, V3)> {
    let flat = faces(body).into_iter();
    let flat = flat.flat_map(|face| face.points.into_iter().map(move |spot| (spot, face.way)));
    let each = flat.chain(body.leaves.iter().flat_map(round));
    let each = each.filter(|(spot, way)| {
        !body.contains(*spot + *way * SKIN) && body.contains(*spot - *way * SKIN)
    });
    let each = each.filter_map(|(spot, way)| {
        let spans = body.spans(spot + way * SKIN, -way);
        let (from, to) = spans.into_iter().find(|(_, to)| *to > SKIN)?;
        Some((to - from, spot))
    });
    each.min_by(|a, b| a.0.total_cmp(&b.0))
}

pub(crate) fn cast(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Unchecked>) {
    let (mut faults, mut open): (Vec<Problem>, Vec<Unchecked>) = (Vec::new(), Vec::new());
    let mut seen: Vec<&str> = Vec::new();
    for body in bodies {
        let own = body.path.split('#').next().unwrap_or("");
        let node = design.root.walk().find(|node| node.path == own);
        let made = |node: &&Node| node.hint("cad", "kind").and_then(Value::text) == Some("cast");
        let Some(node) = node.filter(made).filter(|_| !seen.contains(&own)) else {
            continue;
        };
        seen.push(own);
        let (file, line) = design.line(own).unwrap_or((design.file.as_str(), 1));
        let mut fault = |message: String, fix: &str| {
            faults.push(Problem {
                cause: Cause::Check,
                file: file.to_owned(),
                line,
                at: own.to_owned(),
                message,
                fix: fix.to_owned(),
            });
        };
        let hollow = GRIDS.iter().try_fold(V3::X, |_, count| shut(body, *count));
        if let Some(at) = hollow {
            fault(
                format!(
                    "{own} is cast with a closed hollow near {}: the sand of its core cannot come out",
                    place(at)
                ),
                "open the hollow with a hole for the core, fill it, or make the part from two pieces",
            );
        }
        match (
            node.fact("least_wall").and_then(Value::number),
            thinnest(body),
        ) {
            (Some(least), Some((wall, at))) if wall < least.base - SKIN => fault(
                format!(
                    "{own} is {} mm thick near {}, below its `least_wall` of {} mm",
                    size(wall),
                    place(at),
                    size(least.base)
                ),
                "make that wall thicker or move the hole beside it; `least_wall` comes from your foundry, for the metal and the size of the part",
            ),
            (None, _) => open.push(skip(
                Skip::Judged,
                own,
                "cast walls: say the thinnest your foundry pours, `least_wall = 6 mm`",
            )),
            _ => {}
        }
        let words = if node.hint("cad", "cast").and_then(Value::text).is_some() {
            "sudden changes of wall; draft and corner radii are only what `cad.cast` says, not measured"
        } else {
            "sudden changes of wall, draft and corner radii: say the last two, `cad = { cast = \"R5, draft 2\" }`"
        };
        open.push(skip(Skip::Never, own, words));
    }
    (faults, open)
}
