use acadrust::types::{Color, LineWeight};
use acadrust::{CadDocument, Vector3};
use arc_design::{Quantity, Value};

use crate::change::doc::sheet::home;

pub(super) type Done<T> = Result<T, String>;

pub(super) fn long(name: &str, value: &Value) -> Done<f64> {
    let like = Quantity::length(1.0).dims;
    value
        .number()
        .filter(|own| own.dims == like || (own.dims == [0; 5] && own.base == 0.0))
        .map(|own| own.base)
        .ok_or_else(|| format!("`{name}` needs a length such as 5 mm, got {value}"))
}

pub(super) fn size(name: &str, value: &Value) -> Done<f64> {
    let own = long(name, value)?;
    if own > 0.0 {
        Ok(own)
    } else {
        Err(format!("`{name}` must be more than 0"))
    }
}

pub(super) fn turn(name: &str, value: &Value) -> Done<f64> {
    value
        .number()
        .and_then(Quantity::angle)
        .ok_or_else(|| format!("`{name}` needs an angle such as 90 deg, got {value}"))
}

pub(super) fn plain(name: &str, value: &Value) -> Done<f64> {
    value
        .number()
        .filter(|own| own.dims == [0; 5])
        .map(|own| own.base)
        .ok_or_else(|| format!("`{name}` needs a plain number, got {value}"))
}

pub(super) fn text<'v>(name: &str, value: &'v Value) -> Done<&'v str> {
    value
        .text()
        .ok_or_else(|| format!("`{name}` needs a text in quotes, got {value}"))
}

pub(super) fn flag(name: &str, value: &Value) -> Done<bool> {
    value
        .flag()
        .ok_or_else(|| format!("`{name}` is true or false, got {value}"))
}

pub(super) fn point(name: &str, value: &Value) -> Done<Vector3> {
    if let Value::List(items) = value
        && let [x, y] = items.as_slice()
    {
        return Ok(Vector3::new(long(name, x)?, long(name, y)?, 0.0));
    }
    Err(format!(
        "`{name}` needs a place such as [10 mm, 5 mm], got {value}"
    ))
}

pub(super) fn points(name: &str, value: &Value) -> Done<Vec<Vector3>> {
    match value {
        Value::List(items) if items.len() > 1 => {
            items.iter().map(|item| point(name, item)).collect()
        }
        _ => Err(format!("`{name}` needs two places or more, got {value}")),
    }
}

pub(super) fn colour(value: &Value) -> Done<Color> {
    let wrong =
        || format!("`color` is 1 to 255, \"#rrggbb\", \"by layer\" or \"by block\", got {value}");
    if let Some(text) = value.text() {
        let rest = match text {
            "by layer" => return Ok(Color::ByLayer),
            "by block" => return Ok(Color::ByBlock),
            _ => text.strip_prefix('#').filter(|own| own.len() == 6),
        };
        let part = |at: usize| {
            let pair = rest.and_then(|own| own.get(at..at + 2))?;
            u8::from_str_radix(pair, 16).ok()
        };
        let (r, g, b) = (part(0), part(2), part(4));
        return Ok(Color::Rgb {
            r: r.ok_or_else(wrong)?,
            g: g.ok_or_else(wrong)?,
            b: b.ok_or_else(wrong)?,
        });
    }
    let own = plain("color", value)?;
    (1..=255_u8)
        .find(|index| (f64::from(*index) - own).abs() < 1e-9)
        .map(Color::Index)
        .ok_or_else(wrong)
}

pub(super) fn weight(value: &Value) -> Done<LineWeight> {
    if let Some(text) = value.text() {
        return match text {
            "by layer" => Ok(LineWeight::ByLayer),
            "by block" => Ok(LineWeight::ByBlock),
            "default" => Ok(LineWeight::Default),
            _ => Err(format!("`weight` is a width such as 0.5 mm, got {value}")),
        };
    }
    let own = long("weight", value)? * 100.0;
    let known: [i16; 24] = [
        0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158,
        200, 211,
    ];
    known
        .into_iter()
        .find(|width| (f64::from(*width) - own).abs() < 0.01)
        .map(LineWeight::Value)
        .ok_or_else(|| {
            format!("{value} is no line width a DWG can hold; 0.25, 0.35, 0.5 and 0.7 mm are")
        })
}

pub(super) fn layer(doc: &CadDocument, name: &str) -> Done<String> {
    let held = doc.layers.get(name).map(|own| own.name.clone());
    held.ok_or_else(|| format!("the drawing has no layer `{name}`"))
}

pub(super) fn linetype(doc: &CadDocument, name: &str) -> Done<String> {
    let same = name.to_lowercase().replace(' ', "");
    if same == "bylayer" {
        return Ok("ByLayer".to_owned());
    }
    if same == "byblock" {
        return Ok("ByBlock".to_owned());
    }
    let held = doc.line_types.get(name).map(|own| own.name.clone());
    held.ok_or_else(|| {
        let all: Vec<&str> = doc.line_types.names().take(12).collect();
        format!(
            "the drawing has no linetype `{name}`; it has {}",
            all.join(", ")
        )
    })
}

pub(super) fn style(doc: &CadDocument, name: &str) -> Done<String> {
    let held = doc.text_styles.get(name).map(|own| own.name.clone());
    held.ok_or_else(|| format!("the drawing has no text style `{name}`"))
}

pub(super) fn block(doc: &CadDocument, name: &str) -> Done<String> {
    let held = doc.block_records.get(name);
    let held = held.filter(|own| home(doc, own.handle).0 == "block");
    held.map(|own| own.name.clone())
        .ok_or_else(|| format!("the drawing has no block `{name}`"))
}
