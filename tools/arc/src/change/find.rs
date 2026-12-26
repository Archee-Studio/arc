use std::collections::BTreeSet;

use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle};
use arc_design::Value;

use super::facts::{self, Facts, colour, long, plain, text, weight};
use crate::change::doc::sheet::home;

pub(super) const KINDS: [&str; 25] = [
    "entity",
    "line",
    "xline",
    "ray",
    "circle",
    "arc",
    "ellipse",
    "polyline",
    "spline",
    "text",
    "size",
    "leader",
    "hatch",
    "insert",
    "attribute",
    "field",
    "table",
    "cell",
    "point",
    "solid",
    "tolerance",
    "viewport",
    "other",
    "layer",
    "balloon",
];
pub(super) const MORE: [&str; 2] = ["style", "block"];

pub(super) const FACTS: [&str; 51] = [
    "handle", "of", "layer", "color", "linetype", "weight", "space", "within", "at", "x", "y",
    "from", "to", "length", "angle", "d", "r", "start", "end", "ratio", "points", "closed",
    "width", "text", "shown", "height", "style", "tag", "block", "scale", "pattern", "form",
    "value", "line", "left", "right", "bottom", "top", "name", "on", "frozen", "locked", "font",
    "count", "row", "column", "entities", "copies", "number", "plotted", "hit",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Drawn(Handle),
    Attribute(Handle, usize),
    Cell(Handle, usize, usize),
    Layer(Handle),
    Style(Handle),
    Block(Handle),
    Balloon(Handle),
}

#[derive(Clone)]
pub(super) struct Found {
    pub(super) target: Target,
    pub(super) kind: &'static str,
    pub(super) facts: Facts,
}

impl Found {
    pub(super) fn fact(&self, name: &str) -> Option<&Value> {
        let held = self.facts.iter().find(|(own, _)| *own == name);
        held.map(|(_, value)| value)
    }

    pub(super) fn label(&self) -> String {
        let name = self.fact("name").or_else(|| self.fact("handle"));
        let name = name.map_or_else(String::new, |value| match value {
            Value::Text(text) => text.clone(),
            other => other.to_string(),
        });
        format!("{} {name}", self.kind)
    }
}

pub(super) fn hidden(doc: &CadDocument) -> BTreeSet<Handle> {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let mut owners = BTreeSet::new();
    for entity in doc.entities() {
        match entity {
            EntityType::Dimension(own) => {
                names.insert(&own.base().block_name);
            }
            EntityType::Table(own) => owners.extend(own.block_record_handle),
            _ => {}
        }
    }
    let records = names.iter().filter_map(|name| doc.block_records.get(name));
    owners.extend(records.map(|record| record.handle));
    owners
}

fn attribute(insert: &acadrust::entities::Insert, at: usize, doc: &CadDocument) -> Option<Found> {
    let own = EntityType::AttributeEntity(insert.attributes.get(at)?.clone());
    let (space, within) = home(doc, insert.common.owner_handle);
    let mut facts = facts::facts(&own, (space, &within), doc);
    facts.push(("block", text(&insert.block_name)));
    Some(Found {
        target: Target::Attribute(insert.common.handle, at),
        kind: "attribute",
        facts,
    })
}

fn cell(table: &acadrust::entities::Table, row: usize, column: usize) -> Option<Found> {
    let own = table.rows.get(row)?.cells.get(column)?;
    let words = own.contents.first()?.value.text.as_str();
    let number = |at: usize| plain((0..=at).skip(1).fold(1.0, |sum, _| sum + 1.0));
    Some(Found {
        target: Target::Cell(table.common.handle, row, column),
        kind: "cell",
        facts: vec![
            (
                "handle",
                text(&format!(
                    "{:X}.{}.{}",
                    table.common.handle.value(),
                    row + 1,
                    column + 1
                )),
            ),
            ("layer", text(&table.common.layer)),
            ("row", number(row)),
            ("column", number(column)),
            ("text", text(words)),
            ("shown", text(&facts::bare(words))),
        ],
    })
}

