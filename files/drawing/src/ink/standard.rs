use std::collections::BTreeMap;
use std::path::Path;

use acadrust::entities::{Dimension, EntityType};
use acadrust::objects::ObjectType;
use acadrust::tables::DimStyle;
use acadrust::{CadDocument, Color};
use arc_cad::{Ink, P2};

use super::{Pen, open, plain, unit};
use crate::Broken;

const NAMES: [(Ink, &str); 8] = [
    (Ink::Outline, "outline"),
    (Ink::Hidden, "hidden"),
    (Ink::Center, "center"),
    (Ink::Dim, "dim"),
    (Ink::Hatch, "hatch"),
    (Ink::Text, "text"),
    (Ink::Frame, "frame"),
    (Ink::Thin, "thin"),
];
const FACTOR: usize = 1377;
const SPACING: [usize; 2] = [130, 196];
const FEW: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Read,
    Measured,
    Missing,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub what: String,
    pub value: String,
    pub how: How,
}

#[derive(Clone, Debug, Default)]
pub struct Standard {
    pub found: Vec<Found>,
    pub block: String,
}

impl Standard {
    fn add(&mut self, what: &str, value: String, how: How) {
        self.found.push(Found {
            what: what.to_owned(),
            value,
            how,
        });
    }

    fn missing(&mut self, what: &str) {
        self.add(
            what,
            "not found, the usual value stays".to_owned(),
            How::Missing,
        );
    }
}

fn short(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn quoted(text: &str) -> Option<String> {
    let odd = |c: char| c == '"' || c == '\\' || c.is_control();
    (!text.is_empty() && !text.contains(odd)).then(|| format!("\"{text}\""))
}

fn most<K: Ord + Clone>(counts: &BTreeMap<K, usize>) -> Option<(K, usize)> {
    let best = counts.iter().max_by_key(|(_, count)| **count)?;
    Some((best.0.clone(), *best.1))
}

fn dims(doc: &CadDocument) -> Option<&DimStyle> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for entity in doc.entities() {
        if let EntityType::Dimension(dim) = entity {
            let dim: &Dimension = dim;
            let name = dim.base().style_name.as_str();
            let parent = name.split_once('$').map_or(name, |(parent, _)| parent);
            *counts.entry(parent.to_owned()).or_default() += 1;
        }
    }
    let used = most(&counts).and_then(|(name, _)| doc.dim_styles.get(&name));
    used.or_else(|| doc.dim_styles.get(&doc.header.current_dimstyle_name))
}

struct Bits<'b>(&'b [u8]);

impl Bits<'_> {
    fn bit(&self, at: usize) -> Option<u8> {
        self.0.get(at / 8).map(|byte| byte >> (7 - at % 8) & 1)
    }

    fn byte(&self, at: usize) -> Option<u8> {
        (at..at + 8).try_fold(0, |sum, at| Some(sum << 1 | self.bit(at)?))
    }

    fn double(&self, at: usize) -> Option<f64> {
        if self.bit(at)? != 0 || self.bit(at + 1)? != 0 {
            return None;
        }
        let mut bytes = [0; 8];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = self.byte(at + 2 + 8 * index)?;
        }
        Some(f64::from_le_bytes(bytes))
    }

    fn number(&self) -> Option<(f64, [f64; 2])> {
        let last = (self.0.len() * 8).checked_sub(FACTOR + 66)?;
        let round = |value: f64| (value * 100.0 - (value * 100.0).round()).abs() < 1e-6;
        (0..=last).find_map(|at| {
            let height = self.double(at).filter(|h| (1.0..=20.0).contains(h))?;
            let [across, up] = SPACING.map(|far| {
                let step = self.double(at + far)?;
                (5.0..=200.0).contains(&step).then_some(step)
            });
            let steps = [across?, up?];
            let sure = (self.double(at + FACTOR)? - 4.0).abs() < 1e-9 && round(height);
            sure.then_some((height, steps))
        })
    }
}

fn stored(doc: &CadDocument) -> Vec<(f64, [f64; 2])> {
    let mut rows: Vec<(bool, (f64, [f64; 2]))> = doc
        .objects
        .values()
        .filter_map(|object| {
            let ObjectType::Unknown {
                type_name,
                raw_dwg_data: Some(data),
                ..
            } = object
            else {
                return None;
            };
            let name = type_name.to_ascii_uppercase();
            if !name.contains("BOMST") {
                return None;
            }
            Some((!name.ends_with("ISO"), Bits(data).number()?))
        })
        .collect();
    rows.sort_by_key(|(other, _)| *other);
    rows.into_iter().map(|(_, row)| row).collect()
}

