use std::f64::consts::TAU;

use arc_design::{Design, Node, Rim};
use arc_solid::{Body, Leaf, Shape, V3};

use crate::Cause;
use crate::Problem;
use crate::ask::note::{Note, base_path, note};
use crate::body::seat::size;
use crate::verify::under;

const NEAR: f64 = 0.01;
const RIM: u32 = 72;
const SLIP: u32 = 7;
const HALF: u32 = 36;
const HALVES: u32 = 2;
const DEPTHS: u32 = 5;
const THIN: f64 = 1.0;
const SHARE: f64 = 0.1;
const LOCAL: f64 = 3.0;
const FAR: f64 = 2.0;

struct Bore<'b> {
    leaf: &'b Leaf,
    low: f64,
    long: f64,
    r: f64,
    band: (f64, f64),
}

fn bore(leaf: &Leaf) -> Option<Bore<'_>> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    let ((low, inner), (high, _)) = outline.bounds();
    let (from, to) = outline.band()?;
    (*sweep >= TAU && inner <= NEAR && from.1 >= 2.0 * NEAR).then_some(Bore {
        leaf,
        low,
        long: high - low,
        r: from.1,
        band: (from.0.min(to.0), from.0.max(to.0)),
    })
}

impl Bore<'_> {
    fn way(&self, step: u32) -> V3 {
        let (sin, cos) = (TAU * f64::from(step) / f64::from(RIM)).sin_cos();
        self.leaf.pose.turn(V3::new(0.0, cos, sin))
    }

    fn rays(&self, r: f64) -> impl Iterator<Item = V3> {
        let mouth = self.leaf.pose.apply(V3::X * self.low);
        (0..RIM).map(move |step| mouth + self.way(step) * r)
    }

    fn lost(&self, host: &Body, others: &[&Body]) -> u32 {
        let met = |body: &Body, from: V3| {
            let spans = body.spans(from, self.leaf.pose.x);
            spans
                .iter()
                .any(|(a, b)| b.min(self.long) - a.max(0.0) > NEAR)
        };
        let mut lost = 0;
        for (inner, outer) in self.rays(self.r - NEAR).zip(self.rays(self.r + NEAR)) {
            let held = met(host, inner) || others.iter().any(|other| met(other, outer));
            lost += u32::from(!held);
        }
        lost
    }

    fn deep(&self, host: &Body) -> Option<String> {
        let mut thick = 0.0_f64;
        let mut end = f64::NEG_INFINITY;
        for from in self.rays(self.r - NEAR) {
            for (a, b) in host.spans(from, self.leaf.pose.x) {
                if a < self.long && b > 0.0 {
                    thick = thick.max(b.min(self.long) - a.max(0.0));
                    end = end.max(b);
                }
            }
        }
        let past = self.long - end;
        if self.pointed() && past > NEAR {
            return Some(format!(
                "this blind hole comes out at the far side: it is {} mm deep in {} mm of material",
                size(self.long),
                size(thick)
            ));
        }
        (past > FAR * 2.0 * self.r && past > thick).then(|| {
            format!(
                "this hole is {} mm deep in {} mm of material",
                size(self.long),
                size(thick)
            )
        })
    }

    fn pointed(&self) -> bool {
        let end = self.low + self.long;
        let mut tip = self.leaf.shape.outline().vertices.iter();
        self.band.1 < end - NEAR && tip.all(|v| v.x < end - NEAR || v.y < NEAR)
    }

    fn wall(&self, body: &Body) -> Option<f64> {
        let limit = THIN.min(SHARE * 2.0 * self.r);
        let mut all = Vec::new();
        let mut least = f64::INFINITY;
        for step in 0..RIM {
            let way = self.way(step);
            let mut walls: Vec<f64> = Vec::new();
            for depth in 0..DEPTHS {
                let part = (f64::from(depth) + 0.5) / f64::from(DEPTHS);
                let x = (self.band.1 - self.band.0).mul_add(part, self.band.0);
                let from = self.leaf.pose.apply(V3::X * x) + way * (self.r + NEAR / 2.0);
                let spans = body.spans(from, way);
                let first = spans.iter().find(|(a, _)| a.abs() < NEAR);
                walls.extend(first.map(|(_, end)| end + NEAR / 2.0));
            }
            walls.sort_by(f64::total_cmp);
            if let Some(usual) = walls.get(walls.len() / 2) {
                least = least.min(*usual);
            }
            all.append(&mut walls);
        }
        all.sort_by(f64::total_cmp);
        let middle = *all.get(all.len() / 2)?;
        (least < limit && middle > LOCAL * least).then_some(least)
    }
}

fn marked(design: &Design, pick: fn(&Node) -> bool) -> Vec<&str> {
    let nodes = design.root.walk().filter(|node| pick(node));
    nodes.map(|node| node.path.as_str()).collect()
}

fn broken(design: &Design, at: &str, lost: u32, host: &str) -> Problem {
    let (file, line) = design.line(at).unwrap_or((design.file.as_str(), 1));
    Problem {
        cause: Cause::Clash,
        file: file.to_owned(),
        line,
        at: at.to_owned(),
        message: format!(
            "{at} breaks out of {host}: about {}% of its rim is outside the material",
            100 * lost / RIM
        ),
        fix: "move the hole in or make the part wider; if the open edge is meant, write `open = true` in its join"
            .to_owned(),
    }
}

pub(crate) fn bores(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Note>) {
    let slipped = marked(design, |node| node.loose);
    let open = marked(design, |node| node.rim == Rim::Open);
    let within = |list: &[&str], path: &str| list.iter().any(|one| under(path, one));
    let mut faults: Vec<Problem> = Vec::new();
    let mut notes: Vec<Note> = Vec::new();
    for body in bodies {
        let filled = |path: &str| {
            let mut leaves = body.leaves.iter();
            leaves.any(|leaf| !leaf.cut && leaf.path == path)
        };
        let (solid, cuts): (Vec<&Leaf>, Vec<&Leaf>) = body
            .leaves
            .iter()
            .partition(|leaf| !leaf.cut || filled(&leaf.path));
        let host = Body {
            path: body.path.clone(),
            leaves: solid.into_iter().cloned().collect(),
        };
        let others: Vec<&Body> = bodies.iter().filter(|one| one.path != body.path).collect();
        for one in cuts.into_iter().filter_map(bore) {
            let at = base_path(&one.leaf.path);
            let known = faults.iter().any(|known| known.at == at)
                || notes.iter().any(|known| known.at == at);
            if known || within(&open, at) {
                continue;
            }
            let lost = one.lost(&host, &others);
            let half = lost.abs_diff(HALF) <= HALVES && !within(&slipped, at);
            if lost == RIM {
                continue;
            }
            if half && others.is_empty() {
                notes.push(note(
                    design,
                    at,
                    "half of this hole is outside its part".to_owned(),
                    "for a split bore, verify the part that holds the other half with it; else move the hole in, or write `open = true` in its join",
                ));
                continue;
            }
            if lost > SLIP {
                faults.push(broken(design, at, lost, base_path(&body.path)));
                continue;
            }
            if let Some(wall) = one.wall(body) {
                notes.push(note(
                    design,
                    at,
                    format!("only {} mm of wall is left beside this hole", size(wall)),
                    "move the hole away from the edge or the next hole; a wall this thin breaks when it is drilled",
                ));
                continue;
            }
            if let Some(message) = one.deep(&host) {
                notes.push(note(
                    design,
                    at,
                    message,
                    "make the hole as deep as the part is thick; a hole that runs on cuts whatever stands behind it",
                ));
            }
        }
    }
    (faults, notes)
}
