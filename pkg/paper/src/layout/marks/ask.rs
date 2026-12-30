mod bow;
mod hold;

use std::f64::consts::PI;

use arc_machine::Value;

use crate::layout::marks::ask::hold::hold;

pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::layout::sheet::SIZE_LEFT_OUT;
use crate::layout::marks::feature::{Feature, Seen, THIN};
use crate::layout::marks::pick::{Pick, Shape};

const KNOWN: [&str; 26] = [
    "length", "ordinate", "radius", "diameter", "pitch", "angle", "arc", "leader", "hide", "side",
    "row", "base", "along", "toward", "form", "shift", "say", "text", "view", "through", "write",
    "aligned", "layer", "label", "kind", "tolerance",
];

pub(crate) use crate::layout::rules::steer::{Side, Steer, ViewRole};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    Leader,
    Centre,
    Across,
    Jogged,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Hold {
    pub(crate) asked: bool,
    pub(crate) side: Option<Side>,
    pub(crate) row: Option<usize>,
    pub(crate) toward: Option<f64>,
    pub(crate) through: Option<P2>,
    pub(crate) inside: Option<bool>,
    pub(crate) look: Option<Look>,
    pub(crate) shift: (f64, f64),
    pub(crate) say: Option<String>,
    pub(crate) ordinate: bool,
    pub(crate) layer: Option<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Asked {
    pub(crate) picks: Vec<Pick>,
    pub(crate) hidden: Vec<Shape>,
}

type Told<T> = Result<T, String>;

fn point(value: &Value) -> bool {
    match value {
        Value::List(items) => {
            items.iter().any(|item| matches!(item, Value::Number(_))) || items.iter().any(point)
        }
        Value::Record(fields) => fields.iter().any(|(_, value)| point(value)),
        _ => false,
    }
}

fn names(value: &Value) -> Told<Vec<String>> {
    let one = |value: &Value| value.text().map(str::to_owned);
    let found = match value {
        Value::List(items) => items.iter().map(one).collect(),
        other => one(other).map(|name| vec![name]),
    };
    found
        .filter(|names: &Vec<String>| !names.is_empty())
        .ok_or_else(|| {
            "name features as texts, such as \"bore\" or [\"left\", \"bore\"]".to_owned()
        })
}

fn end(feature: &Feature, side: Side) -> (P2, f64) {
    match *feature {
        Feature::Spot(p) => (p, -1.0),
        Feature::Ring { at, r } => (at, r),
        Feature::Bar { a, b, r } if a.to(b) < 4.0 * THIN => (a.mix(b, 0.5), r),
        Feature::Bar { a, b, .. } => (a.mix(b, 0.5), 0.0),
        Feature::Line(a, b) => {
            let near = a.dot(side.way()) >= b.dot(side.way());
            (if near { a } else { b }, -1.0)
        }
    }
}

struct Reader<'s> {
    seen: &'s Seen<'s>,
    value: &'s Value,
    hold: Hold,
}

