use arc_design::{Design, Node, Value};
use arc_solid::{Body, Box3, Leaf, V3, overlap};

use super::turned_span;
use crate::ask::note::{base_path, note};
use crate::folder::record::{Cause, Problem};
use crate::verify::under;

const WET: f64 = 1.0;
const TOUCH: f64 = 2.0;
const SHARED: f64 = 0.05;
const SQUARE: f64 = 0.1;
const FIX: &str = "raise the oil, make the wheel of this pair larger, or put a part that says `brings = \"oil\"` against it, such as oil_wheel of std/lubricate";

struct Bath {
    room: Box3,
    up: V3,
    low: f64,
}

struct Disc {
    path: String,
    at: V3,
    axis: V3,
    half: f64,
    r: f64,
    bounds: Box3,
    body: Body,
}

impl Disc {
    fn of(leaf: &Leaf) -> Option<Self> {
        let (lo, hi, _, r) = turned_span(leaf)?;
        Some(Self {
            path: base_path(&leaf.path).to_owned(),
            at: leaf.pose.apply(V3::X * f64::midpoint(lo, hi)),
            axis: leaf.pose.x.unit(),
            half: (hi - lo) / 2.0,
            r,
            bounds: leaf.bounds,
            body: Body {
                path: leaf.path.clone(),
                leaves: vec![leaf.clone()],
            },
        })
    }

    fn lowest(&self, up: V3) -> f64 {
        let along = self.axis.dot(up).abs().min(1.0);
        let across = along.mul_add(-along, 1.0).max(0.0).sqrt();
        self.at.dot(up) - self.r * across - self.half * along
    }

    fn apart(&self, other: &Self) -> f64 {
        let gap = other.at - self.at;
        let square = self.axis.cross(other.axis);
        if square.size() < SQUARE {
            (gap - self.axis * gap.dot(self.axis)).size()
        } else {
            gap.dot(square.unit()).abs()
        }
    }

    fn beside(&self, other: &Self) -> bool {
        let gap = other.at - self.at;
        let reach = |disc: &Self, spare: f64| gap.dot(disc.axis).abs() < disc.half + spare;
        if self.axis.cross(other.axis).size() < SQUARE {
            reach(self, other.half)
        } else {
            reach(self, other.r) && reach(other, self.r)
        }
    }

    fn meshes(&self, other: &Self) -> bool {
        self.bounds.meets(&other.bounds, 0.0) && overlap(&self.body, &other.body, SHARED).is_some()
    }

    fn rolls_on(&self, other: &Self) -> bool {
        (self.r + other.r - self.apart(other)).abs() < TOUCH && self.beside(other)
    }
}

fn toothed(node: &Node) -> bool {
    matches!(
        node.hint("cad", "kind").and_then(Value::text),
        Some("toothed" | "worm" | "worm wheel" | "bevel")
    )
}

fn number(value: &Value, name: &str) -> Option<f64> {
    value.field(name)?.number().map(|size| size.base)
}

fn bath(root: &Node, owner: &Node, value: &Value, bodies: &[Body]) -> Option<Bath> {
    let of = value.field("of").and_then(Value::text)?;
    let room = [&owner.path, &root.path].into_iter().find_map(|from| {
        let path = format!("{from}.{of}");
        bodies
            .iter()
            .flat_map(|body| &body.leaves)
            .filter(|leaf| under(base_path(&leaf.path), &path))
            .map(|leaf| leaf.bounds)
            .reduce(|a, b| a.joined(&b))
    })?;
    Some(Bath {
        room,
        up: super::fluid::parse_up(value.field("up")),
        low: number(value, "low").or_else(|| number(value, "high"))?,
    })
}

fn baths(root: &Node, bodies: &[Body]) -> Vec<Bath> {
    let mut out = Vec::new();
    for owner in root.walk() {
        let media = match owner.hint("cad", "medium") {
            Some(Value::List(items)) => items.as_slice(),
            Some(one) => std::slice::from_ref(one),
            None => &[],
        };
        let oily = |value: &&Value| value.field("kind").and_then(Value::text) == Some("oil");
        let asked = media.iter().filter(oily).chain(owner.hint("cad", "oil"));
        out.extend(asked.filter_map(|value| bath(root, owner, value, bodies)));
    }
    out
}

fn widest(node: &Node, body: &Body) -> Option<Disc> {
    let own = |leaf: &&Leaf| !leaf.cut && under(base_path(&leaf.path), &node.path);
    let discs = body.leaves.iter().filter(own).filter_map(Disc::of);
    discs.max_by(|a, b| a.r.total_cmp(&b.r))
}

fn discs(root: &Node, bodies: &[Body], asked: &dyn Fn(&Node) -> bool) -> Vec<Disc> {
    let nodes: Vec<&Node> = root.walk().filter(|node| asked(node)).collect();
    let inner = |node: &&&Node| {
        !nodes
            .iter()
            .any(|other| other.path != node.path && under(&other.path, &node.path))
    };
    let found = nodes.iter().filter(inner);
    found
        .flat_map(|node| bodies.iter().filter_map(|body| widest(node, body)))
        .collect()
}

fn feeds(feeder: &Disc, wheel: &Disc, bath: &Bath) -> bool {
    feeder.lowest(bath.up) < bath.low - WET && feeder.rolls_on(wheel)
}

pub(crate) fn dry(design: &Design, bodies: &[Body]) -> Vec<Problem> {
    let baths = baths(&design.root, bodies);
    if baths.is_empty() {
        return Vec::new();
    }
    let wheels = discs(&design.root, bodies, &toothed);
    let feeders = discs(&design.root, bodies, &|node| {
        node.fact("brings").and_then(Value::text) == Some("oil")
    });
    let mut out = Vec::new();
    for bath in &baths {
        let inside = |disc: &Disc| disc.bounds.meets(&bath.room, 0.0);
        for (index, one) in wheels.iter().enumerate() {
            let mates = wheels.iter().skip(index + 1);
            for other in mates.filter(|two| (inside(one) || inside(two)) && one.meshes(two)) {
                let above = one.lowest(bath.up).min(other.lowest(bath.up)) - bath.low;
                let fed = feeders
                    .iter()
                    .any(|feeder| feeds(feeder, one, bath) || feeds(feeder, other, bath));
                if above <= -WET || fed {
                    continue;
                }
                let told = note(
                    design,
                    &one.path,
                    format!(
                        "the teeth of {} and {} get no oil: at the low mark the lower of the two ends {:.1} mm {} the oil",
                        one.path,
                        other.path,
                        above.abs(),
                        if above > 0.0 { "above" } else { "into" },
                    ),
                    FIX,
                );
                out.push(Problem {
                    cause: Cause::Check,
                    file: told.file,
                    line: told.line,
                    at: told.at,
                    message: told.message,
                    fix: told.fix.to_owned(),
                });
            }
        }
    }
    out
}
