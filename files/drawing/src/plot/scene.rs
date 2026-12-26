mod callout;
mod frame;
mod gauge;
mod kinds;
mod mark;
mod named;
mod parts;
mod stack;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use acadrust::entities::{Insert, MText, Table, Text, Viewport};
use acadrust::types::Handle;
use acadrust::{CadDocument, EntityType};
use arc_geom::sheet::{
    Attrib, Block, Color, Item, Layer, Lettering, Look, Mark, Placed, Sheet, Viewport as Window,
};

use super::Painter;
use super::code::{self, Face};
use super::paper::{MODEL, inked, pages, pick, ports, views};
use crate::ink;
use kinds::Grouping;
use mark::{
    all_finite, anchor, attachment, bow, color, curve, decode, fill, filled, finite, flipped, hex,
    layers, lettered, lw_poly, old_poly, oval, round, runs, spoken, units, weight,
};
#[cfg(test)]
use parts::TAG_APP;
use parts::{Tag, bundles, dashes, entity_groups, part_map, tagged};

pub use gauge::{Picture, frame_width, picture, worded};
pub use stack::{Stacked, lined, stacked};

#[cfg(test)]
#[path = "scene.test.rs"]
mod tests;

struct Reader<'d> {
    doc: &'d CadDocument,
    painter: Option<Painter<'d>>,
    layers: HashMap<String, u32>,
    order: Vec<String>,
    blocks: Vec<String>,
    seen: HashSet<String>,
    skipped: BTreeMap<String, u32>,
    frames: HashMap<String, Vec<Item>>,
    next: u64,
}

impl<'d> Reader<'d> {
    fn new(doc: &'d CadDocument, table: &[Layer]) -> Self {
        Self {
            doc,
            painter: None,
            layers: table
                .iter()
                .enumerate()
                .map(|(index, layer)| {
                    (layer.name.clone(), u32::try_from(index).unwrap_or(u32::MAX))
                })
                .collect(),
            order: table.iter().map(|layer| layer.name.clone()).collect(),
            blocks: Vec::new(),
            seen: HashSet::new(),
            skipped: BTreeMap::new(),
            frames: HashMap::new(),
            next: 0,
        }
    }
}

