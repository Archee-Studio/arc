use std::collections::BTreeMap;

use acadrust::entities::EntityCommon;
use acadrust::types::{Color, LineWeight};
use acadrust::{CadDocument, EntityType};
use arc_cad::Ink;

use super::Inked;
use crate::ink::{inks, named_ink};

fn most(doc: &CadDocument) -> BTreeMap<&'static str, (EntityCommon, String)> {
    let mut seen: BTreeMap<&'static str, Vec<(usize, EntityCommon, String)>> = BTreeMap::new();
    for (ink, entity) in inks(doc) {
        let common = entity.common();
        let style = match &entity {
            EntityType::Text(text) => text.style.clone(),
            EntityType::MText(text) => text.style.clone(),
            _ => String::new(),
        };
        let rows = seen.entry(ink.layer()).or_default();
        let same = rows.iter_mut().find(|(_, own, held)| {
            own.layer == common.layer
                && own.linetype == common.linetype
                && own.color == common.color
                && own.line_weight == common.line_weight
                && *held == style
        });
        match same {
            Some(row) => row.0 += 1,
            None => rows.push((1, common.clone(), style)),
        }
    }
    let best = seen.into_iter().filter_map(|(ink, rows)| {
        let (_, common, style) = rows.into_iter().max_by_key(|row| row.0)?;
        Some((ink, (common, style)))
    });
    best.collect()
}

const fn pattern(ink: Ink) -> Option<&'static str> {
    match ink {
        Ink::Hidden => Some("DASHED"),
        Ink::Center => Some("CENTER"),
        _ => None,
    }
}

struct Pens<'d> {
    doc: &'d CadDocument,
    known: BTreeMap<&'static str, (EntityCommon, String)>,
    lines: Vec<Ink>,
}

impl Pens<'_> {
    fn pen(&mut self, ink: Ink) -> EntityCommon {
        if let Some((common, _)) = self.known.get(ink.layer()) {
            return common.clone();
        }
        let own = self.doc.layers.iter().find(|layer| {
            named_ink(&layer.name, &layer.line_type) == Some(ink) && !layer.flags.frozen
        });
        let mut pen = EntityCommon::default();
        "0".clone_into(&mut pen.layer);
        if let Some(layer) = own {
            pen.layer.clone_from(&layer.name);
        } else {
            let base = match ink {
                Ink::Hatch | Ink::Dim | Ink::Text => Ink::Dim,
                _ => Ink::Outline,
            };
            if let Some((common, _)) = self.known.get(base.layer()) {
                pen = common.clone();
            }
            if ink != Ink::Outline {
                pen.line_weight = LineWeight::Value(25);
            }
        }
        if let Some(name) = pattern(ink)
            && own.is_none_or(|layer| named_ink("", &layer.line_type) != Some(ink))
        {
            let mut lines = self.doc.line_types.iter();
            let line = lines.find(|line| named_ink("", &line.name) == Some(ink));
            pen.linetype = line.map_or_else(
                || {
                    self.lines.push(ink);
                    name.to_owned()
                },
                |line| line.name.clone(),
            );
        }
        self.known.insert(ink.layer(), (pen.clone(), String::new()));
        pen
    }
}

pub(super) fn inked(
    doc: &CadDocument,
    fresh: Vec<(Ink, EntityType)>,
    said: &mut Vec<String>,
) -> Inked {
    let mut pens = Pens {
        doc,
        known: most(doc),
        lines: Vec::new(),
    };
    let style = pens.known.get(Ink::Text.layer());
    let style = style.map(|(_, style)| style.clone());
    let style = style.unwrap_or_else(|| "Standard".to_owned());
    let mut out = Inked::default();
    let mut layers: Vec<String> = Vec::new();
    for (ink, mut entity) in fresh {
        if matches!(entity, EntityType::Dimension(_) | EntityType::Leader(_)) {
            continue;
        }
        let pen = pens.pen(ink);
        let shown = format!(
            "{} lines on layer {}",
            ink.layer().to_lowercase(),
            pen.layer
        );
        if matches!(ink, Ink::Outline | Ink::Hidden | Ink::Center) && !layers.contains(&shown) {
            layers.push(shown);
        }
        if let EntityType::Text(text) = &mut entity {
            text.style.clone_from(&style);
        }
        let common = entity.common_mut();
        common.layer = pen.layer;
        common.linetype = pen.linetype;
        common.linetype_scale = pen.linetype_scale;
        common.color = if pen.color == Color::ByBlock {
            Color::ByLayer
        } else {
            pen.color
        };
        common.line_weight = pen.line_weight;
        out.entities.push(entity);
    }
    out.lines = pens.lines;
    if !layers.is_empty() {
        said.push(layers.join(", "));
    }
    out
}
