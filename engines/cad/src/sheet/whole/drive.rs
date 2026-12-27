use arc_design::{Node, Quantity, Value};
use arc_syntax::unit;

pub use arc_design::Spin;

use super::text;
use crate::figure::Figure;

const FLOOR: f64 = 1000.0;
const MOST: f64 = 1e6;
const TITLE: &str = "Technical data";
const PEAK: &str = "Technical data at the highest load";

fn asked(root: &Node) -> Option<&Value> {
    crate::wrap::sheet_hint(root, "shafts")
}

#[must_use]
pub fn shafts(root: &Node) -> Vec<Spin> {
    arc_design::shafts(root, asked(root))
}

pub(super) fn columns(root: &Node) -> Vec<(String, Spin)> {
    arc_design::columns(root, asked(root))
}

#[must_use]
pub fn drive(root: &Node) -> bool {
    shafts(root).len() >= 2
}

fn neat(value: f64) -> f64 {
    if value <= 0.0 {
        return value;
    }
    let mut step = 1.0;
    while value * step < FLOOR && step < MOST {
        step *= 10.0;
    }
    (value * step).round() / step
}

fn shown(base: f64, name: &str, figure: Figure) -> Value {
    let Some(found) = unit(name) else {
        return Value::Text(String::new());
    };
    let quantity = Quantity {
        base: neat(base / found.factor) * found.factor,
        dims: found.dims,
        unit: Some(name.to_owned()),
        fit: None,
        worked: true,
    };
    Value::Text(figure.value(&Value::Number(quantity)))
}

pub(super) fn table(
    (cols, peak): (&[(String, Spin)], bool),
    setup: &Value,
    figure: Figure,
) -> Value {
    let units = setup
        .field("units")
        .cloned()
        .unwrap_or(Value::Record(Vec::new()));
    let power = text(&units, "power", "kW");
    let speed = text(&units, "speed", "rpm");
    let torque = text(&units, "torque", "Nm");
    let text = |words: &str| Value::Text(words.to_owned());
    let mut head = vec![text(&self::text(setup, "head", ""))];
    head.extend(cols.iter().map(|(name, _)| text(name)));
    let line = |name: &str, cells: Vec<Value>| {
        let mut out = vec![text(name)];
        out.extend(cells);
        Value::List(out)
    };
    let ratios = std::iter::once(text("")).chain(cols.windows(2).map(|pair| match pair {
        [(_, a), (_, b)] => {
            Value::Text(figure.value(&Value::Number(Quantity::plain(neat(a.speed / b.speed)))))
        }
        _ => text(""),
    }));
    let body = vec![
        Value::List(head),
        line(
            "Power",
            cols.iter()
                .map(|(_, row)| shown(row.power(), &power, figure))
                .collect(),
        ),
        line("Ratio", ratios.collect()),
        line(
            "Speed",
            cols.iter()
                .map(|(_, row)| shown(row.speed, &speed, figure))
                .collect(),
        ),
        line(
            "Torque",
            cols.iter()
                .map(|(_, row)| shown(row.torque, &torque, figure))
                .collect(),
        ),
    ];
    let plain = self::text(setup, "title", TITLE);
    let title = if peak && plain == TITLE {
        self::text(setup, "peak", PEAK)
    } else {
        plain
    };
    let first = setup
        .field("first")
        .and_then(Value::number)
        .map_or(34.0, |q| q.base);
    let each = setup
        .field("each")
        .and_then(Value::number)
        .map_or(24.0, |q| q.base);
    let mut widths = vec![Value::Number(Quantity::length(first))];
    widths.extend(cols.iter().map(|_| Value::Number(Quantity::length(each))));
    let mut fields = vec![
        ("title".to_owned(), text(&title)),
        (
            "place".to_owned(),
            text(&self::text(setup, "place", "top right")),
        ),
        ("widths".to_owned(), Value::List(widths)),
        ("rows".to_owned(), Value::List(body)),
    ];
    fields.retain(|(_, value)| !matches!(value, Value::Text(words) if words.is_empty()));
    Value::Record(fields)
}

#[cfg(test)]
#[path = "drive.test.rs"]
mod tests;
