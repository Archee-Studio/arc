mod mark;
mod open;
mod port;
mod standard;
mod unfold;

pub(crate) use mark::{Kind, Lead, Mark, shape, stretch, worded};
pub(crate) use open::open;
pub(crate) use port::{Window, factor, inks, named_ink, window};
pub use standard::{Found, How, Standard, standard};
pub(crate) use unfold::unfolded;

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;
use std::path::Path;

use acadrust::entities::{BoundaryEdge, Dimension, EntityType, Hatch};
use acadrust::tables::BlockRecord;
use acadrust::types::{Transform, Vector3};
use acadrust::{CadDocument, Handle};
use arc_cad::{Ink, P2, Path2, Stroke};

use crate::Broken;
use crate::ring::Area;

const NESTED: usize = 6;
const TINY: f64 = 1e-6;
const CENTERS: [&str; 7] = [
    "center", "dashdot", "phantom", "chain", "iso04", "iso08", "iso10",
];
const DASHES: [&str; 5] = ["hidden", "dashed", "dot", "iso02", "iso03"];

#[derive(Clone, Debug)]
pub(crate) struct Word {
    pub(crate) text: String,
    pub(crate) at: P2,
    pub(crate) height: f64,
    pub(crate) paper: bool,
}

impl Word {
    pub(crate) fn area(&self) -> Area {
        let count = u32::try_from(self.text.chars().count()).unwrap_or(u32::MAX);
        let long = f64::from(count.min(60)) * 0.7 * self.height;
        Area {
            low: self.at.shift(-long / 2.0, 0.0),
            high: self.at.shift(long, self.height),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Size {
    pub(crate) text: String,
    pub(crate) value: f64,
    pub(crate) at: P2,
}

#[derive(Debug, Default)]
pub(crate) struct Drawing {
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) fills: Vec<Vec<Vec<Path2>>>,
    pub(crate) sizes: Vec<Size>,
    pub(crate) words: Vec<Word>,
    pub(crate) other: BTreeMap<&'static str, usize>,
    pub(crate) bare: bool,
    pub(crate) marks: Vec<Mark>,
    pub(crate) leads: Vec<Lead>,
    pub(crate) bends: Vec<Stroke>,
    pub(crate) signs: Vec<Path2>,
    pub(crate) fields: Vec<(String, String)>,
}

struct Layer {
    line: String,
    weight: Option<f64>,
    ink: Option<Ink>,
}

struct Pen<'d> {
    doc: &'d CadDocument,
    size: f64,
    layers: HashMap<String, Layer>,
    blocks: HashMap<String, &'d BlockRecord>,
    heavy: f64,
    out: Drawing,
}

fn named(name: &str) -> Option<Ink> {
    let name = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["dim"]) {
        Some(Ink::Dim)
    } else if has(&["hatch", "section_fill"]) {
        Some(Ink::Hatch)
    } else if has(&["center", "centre", "axis", "axes"]) {
        Some(Ink::Center)
    } else if has(&["hidden"]) {
        Some(Ink::Hidden)
    } else if has(&["frame", "border", "title", "viewport", "defpoints"]) {
        Some(Ink::Frame)
    } else if has(&["text", "note"]) {
        Some(Ink::Text)
    } else if has(&["thin", "leader"]) {
        Some(Ink::Thin)
    } else {
        None
    }
}

fn dashed(line: &str) -> Option<Ink> {
    let line = line.to_ascii_lowercase();
    if CENTERS.iter().any(|word| line.contains(word)) {
        Some(Ink::Center)
    } else if DASHES.iter().any(|word| line.contains(word)) {
        Some(Ink::Hidden)
    } else {
        None
    }
}

pub fn pictured(doc: &mut CadDocument) {
    let names: HashMap<Handle, String> = doc
        .block_records
        .iter()
        .map(|block| (block.handle, block.name.clone()))
        .collect();
    for entity in doc.entities_mut() {
        if let EntityType::Table(own) = entity {
            let name = own.block_record_handle.and_then(|block| names.get(&block));
            if let Some(name) = name.filter(|_| own.block_name.is_empty()) {
                own.block_name.clone_from(name);
            }
        }
    }
}

pub(crate) const fn unit(code: i16) -> f64 {
    match code {
        1 => 25.4,
        2 => 304.8,
        5 => 10.0,
        6 => 1000.0,
        9 => 0.0254,
        13 => 0.001,
        14 => 100.0,
        _ => 1.0,
    }
}

