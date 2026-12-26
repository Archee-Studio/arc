use std::f64::consts::TAU;

use arc_design::{Design, Fault, Scale, Value};
use arc_mesh::{Broken, FINE, Loft, Skin, shaped, shared};
use arc_solid::{Body, Leaf, Shape, V3, overlap};
use serde::Deserialize;

use crate::Cause;
use crate::Problem;

const HINT: &str = "mesh";
const ALLOWED: f64 = 0.05;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hint {
    section: Vec<[f64; 2]>,
    count: u32,
    #[serde(default)]
    twist: f64,
    #[serde(default)]
    at: f64,
    #[serde(default)]
    apex: Option<f64>,
}

type Spot = (usize, usize);

pub(crate) struct Forms {
    lofts: Vec<Vec<Option<Loft>>>,
    pairs: Vec<(Spot, Spot)>,
}

struct Wheel<'b> {
    spot: Spot,
    leaf: &'b Leaf,
    loft: Loft,
    step: f64,
    middle: V3,
    set: bool,
}

fn read(design: &Design) -> Result<Vec<(&str, Loft, f64)>, Fault> {
    let mut out = Vec::new();
    for node in design.root.walk() {
        let Some(Value::Record(_)) = node.fact(HINT) else {
            continue;
        };
        let wrong = |message: &str, fix: &str| Fault {
            path: node.path.clone(),
            message: message.to_owned(),
            fix: fix.to_owned(),
        };
        let Some(piece) = node.pieces.first() else {
            return Err(wrong(
                "a mesh record shapes one solid, not a part",
                "move it onto the solid that has the true shape",
            ));
        };
        if piece.cut || !matches!(piece.shape, Shape::Turn { .. }) {
            return Err(wrong(
                "a mesh record shapes a round solid that adds material",
                "put it on a cylinder, a tube, a cone or a revolve",
            ));
        }
        let hint: Hint = node.record(HINT, Scale::Millimetres)?;
        let bounds = piece.shape.bounds();
        let (low, high) = (bounds.low.x, bounds.high.x);
        if hint.section.len() < 3 || hint.count == 0 {
            return Err(wrong(
                "the mesh record needs a section of three corners or more and a count of 1 or more",
                "`count` is how many times the section repeats in one turn",
            ));
        }
        let held = |apex: f64| (low - 1e-9..=high + 1e-9).contains(&apex);
        if hint
            .apex
            .is_some_and(|apex| held(apex) || (apex - hint.at).abs() < 1e-9)
        {
            return Err(wrong(
                "the apex of the mesh record is inside the solid",
                "give the station on the axis where the section shrinks to a point",
            ));
        }
        out.push((
            node.path.as_str(),
            Loft {
                section: hint.section.iter().map(|[x, y]| (*x, *y)).collect(),
                rate: hint.twist.to_radians() / (high - low),
                at: hint.at,
                apex: hint.apex,
                turn: 0.0,
            },
            TAU / f64::from(hint.count),
        ));
    }
    Ok(out)
}

fn toward(from: &Wheel<'_>, to: &Wheel<'_>) -> V3 {
    let axis = from.leaf.pose.x;
    let way = to.middle - from.middle;
    (way - axis * way.dot(axis)).unit()
}

fn turn(driver: &Wheel<'_>, other: &Wheel<'_>) -> f64 {
    let (a, b) = (&driver.leaf.pose, &other.leaf.pose);
    let (out, back) = (toward(driver, other), toward(other, driver));
    let along = a.x.cross(out);
    let sense = b.x.cross(back).dot(along).signum();
    let parallel = a.x.cross(b.x).size() < 1e-6;
    let lean =
        |wheel: &Wheel<'_>, p: V3| wheel.loft.rate * (wheel.leaf.pose.undo(p).x - wheel.loft.at);
    let met = driver.middle;
    let own = if parallel { met } else { other.middle };
    let angle = out.dot(a.z).atan2(out.dot(a.y));
    let offset = (driver.loft.turn + lean(driver, met) - angle) / driver.step;
    let wanted = sense * (offset + 0.5) * other.step;
    let found = wanted + back.dot(b.z).atan2(back.dot(b.y)) - lean(other, own);
    (found / other.step).round().mul_add(-other.step, found)
}

