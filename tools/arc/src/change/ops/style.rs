use std::collections::BTreeMap;

use acadrust::CadDocument;
use acadrust::entities::EntityType;
use acadrust::tables::{Layer, LineType, LineTypeElement};
use acadrust::types::{Color, LineWeight};
use arc_geom::sheet::ops::{LayerAction, LayerVerb, Look, Paint, Props, Role, SheetOp};

use super::super::rename::layer as rename_layer;
use super::Done;
use super::Use;
use super::open;
use super::targets;

const WEIGHTS: [i16; 27] = [
    -3, -2, -1, 0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120,
    140, 158, 200, 211,
];
const KEPT_LAYERS: [&str; 2] = ["0", "DEFPOINTS"];
const LINETYPES: [(&str, &str, &[f64]); 4] = [
    (
        "ACAD_ISO02W100",
        "ISO dash __ __ __ __ __ __ __ __",
        &[12.0, -3.0],
    ),
    (
        "CENTER",
        "Center ____ _ ____ _ ____ _ ____",
        &[31.75, -6.35, 6.35, -6.35],
    ),
    ("DASHED", "Dashed __ __ __ __ __ __ __ __", &[12.7, -6.35]),
    ("HIDDEN", "Hidden __ __ __ __ __ __ __ __", &[6.35, -3.175]),
];

pub(super) fn paint(value: &Paint) -> Done<Color> {
    match value {
        Paint::Index(index) if (0..=256).contains(index) => Ok(Color::from_index(*index)),
        Paint::Index(index) => Err(format!("{index} is not a colour number from 0 to 256")),
        Paint::Rgb(text) => {
            let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6);
            let part = |at: usize| {
                digits
                    .and_then(|digits| digits.get(at..at + 2))
                    .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            };
            match (part(0), part(2), part(4)) {
                (Some(r), Some(g), Some(b)) => Ok(Color::Rgb { r, g, b }),
                _ => Err(format!("{text} is not a colour like #rrggbb")),
            }
        }
    }
}

fn weight(value: i16) -> Done<LineWeight> {
    if WEIGHTS.contains(&value) {
        Ok(LineWeight::from_value(value))
    } else {
        Err(format!("{value} is not a DXF lineweight"))
    }
}

pub(super) fn linetype(doc: &mut CadDocument, name: &str) -> Done<String> {
    for kept in ["ByLayer", "ByBlock", "Continuous"] {
        if name.eq_ignore_ascii_case(kept) {
            return Ok(kept.to_owned());
        }
    }
    if let Some(own) = doc.line_types.get(name) {
        return Ok(own.name.clone());
    }
    let Some((known, about, steps)) = LINETYPES
        .iter()
        .find(|(known, ..)| known.eq_ignore_ascii_case(name))
    else {
        return Err(format!("linetype {name} does not exist"));
    };
    let mut made = LineType::new(*known);
    made.handle = doc.allocate_handle();
    (*about).clone_into(&mut made.description);
    made.elements = steps
        .iter()
        .map(|step| {
            if *step < 0.0 {
                LineTypeElement::space(-step)
            } else {
                LineTypeElement::dash(*step)
            }
        })
        .collect();
    made.pattern_length = steps.iter().map(|step| step.abs()).sum();
    doc.line_types.add(made).map_err(|err| err.to_string())?;
    Ok((*known).to_owned())
}

pub(super) fn layer_named(doc: &CadDocument, name: &str) -> Done<String> {
    doc.layers
        .get(name)
        .map(|own| own.name.clone())
        .ok_or_else(|| format!("layer {name} does not exist"))
}

pub(super) fn propped(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &BTreeMap<String, String>,
    props: &Props,
) -> Done<()> {
    let layer = props
        .layer
        .as_deref()
        .map(|name| {
            let real = layer_named(doc, name)?;
            open(doc, &real)?;
            Ok::<_, String>(real)
        })
        .transpose()?;
    let color = props.color.as_ref().map(paint).transpose()?;
    let line = props
        .linetype
        .as_deref()
        .map(|name| linetype(doc, name))
        .transpose()?;
    let weight = props.lineweight.map(weight).transpose()?;
    for handle in targets(doc, op, names, Use::Change)? {
        if let Some(entity) = doc.get_entity_mut(handle) {
            let common = entity.common_mut();
            if let Some(layer) = &layer {
                common.layer.clone_from(layer);
                common.layer_handle = None;
            }
            if let Some(color) = color {
                common.color = color;
                common.color_name = None;
                common.color_book_handle = None;
            }
            if let Some(line) = &line {
                common.linetype.clone_from(line);
                common.linetype_handle = None;
            }
            if let Some(weight) = weight {
                common.line_weight = weight;
            }
        }
    }
    Ok(())
}

