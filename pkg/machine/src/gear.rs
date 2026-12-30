use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::Skin;
use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

use crate::gap::{loft, thin};
use crate::model::{Design, Node};
use crate::tooth::{DEPTH, Flank, Lean, flank};
use crate::value::Value;

const PAST: f64 = 0.05;
const SINK: f64 = 0.1;
const SAG: f64 = 0.02;
const FINE: f64 = 0.003;
const SLOPE: f64 = 0.363_970_234_266_202_4;
const STEP: f64 = PI / 36.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Form {
    Straight { flank: Flank, rate: f64 },
    Bevel { flank: Flank, apex: f64, reach: f64, cone: f64 },
    Worm { root: f64, along: f64 },
    Wheel { flank: Flank, centre: f64, along: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Gear {
    pub body: usize,
    pub leaf: usize,
    pub pose: Pose,
    pub low: f64,
    pub high: f64,
    pub tip: f64,
    pub module: f64,
    pub teeth: f64,
    pub pitch: f64,
    pub turn: f64,
    pub form: Form,
}

fn size(node: &Node, name: &str) -> Option<f64> {
    node.fact(name)?.number().map(|size| size.base)
}

fn first_circle(node: &Node) -> Option<f64> {
    match node.hint("cad", "circles")? {
        Value::List(sizes) => sizes.first()?.number().map(|size| size.base / 2.0),
        _ => None,
    }
}

fn told(section: &[Value], teeth: f64) -> Option<Flank> {
    let mut each = 0;
    let mut left = section.len();
    let whole = usize::try_from(format!("{teeth:.0}").parse::<u32>().ok()?).ok()?;
    if whole > 0 && left.is_multiple_of(whole) {
        each = left / whole;
        left = 0;
    }
    if left > 0 || each < 6 {
        return None;
    }
    let polar = |item: &Value| match item {
        Value::List(at) => {
            let [y, z] = at.as_slice() else { return None };
            let (y, z) = (y.number()?.base, z.number()?.base);
            Some((y.hypot(z), -z.atan2(y)))
        }
        _ => None,
    };
    let found: Flank = section.iter().take(each / 2 - 1).map(polar).collect::<Option<_>>()?;
    found.iter().all(|(_, half)| *half > 0.0).then_some(found)
}

fn straight(node: &Node, length: f64) -> Option<(Form, f64, f64, f64)> {
    let mesh = node.fact("mesh")?;
    let teeth = mesh.field("count")?.number()?.base;
    let Value::List(section) = mesh.field("section")? else {
        return None;
    };
    if section.is_empty() || teeth < 1.0 {
        return None;
    }
    let flank = told(section, teeth)?;
    let twist = mesh.field("twist").and_then(Value::number).map_or(0.0, |turn| turn.base);
    let rate = twist / length;
    let (root, tip) = (flank.first()?.0, flank.last()?.0);
    let module = (tip - root) / (1.0 + DEPTH);
    let half = module * teeth / 2.0;
    let pitch = half / (half * rate).mul_add(-(half * rate), 1.0).max(0.1).sqrt();
    Some((Form::Straight { flank, rate }, module, teeth, pitch))
}

fn bevel(part: &Node, outline: &Outline) -> Option<(Form, f64, f64, f64)> {
    let (module, teeth, cone) = (size(part, "module")?, size(part, "teeth")?, size(part, "cone")?);
    let pitch = module * teeth / 2.0;
    let (sin, cos) = cone.sin_cos();
    let crossing = |way: f64| {
        outline.edges().filter_map(move |edge| {
            let (dx, dr) = (edge.b.0 - edge.a.0, edge.b.1 - edge.a.1);
            let t = (pitch - edge.a.1) / dr;
            if !(0.0..=1.0).contains(&t) {
                return None;
            }
            let off = (dx * way).mul_add(cos, dr * sin).abs() / dx.hypot(dr);
            let x = dx.mul_add(t, edge.a.0);
            let foot = if edge.a.1 < edge.b.1 { edge.a } else { edge.b };
            let deep = (x - foot.0).hypot(pitch - foot.1) / module;
            Some((off, x, way, deep))
        })
    };
    let (off, x, way, deep) = [1.0, -1.0]
        .into_iter()
        .flat_map(crossing)
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    if off > 0.1 {
        return None;
    }
    let lean = Lean { cone, deep, ..Lean::default() };
    let flank = flank(module, teeth, lean).ok()?;
    let reach = way * pitch / cone.tan();
    let form = Form::Bevel { flank, apex: x - reach, reach, cone };
    Some((form, module, teeth, pitch))
}

fn worm(node: &Node, (root, tip): (f64, f64)) -> Option<(Form, f64, f64, f64)> {
    let pitch = first_circle(node)?;
    let along = pitch * node.hint("cad", "slant")?.number()?.angle()?.tan();
    let module = tip - pitch;
    let starts = (2.0 * along.abs() / module).round();
    if starts < 1.0 || (2.0 * along.abs() / module - starts).abs() > 0.05 {
        return None;
    }
    Some((Form::Worm { root, along }, module, starts, pitch))
}

fn wheel(part: &Node) -> Option<(Form, f64, f64, f64)> {
    let (module, starts) = (size(part, "module")?, size(part, "starts")?);
    let pitch = size(part, "pitch_d")? / 2.0;
    let throat = part.hint("cad", "throat")?.number()?.base;
    let teeth = (2.0 * pitch / module).round();
    let deep = size(part, "root_d").map_or(DEPTH, |root| (pitch - root / 2.0) / module);
    let flank = flank(module, teeth, Lean { deep, ..Lean::default() }).ok()?;
    let form = Form::Wheel {
        flank,
        centre: pitch + throat,
        along: module * starts / 2.0,
    };
    Some((form, module, teeth, pitch))
}

fn read(design: &Design, leaf: &Leaf) -> Option<Gear> {
    let node = design.at(&leaf.path)?;
    let bare = node.hint("cad", "hatch").and_then(Value::flag) == Some(false);
    let kind = |node: &Node| node.hint("cad", "kind").and_then(Value::text).map(str::to_owned);
    let own = kind(node);
    let (low, high) = leaf.shape.outline().bounds();
    let made = if node.fact("mesh").is_some() {
        straight(node, high.0 - low.0)
    } else {
        None
    };
    let (form, module, teeth, pitch) = if let Some(made) = made {
        made
    } else if own.as_deref() == Some("worm") {
        worm(node, (low.1, high.1))?
    } else if bare {
        let part = design.at(leaf.path.rsplit_once('.')?.0)?;
        match kind(part).as_deref()? {
            "bevel" => bevel(part, leaf.shape.outline())?,
            "worm wheel" => wheel(part)?,
            _ => return None,
        }
    } else {
        return None;
    };
    Some(Gear {
        body: 0,
        leaf: 0,
        pose: leaf.pose,
        low: low.0,
        high: high.0,
        tip: high.1,
        module,
        teeth,
        pitch,
        turn: 0.0,
        form,
    })
}

pub(crate) fn gears(design: &Design, bodies: &[Body]) -> Vec<Gear> {
    let every = bodies.iter().enumerate().flat_map(|(body, one)| {
        let solid = one.leaves.iter().enumerate().filter(|(_, leaf)| !leaf.cut);
        solid.filter_map(move |(index, leaf)| {
            read(design, leaf).map(|gear| Gear { body, leaf: index, ..gear })
        })
    });
    every.collect()
}

fn around(x: f64, radius: f64, angle: f64) -> V3 {
    V3::new(x, radius * angle.cos(), radius * angle.sin())
}

fn space(flank: &[(f64, f64)], radius: f64, pitch: f64) -> f64 {
    let pairs = flank.iter().zip(flank.iter().skip(1));
    let inside = pairs.clone().find(|(_, b)| radius <= b.0);
    let half = match inside {
        Some((a, b)) if radius > a.0 => {
            let t = (radius - a.0) / (b.0 - a.0);
            (b.1 - a.1).mul_add(t, a.1)
        }
        Some((a, _)) => a.1,
        None => flank.last().map_or(0.0, |last| last.1),
    };
    pitch / 2.0 - half
}

fn slim(flank: &[(f64, f64)], near: f64) -> Flank {
    let line: Vec<V3> = flank.iter().map(|(radius, half)| around(0.0, *radius, *half)).collect();
    let kept = thin(&line, near);
    kept.into_iter().filter_map(|index| flank.get(index).copied()).collect()
}

fn ring(side: &[(f64, f64)], put: impl Fn(f64, f64) -> V3) -> Vec<V3> {
    let down = side.iter().rev().map(|(radius, half)| put(*radius, -half));
    let up = side.iter().map(|(radius, half)| put(*radius, *half));
    let foot = side.first().map(|(radius, _)| put(*radius, 0.0));
    down.chain(foot).chain(up).collect()
}

fn stations(low: f64, high: f64, step: f64) -> Vec<f64> {
    let count = ((high - low) / step).ceil().max(1.0);
    let mut out = Vec::new();
    let mut index = 0.0;
    while index <= count {
        out.push((high - low).mul_add(index / count, low));
        index += 1.0;
    }
    out
}

impl Gear {
    pub(crate) fn axis(&self) -> V3 {
        self.pose.x
    }

    pub(crate) fn middle(&self) -> V3 {
        self.pose.apply(V3::X * f64::midpoint(self.low, self.high))
    }

    pub(crate) fn sunk(&self, leaf: &Leaf) -> Option<Leaf> {
        let Form::Bevel { flank, apex, reach, .. } = &self.form else {
            return None;
        };
        let foot = flank.first()?.0 / reach;
        let Shape::Turn { outline, sweep } = &leaf.shape else {
            return None;
        };
        let mut outline = outline.clone();
        for vertex in &mut outline.vertices {
            if ((vertex.x - apex) * foot - vertex.y).abs() < SINK * self.module {
                vertex.y -= SINK * self.module;
            }
        }
        let shape = Shape::Turn { outline, sweep: *sweep };
        Some(Leaf::new(leaf.path.clone(), shape, leaf.pose).like(leaf))
    }

    fn opened(&self, flank: &[(f64, f64)]) -> Flank {
        let pitch = TAU / self.teeth;
        let mut side: Flank = slim(flank, FINE * self.module)
            .into_iter()
            .map(|(radius, half)| (radius, pitch / 2.0 - half))
            .collect();
        if let Some((radius, half)) = side.last().copied() {
            side.push((radius.max(self.tip) + 0.3 * self.module, half));
        }
        side
    }

    fn each(&self, mut one: impl FnMut(f64)) {
        let mut tooth = 0.0;
        while tooth < self.teeth {
            one(self.turn + TAU * (tooth + 0.5) / self.teeth);
            tooth += 1.0;
        }
    }

    pub(crate) fn gaps(&self) -> Skin {
        let mut out = Skin::default();
        let (low, high) = (self.low - PAST, self.high + PAST);
        let world = |rings: Vec<Vec<V3>>| -> Vec<Vec<V3>> {
            let moved = |ring: Vec<V3>| ring.into_iter().map(|p| self.pose.apply(p)).collect();
            rings.into_iter().map(moved).collect()
        };
        match &self.form {
            Form::Straight { flank, rate } => {
                let side = self.opened(flank);
                let turn = 2.0 * (1.0 - SAG / self.tip.max(SAG)).acos();
                let step = turn / rate.abs().max(1e-9);
                let along = stations(low, high, step);
                self.each(|at| {
                    let cut = |x: &f64| {
                        ring(&side, |radius, off| around(*x, radius, rate.mul_add(*x, at + off)))
                    };
                    loft(&world(along.iter().map(cut).collect()), &mut out);
                });
            }
            Form::Bevel { flank, apex, reach, .. } => {
                let side = self.opened(flank);
                self.each(|at| {
                    let cut = |x: f64| {
                        let scale = (x - apex) / reach;
                        ring(&side, |radius, off| around(x, radius * scale, at + off))
                    };
                    loft(&world(vec![cut(low), cut(high)]), &mut out);
                });
            }
            Form::Worm { root, along } => {
                let pitch = PI * self.module;
                let wide = |radius: f64| (radius - self.pitch).mul_add(SLOPE, pitch / 4.0);
                let over = self.tip + 0.3 * self.module;
                let side = [(*root, wide(*root)), (over, wide(over))];
                let mut start = 0.0;
                while start < self.teeth {
                    let from = pitch * (start + 0.5);
                    let turns = [low - pitch / 2.0, high + pitch / 2.0]
                        .map(|x| (x - from) / along + self.turn);
                    let [first, last] = turns;
                    let cut = |angle: &f64| {
                        let x = along.mul_add(angle - self.turn, from);
                        ring(&side, |radius, off| around(x + off, radius, *angle))
                    };
                    let rings = stations(first.min(last), first.max(last), STEP);
                    loft(&world(rings.iter().map(cut).collect()), &mut out);
                    start += 1.0;
                }
            }
            Form::Wheel { flank, centre, along } => {
                let flank = slim(flank, FINE * self.module);
                let root = flank.first().map_or(0.0, |(radius, _)| *radius);
                let tip = flank.last().map_or(0.0, |(radius, _)| *radius);
                let over = self.tip + 0.2 * self.module;
                let middle = f64::midpoint(self.low, self.high);
                let rows = stations(low, high, 0.4 * self.module);
                self.each(|at| {
                    let cut = |x: &f64| {
                        let aside = x - middle;
                        let deep = centre - root;
                        let foot = centre - deep.mul_add(deep, -(aside * aside)).max(0.0).sqrt();
                        let share = |radius: f64| (radius - root) / (tip - root);
                        let side: Flank = flank
                            .iter()
                            .map(|(radius, _)| {
                                let radius = (over - foot).mul_add(share(*radius), foot);
                                let same = centre - (centre - radius).hypot(aside);
                                (radius, space(&flank, same, TAU / self.teeth))
                            })
                            .collect();
                        ring(&side, |radius, off| {
                            let lead = aside.atan2(centre - radius) * along / self.pitch;
                            around(*x, radius, at + off + lead)
                        })
                    };
                    loft(&world(rows.iter().map(cut).collect()), &mut out);
                });
            }
        }
        out
    }
}