impl Reader<'_> {
    fn each(&self, value: &Value) -> Told<Vec<(String, Feature)>> {
        let mut out = Vec::new();
        for name in names(value)? {
            let found = self.seen.find(&name)?;
            out.extend(found.into_iter().map(|one| (name.clone(), one)));
        }
        Ok(out)
    }

    fn lengths(&self, value: &Value) -> Told<Vec<Pick>> {
        let found = self.each(value)?;
        if let [(_, Feature::Line(a, b))] = *found.as_slice() {
            return Ok(vec![self.slant((a, b), a.way(b), value)?]);
        }
        if found.len() < 2 {
            return Err("a length runs between two features or more, or along one edge".to_owned());
        }
        if let Some(along) = self.value.field("along") {
            let along = match self.each(along)?.as_slice() {
                [(_, Feature::Line(a, b))] => a.way(*b),
                _ => return Err("`along` names one straight edge".to_owned()),
            };
            return self
                .pairs(&found)
                .map(|(one, two)| {
                    let (a, b) = (end(&one, Side::Below).0, end(&two, Side::Below).0);
                    self.slant((a, b), along, value)
                })
                .collect();
        }
        if self.value.field("aligned").and_then(Value::flag) == Some(true) {
            return self
                .pairs(&found)
                .map(|(one, two)| {
                    let (a, b) = (end(&one, Side::Below).0, end(&two, Side::Below).0);
                    self.slant((a, b), a.way(b), value)
                })
                .collect();
        }
        if let [(_, Feature::Line(a, b)), (_, Feature::Line(c, d))] = *found.as_slice() {
            let (way, next) = (a.way(b), c.way(d));
            let level = way.x.abs().min(way.y.abs()) < 1e-9;
            if !level && way.dot(next.left()).abs() < 1e-6 {
                let off = P2::new(c.x - a.x, c.y - a.y).dot(way.left());
                return Ok(vec![self.slant(
                    (a, a.along(way.left(), off)),
                    way.left(),
                    value,
                )?]);
            }
        }
        self.pairs(&found)
            .map(|(one, two)| self.level(&one, &two))
            .collect()
    }

    fn pairs<'f>(
        &self,
        found: &'f [(String, Feature)],
    ) -> impl Iterator<Item = (Feature, Feature)> + use<'f> {
        let base =
            self.hold.ordinate || self.value.field("base").and_then(Value::flag) == Some(true);
        let first = found.first().map(|one| one.1);
        found.windows(2).filter_map(move |pair| match pair {
            [one, two] => Some((if base { first? } else { one.1 }, two.1)),
            _ => None,
        })
    }

    fn level(&self, one: &Feature, two: &Feature) -> Told<Pick> {
        let side = self.hold.side.unwrap_or_else(|| {
            let (a, b) = (end(one, Side::Below).0, end(two, Side::Below).0);
            let tall = (a.y - b.y).abs() > (a.x - b.x).abs();
            if tall { Side::Left } else { Side::Below }
        });
        let upright = side.upright();
        for feature in [one, two] {
            if let Feature::Line(a, b) = feature {
                let off = if upright { a.y - b.y } else { a.x - b.x };
                if off.abs() > 1e-6 {
                    return Err(format!(
                        "an edge that is not {} has no single place for this size; use its \"start\" or \"end\", or `along`",
                        if upright { "level" } else { "upright" }
                    ));
                }
            }
        }
        let ((a, p), (b, q)) = (end(one, side), end(two, side));
        let way = if upright {
            P2::new(0.0, 1.0)
        } else {
            P2::new(1.0, 0.0)
        };
        let ((a, p), (b, q)) = if a.dot(way) <= b.dot(way) || self.hold.ordinate {
            ((a, p), (b, q))
        } else {
            ((b, q), (a, p))
        };
        let value = (b.dot(way) - a.dot(way)).abs();
        if value < 1e-6 {
            return Err(format!(
                "these features stand at one {}; pick another side",
                if upright { "height" } else { "place" }
            ));
        }
        let shape = Shape::Along {
            a,
            b,
            gaps: (p, q),
            upright,
            far: side.far(),
        };
        Ok(Pick::new(shape, value, self.hold.clone()))
    }

    fn slant(&self, (a, b): (P2, P2), way: P2, _: &Value) -> Told<Pick> {
        let value = P2::new(b.x - a.x, b.y - a.y).dot(way).abs();
        if value < 1e-6 {
            return Err("these features stand at one place along that edge".to_owned());
        }
        Ok(Pick::new(
            Shape::Slant { a, b, way },
            value,
            self.hold.clone(),
        ))
    }

    fn rings(&self, (value, whole): (&Value, bool)) -> Told<Vec<Pick>> {
        let found = self.each(value)?;
        let mut rings: Vec<(P2, f64)> = Vec::new();
        for (name, feature) in &found {
            match *feature {
                Feature::Ring { at, r } => rings.push((at, r)),
                Feature::Bar { a, b, r } if whole => {
                    let (middle, up) = (a.mix(b, 0.5), a.way(b).left());
                    let (p, q) = (middle.along(up, -r), middle.along(up, r));
                    let mut pick = self.slant((p, q), up, value)?;
                    pick.sign = "\u{2300}";
                    pick.run = Some(a.to(b));
                    pick.label =
                        hold::diameter_label(self.seen.root, self.seen.home, name, pick.value, 1);
                    return Ok(vec![pick]);
                }
                _ => {
                    return Err(format!(
                        "`{name}` is not round here; use `length` between two edges or `cad.notes` for a prismatic slot"
                    ));
                }
            }
        }
        let Some((at, r)) = rings.first().copied() else {
            return Err("name one round feature".to_owned());
        };
        if let Some((_, other)) = rings.iter().find(|ring| (ring.1 - r).abs() > 0.02) {
            return Err(format!(
                "these are not equal: {r:.2} mm and {other:.2} mm; give each its own size"
            ));
        }
        let form = self.seen.form;
        let index = |(at, r): &(P2, f64)| {
            let same = |round: &crate::layout::marks::form::Round| {
                round.at.to(*at) < 0.05 && (round.r - r).abs() < 0.05
            };
            form.rounds.iter().position(same)
        };
        let rounds: Option<Vec<usize>> = rings.iter().map(index).collect();
        let slot = crate::layout::marks::pick::slots(form)
            .into_iter()
            .find(|slot| slot.0.to(at) < 0.05 && (slot.1 - r).abs() < 0.05);
        let (rounds, arcs) = match (rounds, slot) {
            (Some(rounds), _) => (rounds, vec![(0.0, 2.0 * PI)]),
            (None, Some((_, _, arc))) => (Vec::new(), vec![arc]),
            _ => return Err("no arc of this feature is seen in this view".to_owned()),
        };
        let shape = Shape::Ring { at, r, arcs, whole };
        let mut pick = Pick::new(shape, if whole { 2.0 * r } else { r }, self.hold.clone());
        pick.count = rings.len();
        pick.rounds = rounds;
        if whole && let Some((first_name, _)) = found.first() {
            pick.label = hold::diameter_label(
                self.seen.root,
                self.seen.home,
                first_name,
                pick.value,
                pick.count,
            );
        }
        Ok(vec![pick])
    }

    fn pitch(&self, value: &Value) -> Told<Vec<Pick>> {
        let found = self.each(value)?;
        let spots: Vec<P2> = found.iter().map(|one| end(&one.1, Side::Below).0).collect();
        let lost = || "a pitch circle runs through three features or more on one circle".to_owned();
        let &[a, b, c, ..] = spots.as_slice() else {
            return Err(lost());
        };
        let (p, q) = (P2::new(b.x - a.x, b.y - a.y), P2::new(c.x - a.x, c.y - a.y));
        let det = 2.0 * p.x.mul_add(q.y, -(p.y * q.x));
        if det.abs() < 1e-9 {
            return Err(lost());
        }
        let (u, v) = (p.dot(p), q.dot(q));
        let at = a.shift(
            q.y.mul_add(u, -(p.y * v)) / det,
            p.x.mul_add(v, -(q.x * u)) / det,
        );
        let r = at.to(a);
        if spots.iter().any(|p| (at.to(*p) - r).abs() > 0.02) {
            return Err(lost());
        }
        let shape = Shape::Ring {
            at,
            r,
            arcs: vec![(0.0, 2.0 * PI)],
            whole: true,
        };
        Ok(vec![Pick::new(shape, 2.0 * r, self.hold.clone())])
    }

    fn angle(&self, value: &Value) -> Told<Vec<Pick>> {
        let found = self.each(value)?;
        let features: Vec<Feature> = found.iter().map(|one| one.1).collect();
        let lines = match *features.as_slice() {
            [Feature::Line(a, b)] => {
                let level = P2::new(1.0, 0.0);
                let (low, high) = if a.y <= b.y { (a, b) } else { (b, a) };
                ((low, low.along(level, 1.0)), (low, high), false)
            }
            [Feature::Line(a, b), Feature::Line(c, d)] => ((a, b), (c, d), false),
            [hub, one, two] => {
                let at = |feature: &Feature| end(feature, Side::Below).0;
                let hub = at(&hub);
                ((hub, at(&one)), (hub, at(&two)), true)
            }
            _ => {
                return Err(
                    "an angle names two straight edges, one edge against the level, or a hub and two features".to_owned(),
                );
            }
        };
        let ((a, b), (c, d), ray) = lines;
        let (u, v) = (a.way(b), c.way(d));
        let det = u.x.mul_add(v.y, -(u.y * v.x));
        if det.abs() < 1e-9 {
            return Err("these two edges run level with each other".to_owned());
        }
        let off = P2::new(c.x - a.x, c.y - a.y);
        let at = a.along(u, off.x.mul_add(v.y, -(off.y * v.x)) / det);
        let far = |p: P2, q: P2, way: P2| {
            let reach = |p: P2| P2::new(p.x - at.x, p.y - at.y).dot(way);
            (reach(p), reach(q))
        };
        let ((a0, a1), (b0, b1)) = (far(a, b, u), far(c, d, v));
        let usual = |(low, high): (f64, f64)| if low + high >= 0.0 { 1.0 } else { -1.0 };
        let mut signs = (usual((a0, a1)), usual((b0, b1)));
        let turned = |way: P2, sign: f64| P2::new(way.x * sign, way.y * sign);
        if let Some(side) = self.hold.side.filter(|_| !ray) {
            let facing = |signs: (f64, f64)| {
                let (p, q) = (turned(u, signs.0), turned(v, signs.1));
                P2::default()
                    .way(P2::new(p.x + q.x, p.y + q.y))
                    .dot(side.way())
            };
            for other in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
                if facing(other) > facing(signs) + 1e-6 {
                    signs = other;
                }
            }
        }
        let (p, q) = (turned(u, signs.0), turned(v, signs.1));
        let reach = |sign: f64, (low, high): (f64, f64)| (sign * low).max(sign * high).max(0.0);
        let starts = (reach(signs.0, (a0, a1)), reach(signs.1, (b0, b1)));
        let sweep = p.dot(q).clamp(-1.0, 1.0).acos().to_degrees();
        let long = |start: f64| if ray { start } else { 10.0 };
        let shape = Shape::Angle {
            at,
            arms: (at.along(p, long(starts.0)), at.along(q, long(starts.1))),
            starts,
            ray,
        };
        Ok(vec![Pick::new(shape, sweep, self.hold.clone())])
    }

    fn leader(&self, value: &Value) -> Told<Vec<Pick>> {
        let text = self.value.field("text").and_then(Value::text);
        let text = text.ok_or("a leader needs `text`")?;
        let found = self.each(value)?;
        let Some((_, feature)) = found.first() else {
            return Err("a leader names one feature".to_owned());
        };
        let shape = match *feature {
            Feature::Ring { at, r } => Shape::Lead {
                at,
                r,
                normal: None,
            },
            Feature::Spot(at) => Shape::Lead {
                at,
                r: 0.0,
                normal: None,
            },
            Feature::Bar { a, b, r } => {
                let up = a.way(b).left();
                Shape::Lead {
                    at: a.mix(b, 0.5).along(up, r),
                    r: 0.0,
                    normal: Some(up),
                }
            }
            Feature::Line(a, b) => Shape::Lead {
                at: a.mix(b, 0.5),
                r: 0.0,
                normal: Some(a.way(b).left()),
            },
        };
        let mut pick = Pick::new(shape, 0.0, self.hold.clone());
        pick.label = Some(text.to_owned());
        Ok(vec![pick])
    }

    fn picks(&self) -> Told<Vec<Pick>> {
        let field = |name: &str| self.value.field(name);
        let mut found = if let Some(value) = field("length").or_else(|| field("ordinate")) {
            self.lengths(value)?
        } else if let Some(value) = field("radius") {
            self.rings((value, false))?
        } else if let Some(value) = field("diameter") {
            self.rings((value, true))?
        } else if let Some(value) = field("pitch") {
            self.pitch(value)?
        } else if let Some(value) = field("angle") {
            self.angle(value)?
        } else if let Some(value) = field("arc") {
            self.bow(value)?
        } else if let Some(value) = field("leader") {
            self.leader(value)?
        } else {
            return Err(format!(
                "a mark needs one of {}",
                KNOWN.split_at(9).0.join(", ")
            ));
        };
        let base = field("base").and_then(Value::flag) == Some(true);
        if base && let Some(first) = self.hold.row {
            for (index, pick) in found.iter_mut().enumerate() {
                pick.hold.row = Some(first + index);
            }
        }
        Ok(found)
    }
}

