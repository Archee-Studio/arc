mod code;
mod dash;
mod hatch;
mod lead;
mod paper;
mod scene;
mod shape;
#[cfg(test)]
#[path = "plot/table.test.rs"]
mod table;
mod text;
mod way;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use acadrust::entities::{Dimension, EntityCommon, EntityType, Insert};
use acadrust::tables::{BlockRecord, Layer, LineType, TextStyle};
use acadrust::types::{Color, Handle, LineWeight, Transform, Vector3};
use acadrust::{CadDocument, objects::ObjectType};
use arc_cad::{Font, Mark, P2, Step};

pub use paper::{CloseUp, Plotted, close_up, plot, plots};
pub(crate) use paper::{Leaf, leaves, piled};
pub use paper::{Opening, Space, space};
pub use scene::{Picture, Stacked, frame_width, lined, picture, scene, scene_of, stacked, worded};

use crate::ring::Area;
use dash::dashed;
use shape::{Pen, Shape, UP, shape};
use text::Line;
use way::{Ends, flat, straight};

const NESTED: usize = 16;
const PLAIN: f64 = 0.25;
const HAIR: f64 = 0.09;

#[derive(Clone, Debug)]
struct Look {
    layer: String,
    width: f64,
    line: String,
    stretch: f64,
    gray: f64,
}

struct Painter<'d> {
    doc: &'d CadDocument,
    font: Font,
    blocks: HashMap<String, &'d BlockRecord>,
    layers: HashMap<String, &'d Layer>,
    lines: HashMap<String, &'d LineType>,
    styles: HashMap<String, &'d TextStyle>,
    order: HashMap<Handle, u64>,
    frozen: Vec<Handle>,
    window: Option<Area>,
    pattern: f64,
    colored: bool,
    depth: usize,
    marks: Vec<Mark>,
    missed: BTreeMap<String, usize>,
    strange: BTreeSet<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hidden {
    Skip,
    Keep,
}

fn area(points: impl Iterator<Item = P2>) -> Option<Area> {
    points
        .map(|p| Area { low: p, high: p })
        .reduce(Area::joined)
}

fn ends(step: &Step) -> Option<P2> {
    match *step {
        Step::Move(p) | Step::Line(p) | Step::Curve(_, _, p) => Some(p),
        Step::Close => None,
    }
}

fn middles(step: &Step) -> Vec<P2> {
    match *step {
        Step::Curve(a, b, p) => vec![a, b, p],
        Step::Move(p) | Step::Line(p) => vec![p],
        Step::Close => Vec::new(),
    }
}

impl<'d> Painter<'d> {
    fn new(doc: &'d CadDocument) -> Result<Self, String> {
        let mut order = HashMap::new();
        for object in doc.objects.values() {
            if let ObjectType::SortEntitiesTable(table) = object {
                order.extend(
                    table
                        .entries()
                        .map(|one| (one.entity_handle, one.sort_handle.value())),
                );
            }
        }
        let blocks = doc.block_records.iter();
        let layers = doc.layers.iter();
        let lines = doc.line_types.iter();
        let styles = doc.text_styles.iter();
        Ok(Self {
            doc,
            font: Font::new()?,
            blocks: blocks.map(|one| (one.name.to_uppercase(), one)).collect(),
            layers: layers.map(|one| (one.name.to_uppercase(), one)).collect(),
            lines: lines.map(|one| (one.name.to_uppercase(), one)).collect(),
            styles: styles.map(|one| (one.name.to_uppercase(), one)).collect(),
            order,
            frozen: Vec::new(),
            window: None,
            pattern: 1.0,
            colored: false,
            depth: 0,
            marks: Vec::new(),
            missed: BTreeMap::new(),
            strange: BTreeSet::new(),
        })
    }

    fn look(&self) -> Look {
        Look {
            layer: "0".to_owned(),
            width: PLAIN,
            line: "CONTINUOUS".to_owned(),
            stretch: 1.0,
            gray: 0.0,
        }
    }

    fn area_of(&self, mark: &Mark) -> Option<Area> {
        match mark {
            Mark::Line { steps, .. }
            | Mark::Area(steps)
            | Mark::EvenOdd(steps)
            | Mark::Shade { steps, .. } => area(steps.iter().flat_map(middles)),
            Mark::Letters { text, place } => {
                let way = way::Way(*place);
                let long = self.font.long(text);
                let spots = [(0.0, -0.2), (long, -0.2), (long, 0.8), (0.0, 0.8)];
                area(spots.iter().map(|(x, y)| way.at(*x, *y)))
            }
            Mark::Text(..) | Mark::Clip(_) | Mark::Free => None,
        }
    }

