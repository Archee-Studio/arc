use std::f64::consts::TAU;

use arc_design::{Bevel, Design, Node, Value, bevel};
use arc_solid::{Body, Box3, Leaf, Shape, V3};

use crate::ask::note::{Note, note};
use crate::show::land::{filled, number};
use crate::verify::under;

const NEAR: f64 = 0.02;
const SKIN: f64 = 0.05;
const TURNS: [f64; 7] = [0.03, 0.17, 0.31, 0.46, 0.6, 0.74, 0.89];
const CORE: [f64; 4] = [0.2, 0.45, 0.7, 0.9];
const BLEND: [f64; 5] = [0.2, 0.35, 0.5, 0.65, 0.8];
const PRESS: [&str; 9] = ["p", "r", "s", "t", "u", "v", "x", "y", "z"];
const SNUG: [&str; 3] = ["k", "m", "n"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Bar,
    Bore,
}

type Say = (String, &'static str);

#[derive(Clone, Copy)]
struct End {
    last: bool,
    chamfer: Option<Bevel>,
}

struct Stand<'d> {
    node: &'d Node,
    leaf: &'d Leaf,
    body: &'d Body,
    length: f64,
}

fn letters(node: &Node, name: &str, side: Side) -> Option<String> {
    let fit = node.fact(name)?.number()?.fit.clone()?;
    let own = |part: &&str| part.starts_with(char::is_uppercase) == (side == Side::Bore);
    let part = fit.split('/').find(own)?;
    let end = part.find(|c: char| c.is_ascii_digit())?;
    part.get(..end).map(str::to_ascii_lowercase)
}

fn size(node: &Node, name: &str) -> f64 {
    let value = node.fact(name).and_then(Value::number);
    value.map_or(0.0, |q| q.base)
}

