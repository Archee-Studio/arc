mod lay;
mod tell;

use std::f64::consts::TAU;

use arc_design::{Design, Node};
use arc_solid::{Body, Box3, Leaf, Shape, V3};
use serde::Serialize;

use crate::body::meet::{Piece, pieces};
use crate::body::seat::{Seat, fresh, level};
use crate::verify::under;
use lay::Ties;
pub(crate) use tell::show;

const NEAR: f64 = 0.01;
const WAYS: [V3; 3] = [V3::X, V3::Y, V3::Z];
const SIDES: [(&str, &str); 3] = [("left", "right"), ("front", "back"), ("bottom", "top")];
const AXES: [&str; 3] = ["x", "y", "z"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Hole,
    Cut,
    Solid,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Edge {
    pub(crate) side: &'static str,
    pub(crate) away: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Landed {
    #[serde(skip)]
    pub(crate) path: String,
    #[serde(skip)]
    pub(crate) landed: String,
    pub(crate) kind: Kind,
    pub(crate) copies: usize,
    pub(crate) host: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) seen: Option<String>,
    pub(crate) meets: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) d: Option<f64>,
    pub(crate) way: [f64; 3],
    pub(crate) spots: Vec<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) low: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) high: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) edges: Vec<Edge>,
    pub(crate) depth: f64,
    pub(crate) thick: f64,
    pub(crate) through: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) touches: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) clear: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) join: Option<String>,
    pub(crate) place: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) off: Option<String>,
}

pub(crate) struct Bore<'b> {
    pub(crate) leaf: &'b Leaf,
    pub(crate) from: V3,
    pub(crate) way: V3,
    pub(crate) long: f64,
    pub(crate) r: f64,
}

fn tidy(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0 + 0.0
}

pub(crate) fn number(value: f64) -> String {
    let text = format!("{:.2}", value + 0.0);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

fn row(p: V3) -> [f64; 3] {
    [tidy(p.x), tidy(p.y), tidy(p.z)]
}

pub(crate) fn filled(body: &Body) -> Body {
    Body {
        path: body.path.clone(),
        leaves: body
            .leaves
            .iter()
            .filter(|leaf| !leaf.cut)
            .cloned()
            .collect(),
    }
}

pub(crate) fn bore<'b>(leaf: &'b Leaf, solid: &Body) -> Option<Bore<'b>> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    let ((low, inner), (high, r)) = outline.bounds();
    if *sweep < TAU || inner > NEAR {
        return None;
    }
    let way = leaf.pose.x;
    let (a, b) = (leaf.pose.apply(V3::X * low), leaf.pose.apply(V3::X * high));
    let closed = |from: V3, way: V3| solid.spans(from, way).iter().any(|(a, _)| *a < NEAR);
    let turned = closed(a, -way) && !closed(b, way);
    Some(Bore {
        leaf,
        from: if turned { b } else { a },
        way: if turned { -way } else { way },
        long: high - low,
        r,
    })
}

impl Bore<'_> {
    pub(crate) fn met(&self, body: &Body) -> f64 {
        let spans = body.spans(self.from, self.way);
        let own = spans.iter().map(|(a, b)| b.min(self.long) - a.max(0.0));
        own.filter(|long| *long > NEAR).sum()
    }

    pub(crate) fn run(&self, solid: &Body) -> Option<(f64, f64)> {
        let mut spans = solid.spans(self.from, self.way).into_iter();
        spans.find(|(a, b)| b.min(self.long) - a.max(0.0) > NEAR)
    }

    pub(crate) fn heart(&self, solid: &Body) -> Option<V3> {
        let (a, b) = self.run(solid)?;
        let (a, b) = (a.max(0.0), b.min(self.long));
        Some(self.from + self.way * f64::midpoint(a, b))
    }
}

pub(crate) fn room(solid: &Body, from: V3, way: V3) -> f64 {
    let spans = solid.spans(from, way);
    let held = spans.iter().find(|(a, b)| *a < NEAR && *b > 0.0);
    held.map_or(0.0, |(_, b)| *b)
}

pub(crate) fn features(root: &Node) -> Vec<&Node> {
    root.walk().filter(|node| node.host.is_some()).collect()
}

fn short(path: &str, root: &str) -> String {
    path.strip_prefix(root)
        .map_or(path, |rest| rest.trim_start_matches('.'))
        .to_owned()
}