    fn push(&mut self, mark: Mark) {
        if let Some(window) = self.window
            && let Some(own) = self.area_of(&mark)
            && (own.high.x < window.low.x
                || own.high.y < window.low.y
                || own.low.x > window.high.x
                || own.low.y > window.high.y)
        {
            return;
        }
        self.marks.push(mark);
    }

    fn miss(&mut self, name: &str, count: usize) {
        *self.missed.entry(name.to_owned()).or_default() += count;
    }

    fn gray(&self, color: Color) -> f64 {
        let tone = |(r, g, b): (u8, u8, u8)| {
            let sum = f64::from(r).mul_add(0.3, f64::from(g) * 0.59);
            f64::from(b).mul_add(0.11, sum) / 255.0
        };
        match color {
            Color::Rgb { r, g, b } => tone((r, g, b)),
            Color::Index(7) => 0.0,
            Color::Index(_) if self.colored => color.rgb().map_or(0.0, tone),
            _ => 0.0,
        }
    }

    fn seen(&self, common: &EntityCommon, parent: &Look, hidden: Hidden) -> Option<Look> {
        let layer = if common.layer == "0" && self.depth > 0 {
            parent.layer.clone()
        } else {
            common.layer.to_uppercase()
        };
        let own = self.layers.get(&layer);
        if let Some(own) = own {
            let frozen = own.flags.frozen || self.frozen.contains(&own.handle);
            let off = own.flags.off || !own.is_plottable || layer == "DEFPOINTS";
            if frozen || (hidden == Hidden::Skip && off) {
                return None;
            }
        }
        let by_layer = own.map_or(LineWeight::Default, |own| own.line_weight);
        let weight = |weight: LineWeight| weight.millimeters().map_or(PLAIN, |w| w.max(HAIR));
        let width = match common.line_weight {
            LineWeight::ByLayer => weight(by_layer),
            LineWeight::ByBlock => parent.width,
            other => weight(other),
        };
        let line = match common.linetype.to_uppercase().as_str() {
            "" | "BYLAYER" => own
                .map_or("CONTINUOUS", |own| own.line_type.as_str())
                .to_uppercase(),
            "BYBLOCK" => parent.line.clone(),
            other => other.to_owned(),
        };
        let gray = match common.color {
            Color::ByLayer => own.map_or(0.0, |own| self.gray(own.color)),
            Color::ByBlock => parent.gray,
            other => self.gray(other),
        };
        Some(Look {
            layer,
            width,
            line,
            stretch: if common.linetype_scale > 0.0 {
                common.linetype_scale
            } else {
                1.0
            },
            gray,
        })
    }

    fn dashes(&self, look: &Look) -> Vec<f64> {
        let Some(line) = self.lines.get(&look.line) else {
            return Vec::new();
        };
        let scale = self.pattern * look.stretch;
        let parts = line.elements.iter().map(|part| part.length * scale);
        let parts: Vec<f64> = parts.collect();
        if parts.iter().any(|part| *part < 0.0) {
            parts
        } else {
            Vec::new()
        }
    }

    fn stroke(&mut self, steps: Vec<Step>, look: &Look) {
        let dashes = self.dashes(look);
        let steps = if dashes.is_empty() {
            steps
        } else {
            dashed(&flat(&steps, 1.0), &dashes).unwrap_or(steps)
        };
        self.push(Mark::Line {
            steps,
            width: look.width,
            dash: Vec::new(),
        });
    }

    fn shaped(&mut self, made: Shape, look: &Look) {
        for run in made.runs {
            let still = run.iter().filter_map(ends);
            let still = area(still).is_none_or(|own| own.low.to(own.high) < 1e-6);
            if !still {
                self.stroke(run, look);
            }
        }
        for area in made.areas {
            self.push(Mark::Area(area));
        }
    }

    fn inside(&mut self, handles: &[Handle], parent: &Look, go: &Transform) {
        if self.depth >= NESTED {
            self.miss("a block nested too deep", 1);
            return;
        }
        self.depth += 1;
        let doc = self.doc;
        for handle in handles {
            if let Some(entity) = doc.get_entity(*handle) {
                self.visit(entity, parent, go);
            }
        }
        self.depth -= 1;
    }

    fn sheet(&mut self, handles: &[Handle], go: &Transform) {
        let mut handles = handles.to_vec();
        if handles.iter().any(|handle| self.order.contains_key(handle)) {
            handles.sort_by_key(|handle| {
                self.order
                    .get(handle)
                    .copied()
                    .unwrap_or_else(|| handle.value())
            });
        }
        let look = self.look();
        let doc = self.doc;
        for handle in handles {
            if let Some(entity) = doc.get_entity(handle) {
                self.visit(entity, &look, go);
            }
        }
    }

