use std::f64::consts::TAU;

use arc_design::{Design, Value};
use arc_solid::{Body, Leaf, Shape, V3, touch};

use crate::Cause;
use crate::Problem;
use crate::ask::note::{Note, note};

const STATIONS: u32 = 24;
const WAYS: u32 = 8;
const TOUCH: f64 = 0.2;
const WIDEST_HEAD: f64 = 6.0;

fn name(body: &Body) -> &str {
    body.path.split('#').next().unwrap_or("")
}

fn whole(design: &Design, body: &Body) -> bool {
    let own = name(body);
    let mut nodes = design.root.walk();
    nodes.any(|node| {
        node.path == own && node.hint("cad", "whole").and_then(Value::flag) == Some(true)
    })
}

fn width(leaf: &Leaf) -> Option<(f64, f64, f64)> {
    let Shape::Turn { outline, sweep } = &leaf.shape else {
        return None;
    };
    let ((low, inner), (high, r)) = outline.bounds();
    (!leaf.cut && *sweep >= TAU && inner < 1e-6).then_some((low, high, r))
}

type Rod<'b> = (&'b Leaf, (f64, f64, f64));

fn rods(body: &Body) -> Vec<Rod<'_>> {
    let leaves = body.leaves.iter();
    leaves
        .filter_map(|leaf| Some((leaf, width(leaf)?)))
        .collect()
}

fn held(leaf: &Leaf, (low, high, r): (f64, f64, f64), hosts: &[&Body]) -> bool {
    let meets = |from: V3, way: V3| {
        hosts.iter().any(|host| {
            let spans = host.spans(from, way);
            spans.iter().any(|(a, b)| *a < 3.0 * r && *b > 0.5 * r)
        })
    };
    (0..STATIONS).any(|step| {
        let s = (f64::from(step) + 0.5) / f64::from(STATIONS);
        let from = leaf.pose.apply(V3::X * (high - low).mul_add(s, low));
        (0..WAYS / 2).any(|turn| {
            let (sin, cos) = (TAU * f64::from(turn) / f64::from(WAYS)).sin_cos();
            let way = leaf.pose.turn(V3::new(0.0, cos, sin));
            meets(from, way) && meets(from, -way)
        })
    })
}

fn fastens(body: &Body, r: f64) -> bool {
    body.leaves.iter().filter(|leaf| !leaf.cut).all(|leaf| {
        let size = leaf.shape.bounds().size();
        size.y.max(size.z) <= WIDEST_HEAD * 2.0 * r
    })
}

fn seated(body: &Body, rod: &Leaf, r: f64, hosts: &[&Body]) -> bool {
    let wide = |leaf: &&Leaf| {
        let size = leaf.shape.bounds().size();
        !leaf.cut && leaf.path != rod.path && size.y.max(size.z) > 2.2 * r
    };
    let leaves: Vec<Leaf> = body.leaves.iter().filter(wide).cloned().collect();
    let head = Body {
        path: String::new(),
        leaves,
    };
    head.leaves.is_empty() || hosts.iter().any(|host| touch(&head, host, TOUCH))
}

pub(crate) fn loose(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Note>) {
    let mut faults: Vec<Problem> = Vec::new();
    let mut notes: Vec<Note> = Vec::new();
    for body in bodies.iter().filter(|body| whole(design, body)) {
        let own = name(body);
        let known = faults.iter().any(|one| one.at == own) || notes.iter().any(|one| one.at == own);
        let rods = rods(body);
        let slim = rods
            .iter()
            .filter(|(_, (low, high, r))| high - low > 2.0 * r)
            .min_by(|a, b| a.1.2.total_cmp(&b.1.2));
        let Some((shank, size)) = slim.filter(|(_, size)| !known && fastens(body, size.2)) else {
            continue;
        };
        let hosts: Vec<&Body> = bodies.iter().filter(|host| name(host) != own).collect();
        if hosts.is_empty() {
            continue;
        }
        let met = || hosts.iter().any(|host| touch(body, host, TOUCH));
        if !rods.iter().any(|(leaf, size)| held(leaf, *size, &hosts)) {
            if !met() {
                continue;
            }
            let (file, line) = design.line(own).unwrap_or((design.file.as_str(), 1));
            faults.push(Problem {
                cause: Cause::Clash,
                file: file.to_owned(),
                line,
                at: own.to_owned(),
                message: format!("{} goes through nothing: no hole is around its shank", body.path),
                fix: "`in FACE` sinks it, `lift` leaves the head outside; check `at` and `across` too"
                    .to_owned(),
            });
        } else if !seated(body, shank, size.2, &hosts) {
            notes.push(note(
                design,
                own,
                format!("the head of {} rests on nothing", body.path),
                "check the `lift` of its join",
            ));
        }
    }
    (faults, notes)
}