pub(crate) fn plain(text: &str) -> String {
    let mut out = String::new();
    let text = text
        .replace("%%c", "\u{2300}")
        .replace("%%C", "\u{2300}")
        .replace("%%d", "\u{b0}")
        .replace("%%D", "\u{b0}")
        .replace("%%p", "\u{b1}")
        .replace("%%P", "\u{b1}")
        .replace("\\P", "\n");
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' => {}
            '\\' => {
                let mut ahead = chars.clone();
                if ahead.next().is_some_and(|c| "LlOoKk~".contains(c)) {
                    chars = ahead;
                    continue;
                }
                for next in chars.by_ref() {
                    if next == ';' {
                        break;
                    }
                }
            }
            c => out.push(c),
        }
    }
    out.trim().to_owned()
}

pub(crate) fn arc(center: P2, radius: f64, from: f64, sweep: f64) -> Path2 {
    Path2::Arc {
        center,
        radius,
        from,
        sweep,
    }
}

fn bow(a: P2, b: P2, bulge: f64) -> Path2 {
    if bulge.abs() < 1e-9 {
        return Path2::Line(a, b);
    }
    let sweep = 4.0 * bulge.atan();
    let reach = a.to(b) * bulge.mul_add(-bulge, 1.0) / (4.0 * bulge);
    let center = a.mix(b, 0.5).along(a.way(b).left(), reach);
    arc(
        center,
        center.to(a),
        (a.y - center.y).atan2(a.x - center.x),
        sweep,
    )
}

fn chain(points: &[(P2, f64)]) -> Vec<Path2> {
    points
        .iter()
        .zip(points.iter().skip(1))
        .filter(|((a, _), (b, _))| a.to(*b) > TINY)
        .map(|((a, bulge), (b, _))| bow(*a, *b, *bulge))
        .collect()
}