impl Reader<'_> {
    fn layer(&mut self, name: &str) -> u32 {
        if let Some(index) = self.layers.get(name) {
            return *index;
        }
        let index = u32::try_from(self.order.len()).unwrap_or(u32::MAX);
        self.layers.insert(name.to_owned(), index);
        self.order.push(name.to_owned());
        index
    }

    fn skip(&mut self, kind: &str) {
        *self.skipped.entry(kind.to_owned()).or_default() += 1;
    }

    fn use_block(&mut self, name: &str) {
        if self.seen.insert(name.to_ascii_uppercase()) {
            self.blocks.push(name.to_owned());
        }
    }

    fn look(&mut self, entity: &EntityType) -> Look {
        let common = entity.common();
        let linetype = common.linetype.trim();
        Look {
            handle: hex(common.handle),
            layer: self.layer(&common.layer),
            color: color(&common.color),
            linetype: (!linetype.is_empty() && !linetype.eq_ignore_ascii_case("BYLAYER"))
                .then(|| linetype.to_owned()),
            lineweight: weight(common.line_weight),
            stretch: (common.linetype_scale > 0.0 && (common.linetype_scale - 1.0).abs() > 1e-9)
                .then_some(common.linetype_scale),
        }
    }

    fn item(&mut self, entity: &EntityType) -> Option<Item> {
        if matches!(
            entity,
            EntityType::Viewport(_) | EntityType::AttributeDefinition(_)
        ) || entity.common().invisible
        {
            return None;
        }
        let look = self.look(entity);
        let Some(mark) = self.mark(entity, &look) else {
            self.skip(entity.as_entity().entity_type());
            return None;
        };
        if !finite(&mark) {
            self.skip("entity with a coordinate that is not a number");
            return None;
        }
        let id = self.next;
        self.next = self.next.saturating_add(1);
        Some(Item { id, look, mark })
    }

    fn mark(&mut self, entity: &EntityType, look: &Look) -> Option<Mark> {
        Some(match entity {
            EntityType::Line(line) => {
                Mark::Line([line.start.x, line.start.y, line.end.x, line.end.y])
            }
            EntityType::LwPolyline(poly) => lw_poly(poly),
            EntityType::Polyline2D(poly) => old_poly(poly),
            EntityType::Polyline3D(poly) => Mark::Poly {
                points: poly
                    .vertices
                    .iter()
                    .flat_map(|v| [v.position.x, v.position.y])
                    .collect(),
                bulges: Vec::new(),
                closed: poly.is_closed(),
            },
            EntityType::Leader(own) => self.led(own, look)?,
            EntityType::MultiLeader(own) => self.callout(own, look)?,
            EntityType::Circle(circle) => round(circle),
            EntityType::Arc(arc) => bow(arc),
            EntityType::Ellipse(ellipse) => oval(ellipse),
            EntityType::Spline(spline) => Mark::Spline(curve(spline)),
            EntityType::MText(mtext) => Mark::Text(self.mtext(mtext)),
            EntityType::Text(text) => Mark::Text(self.line_text(text)),
            EntityType::Dimension(dim) => self.dimension(dim)?,
            EntityType::Hatch(hatch) => Mark::Hatch(fill(hatch)),
            EntityType::Insert(insert) => Mark::Insert(self.insert(insert)),
            EntityType::Table(table) => Mark::Insert(self.table(table)?),
            EntityType::Point(point) => Mark::Point([point.location.x, point.location.y]),
            EntityType::Solid(solid) => filled(solid),
            EntityType::Tolerance(own) => self.frame(own, look)?,
            _ => return None,
        })
    }

    fn styled(&self, name: &str) -> (Face, f64, f64) {
        let Some(style) = self
            .doc
            .text_styles
            .iter()
            .find(|style| style.name.eq_ignore_ascii_case(name))
        else {
            return (Face::Plain, 1.0, 0.0);
        };
        let font = if style.true_type_font.is_empty() {
            &style.font_file
        } else {
            &style.true_type_font
        };
        let wide = if style.width_factor > 0.0 {
            style.width_factor
        } else {
            1.0
        };
        (code::face(font), wide, style.oblique_angle.to_degrees())
    }

    fn mtext(&self, mtext: &MText) -> Lettering {
        let (face, factor, oblique) = self.styled(&mtext.style);
        let mirror = if flipped(&mtext.normal) { -1.0 } else { 1.0 };
        let (factor, oblique) = (mirror * factor, mirror * oblique);
        let pieces = code::block(&mtext.value, lettered(mtext.height, face));
        Lettering {
            multi: true,
            at: [mtext.insertion_point.x, mtext.insertion_point.y],
            height: mtext.height,
            rotation: mtext.rotation.to_degrees() + if mirror < 0.0 { 180.0 } else { 0.0 },
            text: spoken(&pieces),
            anchor: Some(attachment(mtext.attachment_point)),
            width: (mtext.rectangle_width > 0.0).then_some(mtext.rectangle_width),
            factor,
            oblique,
            runs: runs(&pieces),
        }
    }

    fn line_text(&self, text: &Text) -> Lettering {
        let (face, _, _) = self.styled(&text.style);
        let anchor = anchor(text);
        let at = match (anchor, text.alignment_point) {
            (Some(_), Some(point)) => point,
            _ => text.insertion_point,
        };
        let mirror = if flipped(&text.normal) { -1.0 } else { 1.0 };
        Lettering {
            multi: false,
            at: [mirror * at.x, at.y],
            height: text.height,
            rotation: mirror * text.rotation.to_degrees(),
            text: spoken(&code::line(&text.value, lettered(text.height, face))),
            anchor,
            width: None,
            factor: mirror
                * if text.width_factor > 0.0 {
                    text.width_factor
                } else {
                    1.0
                },
            oblique: mirror * text.oblique_angle.to_degrees(),
            runs: None,
        }
    }

    fn insert(&mut self, insert: &Insert) -> Placed {
        self.use_block(&insert.block_name);
        let attribs = insert
            .attributes
            .iter()
            .filter(|attrib| !attrib.flags.invisible && !self.unplotted(&attrib.common.layer))
            .map(|attrib| {
                let mirror = if flipped(&attrib.normal) { -1.0 } else { 1.0 };
                Attrib {
                    tag: attrib.tag.clone(),
                    text: decode(&attrib.value),
                    at: [mirror * attrib.insertion_point.x, attrib.insertion_point.y],
                    height: attrib.height,
                    rotation: mirror * attrib.rotation.to_degrees(),
                }
            })
            .collect();
        let many = insert.row_count > 1 || insert.column_count > 1;
        let mirror = if flipped(&insert.normal) { -1.0 } else { 1.0 };
        Placed {
            block: insert.block_name.clone(),
            at: [mirror * insert.insert_point.x, insert.insert_point.y],
            scale: [mirror * insert.x_scale(), insert.y_scale()],
            rotation: mirror * insert.rotation.to_degrees(),
            attribs,
            array: many.then(|| {
                [
                    f64::from(insert.row_count),
                    f64::from(insert.column_count),
                    insert.row_spacing,
                    mirror * insert.column_spacing,
                ]
            }),
        }
    }

    fn table(&mut self, table: &Table) -> Option<Placed> {
        self.doc.block_records.get(&table.block_name)?;
        self.use_block(&table.block_name);
        let turn = table.horizontal_direction;
        Some(Placed {
            block: table.block_name.clone(),
            at: [table.insertion_point.x, table.insertion_point.y],
            scale: [1.0, 1.0],
            rotation: turn.y.atan2(turn.x).to_degrees(),
            attribs: Vec::new(),
            array: None,
        })
    }

    fn unplotted(&self, layer: &str) -> bool {
        layer.eq_ignore_ascii_case("PART_REF")
            || self
                .doc
                .layers
                .iter()
                .any(|own| own.name.eq_ignore_ascii_case(layer) && !own.is_plottable)
    }

    fn items(&mut self, handles: &[Handle], parts: Option<&mut Vec<Vec<String>>>) -> Vec<Item> {
        let mut out = Vec::new();
        let mut by_block: HashMap<String, Vec<String>> = HashMap::new();
        let mut parts = parts;
        for handle in handles {
            let Some(entity) = self.doc.get_entity(*handle) else {
                continue;
            };
            let Some(item) = self.item(entity) else {
                continue;
            };
            if let Some(parts) = parts.as_deref_mut() {
                parts.push(self.part_ids(entity, &mut by_block));
            }
            out.push(item);
        }
        out
    }

    fn blocks(&mut self) -> Vec<Block> {
        let mut out = Vec::new();
        let mut index = 0;
        while let Some(name) = self.blocks.get(index).cloned() {
            index += 1;
            if let Some(items) = self.frames.remove(&name) {
                out.push(Block {
                    name,
                    base: None,
                    items,
                });
                continue;
            }
            let Some(record) = self
                .doc
                .block_records
                .iter()
                .find(|block| block.name.eq_ignore_ascii_case(&name))
            else {
                self.skip(&format!("INSERT of missing block {name}"));
                continue;
            };
            let base = self
                .doc
                .get_entity(record.block_entity_handle)
                .and_then(|entity| match entity {
                    EntityType::Block(block) => Some([block.base_point.x, block.base_point.y]),
                    _ => None,
                })
                .filter(|base| base.iter().any(|v| v.abs() > 1e-9));
            let base = match base {
                Some(base) if !all_finite(&base) => {
                    self.skip("BLOCK base point that is not a number");
                    None
                }
                base => base,
            };
            let handles = record.entity_handles.clone();
            let items = self.items(&handles, None);
            out.push(Block { name, base, items });
        }
        out
    }

    fn window(&mut self, port: &Viewport) -> Option<Window> {
        let direction = port.view_direction;
        let length = direction.x.hypot(direction.y).hypot(direction.z);
        let square = direction.x.hypot(direction.y) <= 1e-9 * length;
        let sane = all_finite(&[
            port.center.x,
            port.center.y,
            port.width,
            port.height,
            port.view_center.x,
            port.view_center.y,
            port.view_target.x,
            port.view_target.y,
            port.view_height,
            port.twist_angle,
        ]);
        if !sane || length == 0.0 || !square || direction.z <= 0.0 || port.view_height <= 0.0 {
            return None;
        }
        let frozen = port
            .frozen_layers
            .iter()
            .filter_map(|handle| self.doc.layers.iter().find(|layer| layer.handle == *handle))
            .map(|layer| layer.name.clone())
            .collect::<Vec<_>>();
        let mut frozen: Vec<u32> = frozen.iter().map(|name| self.layer(name)).collect();
        frozen.sort_unstable();
        let window = Window {
            centre: [port.center.x, port.center.y],
            width: port.width,
            height: port.height,
            view: {
                let (sin, cos) = (-port.twist_angle).sin_cos();
                let (x, y) = (port.view_center.x, port.view_center.y);
                [
                    cos.mul_add(x, -sin * y) + port.view_target.x,
                    sin.mul_add(x, cos * y) + port.view_target.y,
                ]
            },
            view_height: port.view_height,
            twist: port.twist_angle.to_degrees(),
            frozen,
        };
        let edges = [
            window.centre[0] - window.width / 2.0,
            window.centre[0] + window.width / 2.0,
            window.centre[1] - window.height / 2.0,
            window.centre[1] + window.height / 2.0,
        ];
        (all_finite(&window.view) && all_finite(&edges)).then_some(window)
    }
}