fn read(seen: &Seen<'_>, value: &Value, out: &mut Asked) -> Told<()> {
    if let Value::Record(fields) = value
        && let Some((name, _)) = fields
            .iter()
            .find(|(name, _)| !KNOWN.contains(&name.as_str()))
    {
        return Err(format!("`{name}` is not known; use {}", KNOWN.join(", ")));
    }
    if point(value) {
        return Err(
            "a mark names features and holds no points; use `side`, `row`, `toward` and `shift`"
                .to_owned(),
        );
    }
    if crate::layout::rules::steer::DimRule::read(value)?.is_some() {
        return Ok(());
    }
    let mut reader = Reader {
        seen,
        value,
        hold: hold(value)?,
    };
    if let Some(through) = value.field("through") {
        let found = reader.each(through)?;
        reader.hold.through = found.first().map(|one| one.1.middle());
    }
    if let Some(hidden) = value.field("hide") {
        let found = reader.each(hidden)?;
        if found.len() > 1 {
            for side in [Side::Left, Side::Below] {
                reader.hold.side = Some(side);
                out.hidden.extend(
                    reader
                        .lengths(hidden)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|p| p.shape),
                );
            }
        } else if let Some((_, Feature::Ring { at, r })) = found.first() {
            out.hidden.push(Shape::Ring {
                at: *at,
                r: *r,
                arcs: Vec::new(),
                whole: true,
            });
        } else {
            return Err(
                "hide one round feature, or the two features a length runs between".to_owned(),
            );
        }
        return Ok(());
    }
    out.picks.extend(reader.picks()?);
    Ok(())
}

pub(crate) fn asked(
    seen: &Seen<'_>,
    (name, first): (&str, bool),
    count: usize,
    wrong: &mut Vec<String>,
) -> Asked {
    let mut out = Asked::default();
    for node in seen.root.walk().take(count) {
        let Some(Value::List(items)) = node.hint("cad", "dims") else {
            continue;
        };
        let home = node.path.strip_prefix(seen.root.path.as_str());
        let home = home.unwrap_or("").trim_start_matches('.');
        let seen = Seen { home, ..*seen };
        for (index, value) in items.iter().enumerate() {
            if !matches!(value, Value::Record(_)) {
                continue;
            }
            let role = if first {
                ViewRole::First
            } else {
                ViewRole::Other
            };
            if let Ok(steer) = Steer::read(value) {
                if !steer.matches_view(name, role) {
                    continue;
                }
            } else if !first {
                continue;
            }
            if let Err(message) = read(&seen, value, &mut out) {
                wrong.push(format!(
                    "mark {} of `{}{SIZE_LEFT_OUT}: {message}",
                    index + 1,
                    node.path
                ));
            }
        }
    }
    out
}