pub(crate) fn forms(design: &Design, bodies: &[Body]) -> Result<Forms, Fault> {
    let known = read(design)?;
    let mut lofts: Vec<Vec<Option<Loft>>> = vec![Vec::new(); bodies.len()];
    let mut wheels = Vec::new();
    if known.is_empty() {
        return Ok(Forms {
            lofts,
            pairs: Vec::new(),
        });
    }
    for (index, (body, own)) in bodies.iter().zip(&mut lofts).enumerate() {
        let mut taken: Vec<&str> = Vec::new();
        for (place, leaf) in body.leaves.iter().enumerate() {
            let found = known.iter().find(|(path, ..)| *path == leaf.path);
            let found = found.filter(|(path, ..)| !leaf.cut && !taken.contains(path));
            own.push(found.map(|(_, loft, _)| loft.clone()));
            let Some((path, loft, step)) = found else {
                continue;
            };
            taken.push(path);
            wheels.push(Wheel {
                spot: (index, place),
                leaf,
                loft: loft.clone(),
                step: *step,
                middle: leaf.pose.apply(leaf.shape.bounds().middle()),
                set: false,
            });
        }
    }
    let alone = |wheel: &Wheel<'_>| Body {
        path: wheel.leaf.path.clone(),
        leaves: vec![wheel.leaf.clone()],
    };
    let singles: Vec<Body> = wheels.iter().map(alone).collect();
    let mut near: Vec<(usize, usize)> = Vec::new();
    for (index, (a, one)) in wheels.iter().zip(&singles).enumerate() {
        for (other, (b, two)) in wheels.iter().zip(&singles).enumerate().skip(index + 1) {
            if a.spot.0 != b.spot.0 && overlap(one, two, ALLOWED).is_some() {
                near.push((index, other));
            }
        }
    }
    for start in 0..wheels.len() {
        let mut open = vec![start];
        while let Some(now) = open.pop() {
            if let Some(wheel) = wheels.get_mut(now) {
                wheel.set = true;
            }
            for (a, b) in &near {
                let next = match now {
                    now if now == *a => *b,
                    now if now == *b => *a,
                    _ => continue,
                };
                let found = match (wheels.get(now), wheels.get(next)) {
                    (Some(driver), Some(other)) if !other.set => turn(driver, other),
                    _ => continue,
                };
                if let Some(other) = wheels.get_mut(next) {
                    other.loft.turn = found;
                    other.set = true;
                    open.push(next);
                }
            }
        }
    }
    for wheel in &wheels {
        let slot = lofts.get_mut(wheel.spot.0);
        if let Some(Some(loft)) = slot.and_then(|own| own.get_mut(wheel.spot.1)) {
            loft.turn = wheel.loft.turn;
        }
    }
    let spot = |index: usize| wheels.get(index).map_or((0, 0), |wheel| wheel.spot);
    Ok(Forms {
        lofts,
        pairs: near.iter().map(|(a, b)| (spot(*a), spot(*b))).collect(),
    })
}

impl Forms {
    pub(crate) fn skins(&self, bodies: &[Body]) -> Result<Vec<(String, Skin)>, Broken> {
        let jobs: Vec<_> = bodies.iter().zip(&self.lofts).collect();
        crate::pool::try_map_lpt(
            &jobs,
            |(body, _)| body.leaves.len(),
            |(body, lofts)| Ok((body.path.clone(), shaped(body, lofts, FINE)?)),
        )
    }

    fn mated(&self, bodies: &[Body], crossed: &[Crossed]) -> Vec<Vec<String>> {
        let leaf = |spot: Spot| bodies.get(spot.0)?.leaves.get(spot.1);
        let body = |spot: Spot| bodies.get(spot.0).map_or("", |body| body.path.as_str());
        let clear = self.pairs.iter().filter(|(a, b)| {
            let (a, b) = (body(*a), body(*b));
            !crossed.iter().any(|one| one.a == a && one.b == b)
        });
        clear
            .filter_map(|(a, b)| Some(vec![leaf(*a)?.path.clone(), leaf(*b)?.path.clone()]))
            .collect()
    }

    pub(crate) fn crossed(&self, bodies: &[Body]) -> Vec<Crossed> {
        let piece = |index: usize| Some((bodies.get(index)?, self.lofts.get(index)?.as_slice()));
        let pairs = self.pairs.iter().filter_map(|(a, b)| {
            let (one, two) = (piece(a.0)?, piece(b.0)?);
            let found = shared(one, two, FINE).ok();
            let deep = found.is_none_or(|found| 2.0 * found.volume > FINE.sag * found.area);
            deep.then(|| Crossed {
                a: one.0.path.clone(),
                b: two.0.path.clone(),
                volume: found.map(|found| found.volume),
            })
        });
        pairs.collect()
    }
}

pub(crate) fn faults(design: &Design, bodies: &[Body]) -> (Vec<Problem>, Vec<Vec<String>>) {
    let problem = |at: &str, message: String, fix: &str| {
        let (file, line) = design.line(at).unwrap_or((design.file.as_str(), 1));
        Problem {
            cause: Cause::Clash,
            file: file.to_owned(),
            line,
            at: at.to_owned(),
            message,
            fix: fix.to_owned(),
        }
    };
    match forms(design, bodies) {
        Ok(forms) => {
            let found = forms.crossed(bodies);
            let mated = forms.mated(bodies, &found);
            let shown = found.iter();
            let shown = shown.map(|one| problem(&one.a, one.say(), Crossed::FIX));
            (shown.collect(), mated)
        }
        Err(fault) => {
            let wrong = problem(&fault.path, fault.message, &fault.fix);
            (vec![wrong], Vec::new())
        }
    }
}

pub(crate) struct Crossed {
    pub(crate) a: String,
    b: String,
    volume: Option<f64>,
}

impl Crossed {
    pub(crate) const FIX: &'static str =
        "give one the opposite helix, the same module, and the centre distance that fits both";

    pub(crate) fn say(&self) -> String {
        let Self { a, b, volume } = self;
        volume.map_or_else(
            || format!("the true shapes of {a} and {b} could not be compared"),
            |volume| format!("the true shapes of {a} and {b} cross by {volume:.1} mm^3"),
        )
    }
}