pub(super) fn looked(doc: &mut CadDocument, entity: &mut EntityType, look: &Look) -> Done<()> {
    let layer = layer_named(doc, &look.layer)?;
    open(doc, &layer)?;
    let color = look.color.as_ref().map(paint).transpose()?;
    let line = look
        .linetype
        .as_deref()
        .map(|name| linetype(doc, name))
        .transpose()?;
    let weight = look.lineweight.map(weight).transpose()?;
    let pace = look.linetype_scale;
    if pace.is_some_and(|pace| !pace.is_finite() || pace <= 0.0) {
        return Err("a line type scale must be more than 0".to_owned());
    }
    let common = entity.common_mut();
    common.layer = layer;
    common.layer_handle = None;
    if let Some(color) = color {
        common.color = color;
        common.color_name = None;
        common.color_book_handle = None;
    }
    if let Some(line) = line {
        common.linetype = line;
        common.linetype_handle = None;
    }
    if let Some(weight) = weight {
        common.line_weight = weight;
    }
    if let Some(pace) = pace {
        common.linetype_scale = pace;
    }
    Ok(())
}

fn role_layer(name: &str, role: Option<Role>) -> (i16, &'static str, i16) {
    let role = role.unwrap_or(match name.to_uppercase().as_str() {
        "OUTLINE" => Role::Outline,
        "HIDDEN" => Role::Hidden,
        "CENTER" => Role::Center,
        "HATCH" => Role::Hatch,
        "DIM" => Role::Dim,
        "TEXT" => Role::Text,
        _ => Role::Thin,
    });
    match role {
        Role::Outline => (7, "Continuous", 50),
        Role::Hidden => (7, "ACAD_ISO02W100", 25),
        Role::Center => (7, "CENTER", 25),
        Role::Cut => (7, "Continuous", 70),
        Role::Thin | Role::Hatch | Role::Dim | Role::Text => (7, "Continuous", 25),
    }
}

pub(super) fn layered(doc: &mut CadDocument, action: &LayerAction) -> Done<()> {
    let name = action.name.trim();
    if action.action == LayerVerb::New {
        if doc.layers.contains(name) {
            return Ok(());
        }
        if name.is_empty() || name.chars().any(|letter| "<>/\\\":;?*|=`".contains(letter)) {
            return Err(format!("{name} is not a layer name"));
        }
        let (color, line, width) = role_layer(name, action.role);
        let line = linetype(doc, line)?;
        let mut layer = Layer::new(name);
        layer.handle = doc.allocate_handle();
        layer.color = Color::from_index(color);
        layer.line_type = line;
        layer.line_weight = LineWeight::from_value(width);
        return doc.layers.add(layer).map_err(|err| err.to_string());
    }
    let real = layer_named(doc, name)?;
    let current = doc.header.current_layer_name.eq_ignore_ascii_case(&real);
    match action.action {
        LayerVerb::New => {}
        LayerVerb::Lock | LayerVerb::Unlock => {
            if let Some(own) = doc.layers.get_mut(&real) {
                own.flags.locked = action.action == LayerVerb::Lock;
            }
        }
        LayerVerb::Freeze if current => {
            return Err(format!(
                "layer {real} is the current layer and cannot be frozen"
            ));
        }
        LayerVerb::Freeze | LayerVerb::Thaw => {
            if let Some(own) = doc.layers.get_mut(&real) {
                own.flags.frozen = action.action == LayerVerb::Freeze;
            }
        }
        LayerVerb::Current => {
            if doc.layers.get(&real).is_some_and(|own| own.flags.frozen) {
                return Err(format!("layer {real} is frozen and cannot be current"));
            }
            let handle = doc.layers.get(&real).map(|own| own.handle);
            doc.header.current_layer_name.clone_from(&real);
            if let Some(handle) = handle {
                doc.header.current_layer_handle = handle;
            }
        }
        LayerVerb::Color => {
            let color = paint(action.color.as_ref().ok_or("say the colour")?)?;
            if let Some(own) = doc.layers.get_mut(&real) {
                own.color = color;
                own.color_name = None;
                own.book_name = None;
            }
        }
        LayerVerb::Linetype => {
            let line = linetype(doc, action.linetype.as_deref().ok_or("say the linetype")?)?;
            if let Some(own) = doc.layers.get_mut(&real) {
                own.line_type = line;
            }
        }
        LayerVerb::Lineweight => {
            let width = weight(action.lineweight.ok_or("say the lineweight")?)?;
            if let Some(own) = doc.layers.get_mut(&real) {
                own.line_weight = width;
            }
        }
        LayerVerb::Rename => {
            let new = action
                .new_name
                .as_deref()
                .map(str::trim)
                .filter(|new| !new.is_empty())
                .ok_or("say the new name")?;
            if KEPT_LAYERS
                .iter()
                .any(|kept| kept.eq_ignore_ascii_case(&real))
            {
                return Err(format!("layer {real} keeps its name"));
            }
            if !new.eq_ignore_ascii_case(&real) && doc.layers.contains(new) {
                return Err(format!("layer {new} exists already"));
            }
            rename_layer(doc, &real, new)?;
        }
    }
    Ok(())
}