fn layer(own: &acadrust::Layer) -> Found {
    Found {
        target: Target::Layer(own.handle),
        kind: "layer",
        facts: vec![
            ("name", text(&own.name)),
            ("color", colour(own.color)),
            ("linetype", text(&own.line_type)),
            ("weight", weight(own.line_weight)),
            ("on", Value::Flag(!own.flags.off)),
            ("frozen", Value::Flag(own.flags.frozen)),
            ("locked", Value::Flag(own.flags.locked)),
            ("plotted", Value::Flag(own.is_plottable)),
        ],
    }
}

fn style(own: &acadrust::TextStyle) -> Found {
    Found {
        target: Target::Style(own.handle),
        kind: "style",
        facts: vec![
            ("name", text(&own.name)),
            ("font", text(&own.font_file)),
            ("height", long(own.height)),
            ("width", plain(own.width_factor)),
        ],
    }
}

fn block(own: &acadrust::BlockRecord) -> Found {
    let count = own.entity_handles.iter().fold(0.0, |sum, _| sum + 1.0);
    Found {
        target: Target::Block(own.handle),
        kind: "block",
        facts: vec![("name", text(&own.name)), ("entities", plain(count))],
    }
}

pub(super) fn tell(target: &Target, doc: &CadDocument) -> Option<Found> {
    match target {
        Target::Drawn(handle) => {
            let entity = doc.get_entity(*handle)?;
            let (space, within) = home(doc, entity.common().owner_handle);
            Some(Found {
                target: target.clone(),
                kind: facts::kind(entity),
                facts: facts::facts(entity, (space, &within), doc),
            })
        }
        Target::Attribute(handle, at) => match doc.get_entity(*handle)? {
            EntityType::Insert(own) => attribute(own, *at, doc),
            _ => None,
        },
        Target::Cell(handle, row, column) => match doc.get_entity(*handle)? {
            EntityType::Table(own) => cell(own, *row, *column),
            _ => None,
        },
        Target::Layer(handle) => doc
            .layers
            .iter()
            .find(|own| own.handle == *handle)
            .map(layer),
        Target::Style(handle) => {
            let mut styles = doc.text_styles.iter();
            styles.find(|own| own.handle == *handle).map(style)
        }
        Target::Balloon(handle) => crate::change::text::balloon::tell(*handle, doc),
        Target::Block(handle) => {
            let mut blocks = doc.block_records.iter();
            blocks.find(|own| own.handle == *handle).map(block)
        }
    }
}

pub(super) fn all(kind: &str, doc: &CadDocument) -> Vec<Found> {
    if kind == crate::change::text::balloon::KIND {
        return crate::change::text::balloon::all(doc);
    }
    let mut targets: Vec<Target> = Vec::new();
    match kind {
        "layer" => targets.extend(doc.layers.iter().map(|own| Target::Layer(own.handle))),
        "style" => targets.extend(doc.text_styles.iter().map(|own| Target::Style(own.handle))),
        "block" => {
            let named = doc
                .block_records
                .iter()
                .filter(|own| !own.name.starts_with('*'));
            targets.extend(named.map(|own| Target::Block(own.handle)));
        }
        _ => {
            let hidden = hidden(doc);
            for entity in doc.entities() {
                let common = entity.common();
                if facts::marker(entity) || hidden.contains(&common.owner_handle) {
                    continue;
                }
                match (kind, entity) {
                    ("attribute", EntityType::Insert(own)) => targets.extend(
                        (0..own.attributes.len()).map(|at| Target::Attribute(common.handle, at)),
                    ),
                    ("cell", EntityType::Table(own)) => {
                        for (row, held) in own.rows.iter().enumerate() {
                            let cells = 0..held.cells.len();
                            targets.extend(cells.map(|at| Target::Cell(common.handle, row, at)));
                        }
                    }
                    _ if kind == "entity" || kind == facts::kind(entity) => {
                        targets.push(Target::Drawn(common.handle));
                    }
                    _ => {}
                }
            }
        }
    }
    targets
        .iter()
        .filter_map(|target| tell(target, doc))
        .collect()
}