struct Lay<'b> {
    pieces: &'b [Piece],
    top: &'b Node,
    body: &'b Body,
    solid: Body,
    low: V3,
    root: &'b str,
}

impl Lay<'_> {
    fn name(&self, path: &str) -> String {
        let name = short(path, &self.body.path);
        if name.is_empty() {
            short(path, self.root)
        } else {
            name
        }
    }

    fn meets(&self, hit: impl Fn(&Leaf) -> bool) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for leaf in self.solid.leaves.iter().filter(|leaf| hit(leaf)) {
            let name = self.name(&leaf.path);
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    fn hole(&self, node: &Node, bores: &[Bore<'_>]) -> Option<Landed> {
        let first = bores.first()?;
        let met = |leaf: &Leaf| {
            let lone = Body {
                path: String::new(),
                leaves: vec![leaf.clone()],
            };
            bores.iter().any(|bore| bore.met(&lone) > NEAR)
        };
        let mut edges: Vec<Edge> = Vec::new();
        for (way, (low, high)) in WAYS.iter().zip(SIDES) {
            if way.dot(first.way).abs() > NEAR {
                continue;
            }
            for (way, side) in [(-*way, low), (*way, high)] {
                let away = bores.iter().filter_map(|bore| {
                    let from = bore.heart(&self.solid)?;
                    Some(room(&self.solid, from, way))
                });
                if let Some(away) = away.reduce(f64::min) {
                    edges.push(Edge {
                        side,
                        away: tidy(away),
                    });
                }
            }
        }
        let run = bores.iter().find_map(|bore| bore.run(&self.solid));
        let (a, b) = run.unwrap_or_default();
        let open = || {
            let rest = self.body.leaves.iter();
            let rest = rest.filter(|leaf| !leaf.cut || !under(&leaf.path, &node.path));
            let rest = Body {
                path: String::new(),
                leaves: rest.cloned().collect(),
            };
            let each = |bore: &Bore<'_>| bore.run(&rest).filter(|(_, b)| *b < bore.long + NEAR);
            bores.iter().map(each).collect::<Option<Vec<_>>>()
        };
        let beyond = run.is_some_and(|(_, b)| b > first.long + NEAR);
        let opened = beyond
            .then(open)
            .flatten()
            .and_then(|runs| runs.first().copied());
        let (a, b) = opened.unwrap_or((a, b));
        let into = b.min(first.long) - a.max(0.0);
        let at = |bore: &Bore<'_>| {
            let start = bore.run(&self.solid).map_or(0.0, |(a, _)| a.max(0.0));
            row(bore.from + bore.way * start - self.low)
        };
        let seat = self.bored(node, bores);
        let off = seat.as_ref().and_then(Seat::off);
        let place = seat.as_ref().map_or_else(String::new, Seat::words);
        let join = seat.filter(|_| level(self.top, &node.path));
        Some(Landed {
            touches: Vec::new(),
            clear: Vec::new(),
            join: join.and_then(|seat| seat.join()),
            place,
            off,
            path: node.path.clone(),
            landed: self.name(&node.path),
            kind: Kind::Hole,
            copies: bores.len(),
            host: self.name(node.host.as_deref().unwrap_or("")),
            seen: None,
            meets: self.meets(met),
            d: Some(tidy(2.0 * first.r)),
            way: row(first.way),
            spots: bores.iter().map(at).collect(),
            low: None,
            high: None,
            edges,
            depth: tidy(into.max(0.0)),
            thick: tidy(b - a),
            through: run.is_some() && b < first.long + NEAR,
        })
    }

    fn other(&self, node: &Node, leaves: &[&Leaf], kind: Kind) -> Option<Landed> {
        let first = leaves.first()?;
        let each = leaves.iter().filter(|leaf| leaf.path == first.path);
        let around = leaves
            .iter()
            .map(|leaf| leaf.bounds)
            .reduce(|a, b| a.joined(&b))?;
        let size = around.size();
        let way = first.pose.x;
        let touch = |leaf: &Leaf| {
            let gap = |a: &Box3, b: &Box3| {
                let gap = |way: &V3| {
                    (a.low.dot(*way) - b.high.dot(*way)).max(b.low.dot(*way) - a.high.dot(*way))
                };
                WAYS.iter().map(gap).fold(f64::MIN, f64::max)
            };
            let own = leaves.iter().any(|own| own.path == leaf.path);
            let near = leaves
                .iter()
                .any(|own| gap(&own.bounds, &leaf.bounds) < -NEAR);
            !own && near
        };
        let (ties, seat) = if kind == Kind::Solid {
            self.stood(node)
        } else {
            (Ties::default(), self.sunk(node, leaves))
        };
        let off = seat.as_ref().and_then(Seat::off);
        let place = seat.as_ref().map_or_else(String::new, Seat::words);
        let join = seat.filter(|_| level(self.top, &node.path) && fresh(node));
        Some(Landed {
            touches: ties.touches,
            clear: ties.clear,
            join: join.and_then(|seat| seat.join()),
            place,
            off,
            path: node.path.clone(),
            landed: self.name(&node.path),
            kind,
            copies: each.clone().count(),
            host: node
                .host
                .as_deref()
                .map_or_else(String::new, |host| self.name(host)),
            seen: node
                .fact("view")
                .and_then(|view| view.text())
                .map(str::to_owned),
            meets: if kind == Kind::Cut {
                self.meets(touch)
            } else {
                Vec::new()
            },
            d: None,
            way: row(way),
            spots: each.map(|leaf| row(leaf.bounds.low - self.low)).collect(),
            low: Some(row(around.low - self.low)),
            high: Some(row(around.high - self.low)),
            edges: Vec::new(),
            depth: tidy(
                WAYS.map(|axis| axis.dot(size) * axis.dot(way).abs())
                    .iter()
                    .sum(),
            ),
            thick: 0.0,
            through: false,
        })
    }
}