pub fn scene(path: &Path, about: Option<&str>) -> Result<Option<Sheet>, String> {
    let doc =
        ink::open(path).map_err(|err| format!("{err}\n    fix: give a DXF or DWG drawing\n"))?;
    scene_of(&doc, about)
}

pub fn scene_of(doc: &CadDocument, about: Option<&str>) -> Result<Option<Sheet>, String> {
    let pages = pages(doc);
    let Some(index) = pick(doc, &pages, about)? else {
        return Ok(None);
    };
    let Some(page) = pages.get(index) else {
        return Ok(None);
    };
    let table = layers(doc);
    let mut reader = Reader::new(doc, &table);
    let mut ids = Vec::new();
    let items = reader.items(&page.handles, Some(&mut ids));
    let windows: Vec<Window> = if page.name == MODEL {
        Vec::new()
    } else {
        ports(doc, page)
            .into_iter()
            .filter_map(|port| reader.window(port))
            .collect()
    };
    let model = if windows.is_empty() {
        None
    } else {
        let model = pages
            .iter()
            .find(|own| own.name == MODEL)
            .map(|own| own.handles.clone())
            .unwrap_or_default();
        Some(reader.items(&model, Some(&mut ids)))
    };
    let blocks = reader.blocks();
    let parts = part_map(&ids, &mut reader);
    let drawn = items
        .len()
        .saturating_add(model.as_ref().map_or(0, Vec::len));
    let (groups, group_of) = if parts.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let model = pages
            .iter()
            .find(|own| own.name == MODEL)
            .map(|own| own.handles.as_slice())
            .unwrap_or_default();
        let tagged: Vec<Handle> = model.iter().chain(&page.handles).copied().collect();
        let mut grouping = Grouping::default();
        for (xid, label) in reader.labels(&tagged) {
            grouping.add(&xid, label.as_deref());
        }
        for (xid, _) in &parts {
            grouping.add(xid, None);
        }
        let (groups, of_part) = grouping.groups_of(parts.iter().map(|(xid, _)| xid.as_str()));
        (groups, entity_groups(&parts, &of_part, drawn))
    };
    let inked = inked(doc, &page.handles)?
        .filter(|area| all_finite(&[area.low.x, area.low.y, area.high.x, area.high.y]));
    let (mut low, mut high) = match (inked, windows.is_empty()) {
        (Some(area), _) => ([area.low.x, area.low.y], [area.high.x, area.high.y]),
        (None, true) => ([0.0, 0.0], [1.0, 1.0]),
        (None, false) => ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
    };
    for window in &windows {
        low = [
            low[0].min(window.centre[0] - window.width / 2.0),
            low[1].min(window.centre[1] - window.height / 2.0),
        ];
        high = [
            high[0].max(window.centre[0] + window.width / 2.0),
            high[1].max(window.centre[1] + window.height / 2.0),
        ];
    }
    let mut all = table;
    for name in reader.order.iter().skip(all.len()) {
        all.push(Layer {
            name: name.clone(),
            color: Color::Index(7),
            linetype: "Continuous".to_owned(),
            lineweight: None,
            off: false,
            locked: false,
        });
    }
    let (bundles, labels) = bundles(doc);
    Ok(Some(Sheet {
        units: units(doc.header.insertion_units).to_owned(),
        layout: page.name.clone(),
        views: views(doc, &pages),
        extents: [low[0], low[1], high[0], high[1]],
        layers: all,
        blocks,
        items,
        model,
        viewports: windows,
        parts,
        groups,
        group_of,
        linetypes: dashes(doc),
        paper_dashes: page.name != MODEL && doc.header.paper_space_linetype_scaling,
        bundles,
        labels,
        skipped: reader.skipped.into_iter().collect(),
        next_id: reader.next,
    }))
}