fn drawn(doc: &CadDocument, text: f64, scale: f64) -> Option<(f64, Vec<P2>)> {
    let mut spots: BTreeMap<String, Vec<(String, P2)>> = BTreeMap::new();
    for entity in doc.model_space_entities() {
        let (words, at, height) = match entity {
            EntityType::Text(own) => (&own.value, own.insertion_point, own.height),
            EntityType::MText(own) => (&own.value, own.insertion_point, own.height),
            _ => continue,
        };
        let words = plain(words).trim().to_owned();
        let height = height * scale;
        let number = (1..=3).contains(&words.len()) && words.chars().all(|c| c.is_ascii_digit());
        if number && height > 1.2 * text {
            let at = P2::new(at.x * scale, at.y * scale);
            spots.entry(short(height)).or_default().push((words, at));
        }
    }
    let (height, spots) = spots.into_iter().max_by_key(|(_, spots)| spots.len())?;
    let mut names: Vec<&String> = spots.iter().map(|(name, _)| name).collect();
    names.sort();
    names.dedup();
    if names.len() < FEW {
        return None;
    }
    let height = height.parse().ok()?;
    Some((height, spots.into_iter().map(|(_, at)| at).collect()))
}

fn apart(spots: &[P2]) -> Option<f64> {
    let mut steps: Vec<f64> = spots
        .iter()
        .enumerate()
        .filter_map(|(index, a)| {
            let others = spots
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index);
            others
                .filter(|(_, b)| (a.x - b.x).abs() < 1.0 || (a.y - b.y).abs() < 1.0)
                .map(|(_, b)| a.to(*b))
                .filter(|far| *far > 1.0)
                .min_by(f64::total_cmp)
        })
        .collect();
    steps.sort_by(f64::total_cmp);
    (steps.len() >= FEW).then(|| steps.get(steps.len() / 2).copied())?
}

fn kind(pen: &Pen<'_>, entity: &EntityType) -> Option<Ink> {
    Some(match entity {
        EntityType::Dimension(_) | EntityType::Leader(_) | EntityType::Tolerance(_) => Ink::Dim,
        EntityType::Hatch(_) => Ink::Hatch,
        EntityType::Text(_) | EntityType::MText(_) => Ink::Text,
        EntityType::Line(_)
        | EntityType::Circle(_)
        | EntityType::Arc(_)
        | EntityType::LwPolyline(_) => match pen.ink(entity) {
            ink @ (Ink::Outline | Ink::Hidden | Ink::Center | Ink::Thin) => ink,
            _ => return None,
        },
        _ => return None,
    })
}

fn color(color: &Color) -> Option<u16> {
    color.index().filter(|index| (1..=255).contains(index))
}

fn dash(doc: &CadDocument, name: &str, paper: f64) -> Option<String> {
    let line = doc.line_types.get(name)?;
    let parts: Vec<f64> = line
        .elements
        .iter()
        .map(|part| part.length.abs() * paper)
        .collect();
    let fine = |part: &f64| (0.2..=60.0).contains(part);
    let even = !parts.is_empty() && parts.len().is_multiple_of(2) && parts.iter().all(fine);
    even.then(|| {
        let parts: Vec<String> = parts
            .iter()
            .map(|part| format!("{} mm", short(*part)))
            .collect();
        format!("[{}]", parts.join(", "))
    })
}

fn layers(doc: &CadDocument, paper: f64, out: &mut Standard) -> Vec<String> {
    let pen = Pen::new(doc);
    let mut counts: BTreeMap<&'static str, BTreeMap<String, usize>> = BTreeMap::new();
    for entity in doc.entities() {
        let layer = &entity.common().layer;
        let plain = layer == "0" || layer.eq_ignore_ascii_case("defpoints");
        let Some(ink) = kind(&pen, entity).filter(|_| !plain) else {
            continue;
        };
        if let Some((_, name)) = NAMES.iter().find(|(known, _)| *known == ink) {
            let rows = counts.entry(name).or_default();
            *rows.entry(layer.clone()).or_default() += 1;
        }
    }
    let mut lines = Vec::new();
    for (_, name) in NAMES {
        let what = format!("layer {name}");
        let found = counts.get(name).and_then(most);
        let Some((layer, count)) = found.filter(|(_, count)| *count >= FEW) else {
            out.missing(&what);
            continue;
        };
        let (Some(row), Some(shown)) = (doc.layers.get(&layer), quoted(&layer)) else {
            out.missing(&what);
            continue;
        };
        let mut parts = vec![format!("name = {shown}")];
        parts.extend(color(&row.color).map(|index| format!("color = {index}")));
        let width = row.line_weight.millimeters().filter(|width| *width > 0.0);
        parts.extend(width.map(|width| format!("width = {} mm", short(width))));
        if let Some(dash) = dash(doc, &row.line_type, paper) {
            parts.extend(quoted(&row.line_type).map(|line| format!("line = {line}")));
            parts.push(format!("dash = {dash}"));
        }
        let value = format!("{{ {} }}", parts.join(", "));
        out.add(
            &what,
            format!("{value}, {count} things lie on it"),
            How::Measured,
        );
        lines.push(format!("      {name} = {value}"));
    }
    lines
}