pub(crate) fn landed(design: &Design, bodies: &[Body], within: &str) -> Vec<Landed> {
    let mut out = Vec::new();
    for body in bodies {
        let solid = filled(body);
        let Some(reach) = body.bounds() else { continue };
        let pieces = pieces(&design.root, body);
        let lay = Lay {
            pieces: &pieces,
            top: &design.root,
            body,
            solid,
            low: reach.low,
            root: &design.root.path,
        };
        for node in design.root.walk() {
            if !under(&node.path, within) && !under(&body.path, within) {
                continue;
            }
            let own = body
                .leaves
                .iter()
                .filter(|leaf| !leaf.fill && under(&leaf.path, &node.path));
            let own: Vec<&Leaf> = own.collect();
            let solids = own.iter().filter(|leaf| !leaf.cut).count();
            let plain = node.solid && !node.cut;
            let shown = plain || node.host.is_some() && solids < lay.solid.leaves.len();
            if own.is_empty() || !shown {
                continue;
            }
            let cuts: Vec<&Leaf> = own.iter().copied().filter(|leaf| leaf.cut).collect();
            if cuts.len() < own.len() {
                let solids: Vec<&Leaf> = own.into_iter().filter(|leaf| !leaf.cut).collect();
                out.extend(lay.other(node, &solids, Kind::Solid));
                continue;
            }
            let bores = cuts.iter().filter_map(|leaf| bore(leaf, &lay.solid));
            let bores: Vec<Bore<'_>> = bores.collect();
            let last = bores.last().map(|bore| bore.leaf.path.as_str());
            let deep = bores
                .into_iter()
                .filter(|bore| Some(bore.leaf.path.as_str()) == last);
            let deep: Vec<Bore<'_>> = deep.collect();
            let next = if deep.is_empty() {
                lay.other(node, &cuts, Kind::Cut)
            } else {
                lay.hole(node, &deep)
            };
            let twin = |one: &Landed, next: &Landed| {
                next.landed.starts_with(&format!("{}.", one.landed))
                    && (one.d, &one.spots) == (next.d, &next.spots)
            };
            out.extend(next.filter(|next| !out.iter().any(|one| twin(one, next))));
        }
    }
    out
}

pub(crate) fn toward(way: [f64; 3]) -> String {
    for ((value, (low, high)), axis) in way.iter().zip(SIDES).zip(AXES) {
        if *value > 1.0 - 1e-6 {
            return format!("{low} to {high} (+{axis})");
        }
        if *value < 1e-6 - 1.0 {
            return format!("{high} to {low} (-{axis})");
        }
    }
    let [x, y, z] = way.map(number);
    format!("along [{x}, {y}, {z}]")
}
