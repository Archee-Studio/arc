use std::f64::consts::{PI, TAU};

use arc_kernel::solid::{Body, Leaf, Outline, Point, Pose, Shape, V3, Vertex};

use crate::model::Design;
use crate::part::node_path;
use crate::value::Value;

const FILL: f64 = 3.4;
const BALLS: f64 = 1.11;
const ROLLERS: f64 = 1.22;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Inner,
    Outer,
    Rolling,
    Cage,
}

pub(crate) struct Element {
    pub shape: Shape,
    pub count: f64,
    pub size: f64,
    pub circle: f64,
    pub slope: f64,
    at: Point,
    way: Point,
}

fn word<'a>(design: &'a Design, path: &str, name: &str) -> Option<&'a str> {
    design.at(path)?.hint("cad", name)?.text()
}

pub(crate) fn role(design: &Design, leaf: &Leaf) -> Role {
    if word(design, &leaf.path, "rolling").is_some() {
        return Role::Rolling;
    }
    match word(design, &leaf.path, "ring") {
        Some("inner") => Role::Inner,
        Some("outer") => Role::Outer,
        _ => Role::Cage,
    }
}

pub(crate) fn rolls(design: &Design, body: &Body) -> bool {
    body.leaves.iter().any(|leaf| role(design, leaf) == Role::Rolling)
}

fn middle(a: Point, b: Point) -> Point {
    (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1))
}

fn far(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn spun(outline: Outline) -> Shape {
    Shape::Turn {
        outline,
        sweep: TAU,
    }
}

fn roller(ends: [(Point, f64); 2]) -> (Shape, Point, Point) {
    let [(from, start), (to, end)] = ends;
    let long = far(from, to);
    let outline = Outline::polygon(&[(0.0, 0.0), (long, 0.0), (long, end), (0.0, start)]);
    (spun(outline), from, ((to.0 - from.0) / long, (to.1 - from.1) / long))
}

fn taper(outline: &Outline) -> Option<[(Point, f64); 2]> {
    let [a, b, c, d] = outline.vertices.as_slice() else {
        return None;
    };
    let [a, b, c, d] = [a, b, c, d].map(|vertex| (vertex.x, vertex.y));
    let end = |a: Point, b: Point| (middle(a, b), far(a, b) / 2.0);
    Some(if far(a, b) + far(c, d) < far(b, c) + far(d, a) {
        [end(a, b), end(c, d)]
    } else {
        [end(d, a), end(b, c)]
    })
}

pub(crate) fn element(design: &Design, leaf: &Leaf) -> Option<Element> {
    let kind = word(design, &leaf.path, "rolling")?;
    let outline = leaf.shape.outline();
    let (low, high) = outline.bounds();
    let centre = middle(low, high);
    let half = (high.1 - low.1) / 2.0;
    let (shape, at, way) = match kind {
        "ball" => {
            let vertex = |x, bulge| Vertex { x, y: 0.0, bulge };
            let vertices = vec![vertex(half, 1.0), vertex(-half, 0.0)];
            (spun(Outline { vertices }), centre, (1.0, 0.0))
        }
        "taper" => roller(taper(outline)?),
        _ => roller([((low.0, centre.1), half), ((high.0, centre.1), half)]),
    };
    let part = leaf.path.rsplit_once('.').map_or("", |(part, _)| part);
    let deep = kind == "ball" && word(design, part, "carries") != Some("end");
    let share = half / centre.1;
    let count = if deep {
        (FILL / (2.0 * share.asin())).floor() + 1.0
    } else {
        let gap = if kind == "ball" { BALLS } else { ROLLERS };
        (PI / (share * gap).min(1.0).asin()).floor()
    };
    let slope = design.at(&leaf.path)?.hint("cad", "slope");
    Some(Element {
        shape,
        count,
        size: half,
        circle: centre.1,
        slope: slope.and_then(Value::number).map_or(0.0, |slope| slope.base),
        at,
        way,
    })
}

pub(crate) fn named(body: &Body, leaf: &Leaf) -> String {
    let own = leaf.path.strip_prefix(node_path(&body.path)).unwrap_or(&leaf.path);
    format!("{}{own}", body.path)
}

pub(crate) fn apart(design: &Design, body: &Body) -> Vec<Body> {
    let mut out: Vec<Body> = Vec::new();
    for leaf in body.leaves.iter().filter(|leaf| !leaf.cut) {
        let name = named(body, leaf);
        if let Some(found) = element(design, leaf) {
            let mut index = 0.0;
            while index < found.count {
                let (sin, cos) = (TAU * index / found.count).sin_cos();
                let out_way = V3::new(0.0, cos, sin);
                let place = Pose::new(
                    V3::X * found.at.0 + out_way * found.at.1,
                    V3::X * found.way.0 + out_way * found.way.1,
                    V3::X.cross(out_way),
                );
                index += 1.0;
                let pose = leaf.pose.then(&place);
                let path = format!("{name}#{index:.0}");
                let leaves = vec![Leaf::new(leaf.path.clone(), found.shape.clone(), pose)];
                out.push(Body { path, leaves });
            }
        } else if let Some(known) = out.iter_mut().find(|known| known.path == name) {
            known.leaves.push(leaf.clone());
        } else {
            out.push(Body { path: name, leaves: vec![leaf.clone()] });
        }
    }
    let cuts: Vec<&Leaf> = body.leaves.iter().filter(|leaf| leaf.cut).collect();
    for one in &mut out {
        one.leaves.extend(cuts.iter().map(|cut| (*cut).clone()));
    }
    out
}