fn numbers(doc: &CadDocument, text: f64, scale: f64, out: &mut Standard) -> Option<String> {
    let stored = stored(doc);
    let drawn = drawn(doc, text, scale);
    if let Some((height, spots)) = &drawn {
        let value = format!("{} mm high, {} of them", short(*height), spots.len());
        out.add("part numbers drawn", value, How::Measured);
        if let Some(step) = apart(spots) {
            let value = format!("{} mm apart", short(step));
            out.add("part number spacing", value, How::Measured);
        }
    }
    let same = |row: &&(f64, [f64; 2])| {
        let height = drawn.as_ref().map(|(height, _)| *height);
        height.is_some_and(|height| (height - row.0).abs() < 0.05)
    };
    let held = stored.iter().find(same).or_else(|| stored.first());
    let real = drawn.as_ref().map(|(height, _)| *height);
    let height = real.or_else(|| held.map(|row| row.0));
    let step = held.map(|row| row.1[0].max(row.1[1]));
    match held {
        Some((height, [across, up])) => {
            let value = format!(
                "{} mm high, {} x {} mm apart",
                short(*height),
                short(*across),
                short(*up)
            );
            out.add("part numbers in AutoCAD Mechanical", value, How::Read);
        }
        None if drawn.is_none() => out.missing("part numbers"),
        None => {}
    }
    let height = short(height?);
    let mut parts = vec![
        format!("size = {height} mm"),
        format!("small = {height} mm"),
    ];
    parts.extend(step.map(|step| format!("step = {} mm", short(step))));
    Some(format!("number = {{ {} }}", parts.join(", ")))
}

pub fn standard(path: &Path) -> Result<Standard, Broken> {
    let doc = open(path)?;
    let size = unit(doc.header.insertion_units);
    let mut out = Standard::default();
    let mut lines = Vec::new();
    let mut parts = Vec::new();
    let dims = dims(&doc);
    let scale = dims.map_or(1.0, |style| style.dimscale);
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let text = dims.map_or(3.5, |style| style.dimtxt * size);
    if let Some(style) = dims {
        let mm = |value: f64| format!("{} mm", short(value * size));
        for (name, value) in [
            ("text", style.dimtxt),
            ("arrow", style.dimasz),
            ("pitch", style.dimdli),
        ] {
            if value > 0.0 {
                parts.push(format!("{name} = {}", mm(value)));
            }
        }
        if (0..=4).contains(&style.dimdec) {
            parts.push(format!("digits = {}", style.dimdec));
        }
        parts.push(format!("comma = {}", style.dimdsep == 44));
        let value = format!("{{ {} }}", parts.join(", "));
        out.add("sizes", format!("{value}, style {}", style.name), How::Read);
    } else {
        out.missing("sizes");
    }
    let mut rest = Standard::default();
    parts.extend(numbers(&doc, text, size / scale, &mut rest));
    if !parts.is_empty() {
        lines.push(format!("    style = {{ {} }}", parts.join(", ")));
    }
    let font = dims.and_then(|style| doc.text_styles.get(&style.dimtxsty));
    match font.and_then(|font| quoted(&font.font_file)) {
        Some(file) => {
            out.add("font", file.clone(), How::Read);
            lines.push(format!("    font = {file}"));
        }
        None => out.missing("font"),
    }
    let rows = layers(&doc, doc.header.linetype_scale * size / scale, &mut out);
    if !rows.is_empty() {
        lines.push(format!("    layers = {{\n{}\n    }}", rows.join("\n")));
    }
    out.found.append(&mut rest.found);
    out.block = format!("  cad = {{\n{}\n  }}\n", lines.join("\n"));
    Ok(out)
}