impl Stand<'_> {
    fn held(&self, body: &Body, x: f64, r: f64) -> bool {
        TURNS.iter().any(|turn| {
            let (sin, cos) = (turn * TAU).sin_cos();
            let at = V3::new(x, r * cos, r * sin);
            body.contains(self.leaf.pose.apply(at))
        })
    }

    fn at(&self, end: End, inward: f64) -> f64 {
        if end.last {
            self.length - inward
        } else {
            inward
        }
    }

    fn ends(&self) -> [End; 2] {
        [("start_chamfer", false), ("end_chamfer", true)].map(|(name, last)| {
            let cut = self.node.fact(name).and_then(bevel);
            End {
                last,
                chamfer: cut.filter(|cut| cut.along > NEAR),
            }
        })
    }

    fn open(&self, end: End, r: f64) -> bool {
        let beyond = self.at(end, -NEAR);
        !self.held(self.body, beyond, r + SKIN) && !self.held(self.body, beyond, r - SKIN)
    }

    fn free(&self, end: End, r: f64) -> bool {
        let beyond = self.at(end, -NEAR);
        CORE.iter()
            .all(|part| !self.held(self.body, beyond, r * part))
    }

    fn lead(&self, name: &str, side: Side) -> Option<Say> {
        let hole = side == Side::Bore;
        let class = letters(self.node, name, side)?;
        let r = size(self.node, name) / 2.0;
        let press = PRESS.contains(&class.as_str());
        if !press && (hole || !SNUG.contains(&class.as_str())) {
            return None;
        }
        let ends = self.ends().into_iter();
        let open = ends.filter(|end| self.open(*end, r) && (press || self.free(*end, r)));
        let open: Vec<End> = open.collect();
        let skin = if hole { r + NEAR } else { r - NEAR };
        let sharp = |end: &End| self.held(self.body, self.at(*end, NEAR / 4.0), skin);
        if open.is_empty() || !open.iter().all(sharp) {
            return None;
        }
        Some(if hole {
            (
                format!(
                    "this {} bore is a press fit with a sharp mouth: the part starts crooked and shaves the edge",
                    class.to_ascii_uppercase()
                ),
                "add a lead-in at the mouth, such as start_chamfer = [3 mm, 15 deg] on the cut or start_mouth on a tube",
            )
        } else {
            (
                format!(
                    "this {class} seat goes into its bore with a sharp end: it starts crooked and shaves the bore"
                ),
                "add a lead-in, such as end_chamfer = 1 mm, or [3 mm, 15 deg] for a press fit",
            )
        })
    }

    fn notch(&self, end: End, r: f64) -> Option<Say> {
        let cut = end.chamfer?;
        let beyond = self.at(end, -NEAR);
        if self.held(self.body, beyond, r + SKIN) {
            return Some((
                format!(
                    "the {} mm chamfer lies against a shoulder and cuts a groove there",
                    number(cut.along)
                ),
                "take it off this end, or use a fillet or `undercut` from std/undercut",
            ));
        }
        let step = self.held(self.body, beyond, r - cut.deep + SKIN);
        step.then(|| {
            (
                format!(
                    "the chamfer goes {} mm deep, more than the step to the next diameter, and leaves a groove",
                    number(cut.deep)
                ),
                "make the chamfer smaller than the step",
            )
        })
    }

    fn local(&self, leaf: &Leaf) -> Box3 {
        let pose = self.leaf.pose.inverse().then(&leaf.pose);
        leaf.shape.bounds().moved(&pose)
    }

    fn slot(&self, end: End, r: f64) -> Option<Say> {
        let cut = end.chamfer?;
        let inside = |leaf: &Leaf| {
            let Box3 { low, high } = self.local(leaf);
            let (gap, deep) = if end.last {
                (self.length - high.x, self.length - low.x)
            } else {
                (low.x, high.x)
            };
            let reach = [low.y.abs(), high.y.abs(), low.z.abs(), high.z.abs()];
            let out = reach.iter().fold(0.0_f64, |out, size| out.max(*size));
            let wide = (high.y - low.y).min(high.z - low.z);
            gap > NEAR
                && gap < cut.along - NEAR
                && deep > cut.along
                && out > r - cut.deep
                && wide < 2.0 * r
                && !under(&leaf.path, &self.node.path)
        };
        let mut cuts = self.body.leaves.iter().filter(|leaf| leaf.cut);
        let found = cuts.any(|leaf| matches!(leaf.shape, Shape::Extrude { .. }) && inside(leaf));
        found.then_some((
            "a slot starts inside the chamfer, so its end wall has a broken edge".to_owned(),
            "move the slot away from the end, or run it out through the end",
        ))
    }

    fn coaxial(&self, leaf: &Leaf) -> bool {
        let pose = self.leaf.pose.inverse().then(&leaf.pose);
        pose.x.x.abs() > 1.0 - 1e-6 && pose.at.y.hypot(pose.at.z) < NEAR
    }

    fn seal(&self, end: End, r: f64, seals: &[&Leaf]) -> Option<Say> {
        let cut = end.chamfer?;
        let runs = |leaf: &Leaf| {
            let points = leaf.shape.outline().vertices.iter();
            let Some(lip) = points.min_by(|a, b| a.y.total_cmp(&b.y)) else {
                return false;
            };
            let spot = self.leaf.pose.undo(leaf.pose.apply(V3::X * lip.x)).x;
            let gap = if end.last { self.length - spot } else { spot };
            (lip.y - r).abs() < 0.5 && gap > -NEAR && gap < cut.along - NEAR
        };
        let found = seals.iter().any(|leaf| self.coaxial(leaf) && runs(leaf));
        found.then_some((
            "the lip of the seal runs on the chamfer, so it leaks".to_owned(),
            "move the seal onto the full diameter, or make the chamfer shorter",
        ))
    }

    fn rides(&self, end: End, r: f64, bodies: &[Body]) -> Option<Say> {
        let name = if end.last {
            "end_fillet"
        } else {
            "start_fillet"
        };
        let fillet = size(self.node, name);
        if fillet < NEAR || !self.held(self.body, self.at(end, -NEAR), r + fillet) {
            return None;
        }
        let met = |body: &Body| {
            BLEND.iter().any(|part| {
                let (sin, cos) = (part * TAU / 4.0).sin_cos();
                let reach = fillet + SKIN / 2.0;
                let x = self.at(end, reach.mul_add(-cos, fillet));
                self.held(body, x, reach.mul_add(-sin, r + fillet))
            })
        };
        let mate = bodies.iter().find(|body| {
            let sits = |leaf: &Leaf| !leaf.cut && self.coaxial(leaf);
            !std::ptr::eq(*body, self.body) && body.leaves.iter().any(sits) && met(body)
        })?;
        Some((
            format!(
                "its {} mm fillet is larger than the edge of `{}` on it, so that part rides on the fillet and never meets the shoulder",
                number(fillet),
                mate.path
            ),
            "make the fillet smaller than the chamfer of the part on it, or use `undercut` from std/undercut",
        ))
    }
}