impl Pen<'_> {
    fn spot(&self, go: &Transform, p: Vector3) -> P2 {
        let p = go.apply(p);
        P2::new(p.x * self.size, p.y * self.size)
    }

    fn flat(&self, go: &Transform, x: f64, y: f64) -> P2 {
        self.spot(go, Vector3::new(x, y, 0.0))
    }

    fn round(&self, go: &Transform, center: P2, r: f64, from: f64, sweep: f64) -> Path2 {
        let place = |angle: f64| {
            let p = center.polar(r, angle);
            self.flat(go, p.x, p.y)
        };
        let middle = self.flat(go, center.x, center.y);
        let start = place(from);
        let (one, two) = (place(0.0), place(TAU / 4.0));
        let turn = (one.x - middle.x)
            .mul_add(two.y - middle.y, -((one.y - middle.y) * (two.x - middle.x)));
        arc(
            middle,
            middle.to(start),
            (start.y - middle.y).atan2(start.x - middle.x),
            if turn < 0.0 { -sweep } else { sweep },
        )
    }

    fn weight(&self, entity: &EntityType) -> Option<f64> {
        let common = entity.common();
        common.line_weight.millimeters().or_else(|| {
            let layer = self.layers.get(&common.layer)?;
            layer.weight
        })
    }

    fn ink(&self, entity: &EntityType) -> Ink {
        let common = entity.common();
        let layer = self.layers.get(&common.layer);
        let own = common.linetype.to_ascii_lowercase();
        let line = if own.is_empty() || own == "bylayer" {
            layer.map_or("", |layer| layer.line.as_str())
        } else {
            own.as_str()
        };
        if let Some(ink) = dashed(line).or_else(|| layer.and_then(|layer| layer.ink)) {
            return ink;
        }
        match self.weight(entity) {
            Some(weight) if weight < 0.7 * self.heavy => Ink::Thin,
            _ => Ink::Outline,
        }
    }

    fn paths(&self, entity: &EntityType, go: &Transform) -> Option<Vec<Path2>> {
        Some(match entity {
            EntityType::Line(line) => {
                let (a, b) = (self.spot(go, line.start), self.spot(go, line.end));
                if a.to(b) > TINY {
                    vec![Path2::Line(a, b)]
                } else {
                    Vec::new()
                }
            }
            EntityType::Circle(circle) => {
                let center = P2::new(circle.center.x, circle.center.y);
                vec![self.round(go, center, circle.radius, 0.0, TAU)]
            }
            EntityType::Arc(arc) => {
                let sweep = (arc.end_angle - arc.start_angle).rem_euclid(TAU);
                let sweep = if sweep < 1e-9 { TAU } else { sweep };
                let center = P2::new(arc.center.x, arc.center.y);
                vec![self.round(go, center, arc.radius, arc.start_angle, sweep)]
            }
            EntityType::Ellipse(oval) => {
                let center = self.spot(go, oval.center);
                let tip = self.spot(go, oval.center + oval.major_axis);
                let sweep = (oval.end_parameter - oval.start_parameter).rem_euclid(TAU);
                vec![Path2::Ellipse {
                    center,
                    major: P2::new(tip.x - center.x, tip.y - center.y),
                    ratio: oval.minor_axis_ratio,
                    from: oval.start_parameter,
                    sweep: if sweep < 1e-9 { TAU } else { sweep },
                }]
            }
            EntityType::LwPolyline(line) => {
                let mut points: Vec<(P2, f64)> = line
                    .vertices
                    .iter()
                    .map(|v| (self.flat(go, v.location.x, v.location.y), v.bulge))
                    .collect();
                if line.is_closed {
                    points.extend(points.first().copied());
                }
                chain(&points)
            }
            EntityType::Polyline2D(line) => {
                let mut points: Vec<(P2, f64)> = line
                    .vertices
                    .iter()
                    .map(|v| (self.flat(go, v.location.x, v.location.y), v.bulge))
                    .collect();
                if line.is_closed() {
                    points.extend(points.first().copied());
                }
                chain(&points)
            }
            _ => return None,
        })
    }

    fn fill(&self, hatch: &Hatch, go: &Transform) -> Vec<Vec<Path2>> {
        let mut loops = Vec::new();
        for path in &hatch.paths {
            let mut out = Vec::new();
            for edge in &path.edges {
                match edge {
                    BoundaryEdge::Line(line) => out.push(Path2::Line(
                        self.flat(go, line.start.x, line.start.y),
                        self.flat(go, line.end.x, line.end.y),
                    )),
                    BoundaryEdge::CircularArc(bow) => {
                        let center = P2::new(bow.center.x, bow.center.y);
                        let (from, to) = (bow.start_angle, bow.end_angle);
                        let sweep = (to - from).rem_euclid(TAU);
                        let sweep = if sweep < 1e-9 { TAU } else { sweep };
                        let from = if bow.counter_clockwise { from } else { -from };
                        let sweep = if bow.counter_clockwise { sweep } else { -sweep };
                        out.push(self.round(go, center, bow.radius, from, sweep));
                    }
                    BoundaryEdge::Polyline(line) => {
                        let mut points: Vec<(P2, f64)> = line
                            .vertices
                            .iter()
                            .map(|v| (self.flat(go, v.x, v.y), v.z))
                            .collect();
                        if line.is_closed {
                            points.extend(points.first().copied());
                        }
                        out.extend(chain(&points));
                    }
                    _ => {}
                }
            }
            loops.push(out);
        }
        loops
    }

    fn size(&mut self, dim: &Dimension) {
        let base = dim.base();
        let real = match dim {
            Dimension::Linear(dim) => dim.measurement(),
            Dimension::Aligned(dim) => dim.measurement(),
            Dimension::Radius(dim) => dim.measurement(),
            Dimension::Diameter(dim) => dim.measurement(),
            _ => return,
        };
        let value = real * self.size;
        let shown = format!("{value:.2}");
        let shown = shown.trim_end_matches('0').trim_end_matches('.');
        let text = match base.text_override() {
            None | Some("") => shown.to_owned(),
            Some(text) => plain(&text.replace("<>", shown)),
        };
        self.out.sizes.push(Size {
            text,
            value,
            at: P2::new(
                base.text_middle_point.x * self.size,
                base.text_middle_point.y * self.size,
            ),
        });
    }

    fn visit(&mut self, entity: &EntityType, go: &Transform, depth: usize) {
        if entity.common().invisible {
            return;
        }
        let mut word = |text: &str, at: Vector3, height: f64| {
            let at = self.spot(go, at);
            self.out.words.push(Word {
                text: plain(text),
                at,
                height: height * self.size,
                paper: false,
            });
        };
        match entity {
            EntityType::Insert(insert) => {
                let doc = self.doc;
                let found = self
                    .blocks
                    .get(&insert.block_name.to_ascii_lowercase())
                    .copied();
                let Some(block) = found.filter(|_| depth < NESTED) else {
                    return;
                };
                let base = match doc.get_entity(block.block_entity_handle) {
                    Some(EntityType::Block(head)) => head.base_point,
                    _ => block.base_point,
                };
                let back = Transform::from_translation(Vector3::new(-base.x, -base.y, -base.z));
                let inner = back.then(&insert.get_transform()).then(go);
                for handle in &block.entity_handles {
                    if let Some(child) = doc.get_entity(*handle) {
                        self.visit(child, &inner, depth + 1);
                    }
                }
            }
            EntityType::Text(text) => word(
                &text.value,
                text.alignment_point.unwrap_or(text.insertion_point),
                text.height,
            ),
            EntityType::MText(text) => word(&text.value, text.insertion_point, text.height),
            EntityType::Dimension(dim) => {
                self.size(dim);
                self.mark(dim, go);
            }
            EntityType::Hatch(hatch) => {
                let fill = self.fill(hatch, go);
                self.out.fills.push(fill);
            }
            EntityType::Leader(_) => self.lead(entity, go),
            EntityType::Solid(_)
            | EntityType::Viewport(_)
            | EntityType::Point(_)
            | EntityType::AttributeDefinition(_)
            | EntityType::Block(_)
            | EntityType::BlockEnd(_)
            | EntityType::XLine(_)
            | EntityType::Ray(_) => {}
            other => {
                let Some(paths) = self.paths(other, go) else {
                    self.lead(other, go);
                    if let EntityType::Spline(spline) = other {
                        self.bend(spline, go);
                    }
                    let name = other.as_entity().entity_type();
                    *self.out.other.entry(name).or_default() += 1;
                    return;
                };
                let ink = self.ink(other);
                self.out
                    .strokes
                    .extend(paths.into_iter().map(|path| Stroke { ink, path }));
            }
        }
    }
}