    fn insert(&mut self, own: &Insert, look: &Look, parent: &Look, go: &Transform) {
        let Some(block) = self.blocks.get(&own.block_name.to_uppercase()).copied() else {
            self.miss(&format!("the missing block {}", own.block_name), 1);
            return;
        };
        if block.entity_handles.is_empty() && block.flags.is_xref {
            self.miss(&format!("the outside drawing {}", own.block_name), 1);
        }
        let base = match self.doc.get_entity(block.block_entity_handle) {
            Some(EntityType::Block(head)) => head.base_point,
            _ => block.base_point,
        };
        let back = Transform::from_translation(Vector3::new(-base.x, -base.y, -base.z));
        let mut one = own.clone();
        for at in own.array_points() {
            one.insert_point = at;
            let place = back.then(&one.get_transform()).then(go);
            self.inside(&block.entity_handles, look, &place);
        }
        for value in own.attributes.iter().filter(|one| !one.flags.invisible) {
            let Some(look) = self.seen(&value.common, parent, Hidden::Skip) else {
                continue;
            };
            match &value.embedded_mtext {
                Some(text) => {
                    self.block(text, go);
                }
                None => self.line(&Line::value(value), go),
            }
            drop(look);
        }
    }

    fn dimension(&mut self, own: &Dimension, look: &Look, go: &Transform) {
        let name = own.base().block_name.to_uppercase();
        match self.blocks.get(&name).copied() {
            Some(block) if !block.entity_handles.is_empty() => {
                self.inside(&block.entity_handles, look, go);
            }
            _ => self.miss("DIMENSION without a picture", 1),
        }
    }

    fn visit(&mut self, entity: &EntityType, parent: &Look, go: &Transform) {
        let common = entity.common();
        if common.invisible {
            return;
        }
        let hidden = if matches!(entity, EntityType::Insert(_)) {
            Hidden::Keep
        } else {
            Hidden::Skip
        };
        let Some(look) = self.seen(common, parent, hidden) else {
            return;
        };
        match entity {
            EntityType::Insert(own) => self.insert(own, &look, parent, go),
            EntityType::Dimension(own) => self.dimension(own, &look, go),
            EntityType::Text(own) => self.line(&Line::text(own), go),
            EntityType::MText(own) => {
                self.block(own, go);
            }
            EntityType::AttributeEntity(own) if !own.flags.invisible => {
                self.line(&Line::value(own), go);
            }
            EntityType::AttributeDefinition(own)
                if !own.flags.invisible && (self.depth == 0 || own.flags.constant) =>
            {
                self.line(&Line::tag(own), go);
            }
            EntityType::Hatch(own) => self.hatch(own, &look, go),
            EntityType::Leader(own) => self.leader(own, &look, go),
            EntityType::MultiLeader(own) => self.callout(own, &look, go),
            EntityType::Tolerance(own) => self.cells(own, go),
            EntityType::Table(own) => {
                let name = own.block_name.to_uppercase();
                let Some(block) = self.blocks.get(&name).copied() else {
                    self.miss("ACAD_TABLE without a picture", 1);
                    return;
                };
                let turn = own.horizontal_direction;
                let place = Transform::from_rotation(UP, turn.y.atan2(turn.x))
                    .then(&Transform::from_translation(own.insertion_point))
                    .then(go);
                self.inside(&block.entity_handles, &look, &place);
            }
            EntityType::Wipeout(own) => {
                let points = own.world_boundary_vertices().into_iter().map(|p| {
                    let p = go.apply(p);
                    P2::new(p.x, p.y)
                });
                let steps = straight(&points.collect::<Vec<P2>>(), Ends::Shut);
                self.push(Mark::Shade { steps, gray: 1.0 });
            }
            EntityType::Viewport(_)
            | EntityType::Block(_)
            | EntityType::BlockEnd(_)
            | EntityType::Seqend(_)
            | EntityType::Point(_)
            | EntityType::AttributeEntity(_)
            | EntityType::AttributeDefinition(_)
            | EntityType::Light(_)
            | EntityType::ViewBorder(_) => {}
            other => {
                let pen = if self.dashes(&look).is_empty() {
                    Pen::Solid
                } else {
                    Pen::Dashed
                };
                match shape(other, go, pen) {
                    Some(made) => self.shaped(made, &look),
                    None => {
                        let name = match other {
                            EntityType::Unknown(own) => own.dxf_name.clone(),
                            own => own.as_entity().entity_type().to_owned(),
                        };
                        self.miss(&name, 1);
                    }
                }
            }
        }
    }
}