fn seals<'b>(design: &Design, bodies: &'b [Body]) -> Vec<&'b Leaf> {
    let seal = |node: &&Node| node.fact("runs_on").is_some();
    let nodes: Vec<&Node> = design.root.walk().filter(seal).collect();
    let leaves = bodies.iter().flat_map(|body| &body.leaves);
    leaves
        .filter(|leaf| nodes.iter().any(|node| under(&leaf.path, &node.path)))
        .collect()
}

fn relief(node: &Node, bodies: &[Body]) -> Option<Say> {
    let shape = node.nodes.iter().find(|cut| cut.solid)?;
    let found = bodies.iter().find_map(|body| {
        let mut leaves = body.leaves.iter();
        let leaf = leaves.find(|leaf| leaf.path == shape.path)?;
        Some((body, leaf))
    });
    let (body, leaf) = found?;
    let solid = filled(body);
    let step = size(node, "d") / 2.0 + SKIN;
    let held = TURNS.iter().any(|turn| {
        let (sin, cos) = (turn * TAU).sin_cos();
        solid.contains(leaf.pose.apply(V3::new(-NEAR, step * cos, step * sin)))
    });
    (!held).then(|| {
        (
            "this undercut does not start at a shoulder face".to_owned(),
            "join its first cut on the face, as `join relief.runout on collar.start`",
        )
    })
}

pub(crate) fn edges(design: &Design, bodies: &[Body], out: &mut Vec<Note>) {
    let seals = seals(design, bodies);
    for node in design
        .root
        .walk()
        .filter(|node| node.fact("at_shoulder").is_some())
    {
        let said = relief(node, bodies).into_iter();
        out.extend(said.map(|(message, fix)| note(design, &node.path, message, fix)));
    }
    let round = |node: &&Node| node.solid && matches!(node.of.as_str(), "cylinder" | "tube");
    for node in design.root.walk().filter(round) {
        let line = design.line(&node.path);
        if line.is_none_or(|(file, _)| file.starts_with("std/")) {
            continue;
        }
        let found = bodies.iter().find_map(|body| {
            let mut leaves = body.leaves.iter();
            let leaf = leaves.find(|leaf| leaf.path == node.path)?;
            Some((body, leaf))
        });
        let Some((body, leaf)) = found else { continue };
        let stand = Stand {
            node,
            leaf,
            body,
            length: size(node, "length"),
        };
        let r = size(node, "d") / 2.0;
        let side = if node.cut { Side::Bore } else { Side::Bar };
        let mut said = vec![stand.lead("d", side), stand.lead("bore", Side::Bore)];
        for end in stand.ends().into_iter().filter(|_| !node.cut) {
            said.extend([
                stand.notch(end, r),
                stand.slot(end, r),
                stand.seal(end, r, &seals),
                stand.rides(end, r, bodies),
            ]);
        }
        let said = said.into_iter().flatten();
        out.extend(said.map(|(message, fix)| note(design, &node.path, message, fix)));
    }
}