fn layers(doc: &CadDocument) -> HashMap<String, Layer> {
    doc.layers
        .iter()
        .map(|layer| {
            let row = Layer {
                line: layer.line_type.to_ascii_lowercase(),
                weight: layer.line_weight.millimeters(),
                ink: named(&layer.name),
            };
            (layer.name.clone(), row)
        })
        .collect()
}

impl<'d> Pen<'d> {
    fn new(doc: &'d CadDocument) -> Self {
        let code = doc.header.insertion_units;
        let blocks = doc
            .block_records
            .iter()
            .map(|block| (block.name.to_ascii_lowercase(), block))
            .collect();
        let mut pen = Self {
            doc,
            size: unit(code),
            layers: layers(doc),
            blocks,
            heavy: 0.0,
            out: Drawing {
                bare: code == 0,
                ..Drawing::default()
            },
        };
        pen.heavy = doc
            .model_space_entities()
            .filter(|entity| pen.ink(entity) == Ink::Outline)
            .filter_map(|entity| pen.weight(entity))
            .fold(0.0, f64::max);
        pen
    }
}

pub(crate) fn read(path: &Path) -> Result<Drawing, Broken> {
    if path
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("pdf"))
    {
        return crate::pdf::read(path);
    }
    Ok(sketch(&open(path)?))
}

fn fields(doc: &CadDocument) -> Vec<(String, String)> {
    let paper = doc.entities_in_block("*Paper_Space");
    let held = paper.filter_map(|entity| match entity {
        EntityType::Insert(own) => Some(&own.attributes),
        _ => None,
    });
    held.flatten()
        .map(|own| (own.tag.clone(), plain(&own.value)))
        .collect()
}

pub(crate) fn sketch(doc: &CadDocument) -> Drawing {
    let mut pen = Pen::new(doc);
    let model: Vec<&EntityType> = doc.model_space_entities().collect();
    let still = Transform::identity();
    for entity in &model {
        pen.visit(entity, &still, 0);
    }
    pen.size = 1.0;
    pen.out.fields = fields(doc);
    let paper = doc.entities_in_block("*Paper_Space");
    for entity in paper.flat_map(|entity| unfolded(doc, entity, 0)) {
        if let EntityType::Text(text) = &entity {
            pen.out.words.push(Word {
                text: plain(&text.value),
                at: P2::new(text.insertion_point.x, text.insertion_point.y),
                height: text.height,
                paper: true,
            });
        } else if let Some(paths) = pen.paths(&entity, &still) {
            pen.out.signs.extend(paths);
        }
    }
    pen.out
}
