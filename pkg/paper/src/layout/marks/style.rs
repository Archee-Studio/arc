use crate::lower::{Node, Value};

pub(crate) use crate::ink::norm::{HATCH, Number, ROW_LEAST};
pub(crate) use crate::ink::paper::{ARROW, ROW, TEXT};
use crate::layout::marks::say::Written;

const KNOWN: [&str; 10] = [
    "text", "arrow", "gap", "pitch", "digits", "upright", "comma", "chamfer", "number", "hatch",
];

#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub(crate) text: f64,
    pub(crate) arrow: f64,
    pub(crate) gap: f64,
    pub(crate) pitch: f64,
    pub(crate) number: Number,
    pub(crate) hatch: (f64, f64),
    digits: Option<usize>,
    pub(crate) upright: bool,
}

fn number(given: Option<&Value>, text: f64) -> Number {
    let read = |name: &str, times: f64, usual: f64| {
        let found = given.and_then(|rule| rule.field(name)?.number());
        let sized = found.map(|q| {
            if q.dims == [0; 5] {
                q.base * times
            } else {
                q.base
            }
        });
        sized.filter(|size| *size > 0.0).unwrap_or(usual)
    };
    let usual = Number::USUAL;
    let by = text / TEXT;
    let size = read("size", text, usual.size * by);
    let part = |name: &str, ratio: f64| read(name, size, ratio * size) / size;
    let step = part("step", usual.step);
    Number {
        size,
        small: read("small", text, usual.small * by),
        under: read("under", 1.0, usual.under),
        step,
        widest: part("widest", usual.widest).max(step),
        least: part("least", usual.least).min(step),
        shelf: part("shelf", usual.shelf),
        gap: read("gap", text, usual.gap),
        circle: read("circle", text, usual.circle),
        touch: read("touch", 1.0, usual.touch),
    }
}

impl Style {
    pub(crate) fn read(root: &Node, wrong: &mut Vec<String>) -> Self {
        let given = crate::layout::rules::wrap::sheet_hint(root, "style");
        if let Some(Value::Record(fields)) = given {
            for (name, _) in fields {
                if !KNOWN.contains(&name.as_str()) {
                    wrong.push(format!(
                        "`{}.cad.style.{name}` was ignored; a style knows {}",
                        root.path,
                        KNOWN.join(", ")
                    ));
                }
            }
        }
        let field = |name: &str| given.and_then(|style| style.field(name));
        let sized = |name: &str, text: f64, usual: f64| {
            let found = field(name).and_then(Value::number).map(|q| {
                let times = q.dims == [0; 5];
                if times { q.base * text } else { q.base }
            });
            found.filter(|size| *size > 0.0).unwrap_or(usual)
        };
        let text = sized("text", TEXT, TEXT);
        let size = |name: &str, usual: f64| sized(name, text, usual);
        let digits = field("digits").and_then(Value::number);
        Self {
            text,
            arrow: size("arrow", ARROW),
            gap: size("gap", ROW),
            pitch: size("pitch", ROW).max(ROW_LEAST),
            number: number(field("number"), text),
            hatch: match field("hatch") {
                Some(Value::List(gaps)) => match gaps.as_slice() {
                    [Value::Number(one), Value::Number(two)]
                        if one.base > 0.0 && two.base > 0.0 =>
                    {
                        (one.base, two.base)
                    }
                    _ => HATCH,
                },
                _ => HATCH,
            },
            digits: digits.and_then(|q| {
                let same = |n: &u8| (f64::from(*n) - q.base).abs() < 1e-9;
                (0..=4).find(same).map(usize::from)
            }),
            upright: field("upright").and_then(Value::flag) == Some(true),
        }
    }

    pub(crate) fn squeezed(self, row: f64) -> Self {
        let by = row / ROW;
        Self {
            gap: self.gap * by,
            pitch: (self.pitch * by).max(ROW_LEAST),
            ..self
        }
    }

    pub(crate) fn number(&self, written: &Written, value: f64) -> String {
        match self.digits {
            Some(digits) => {
                let text = format!("{value:.digits$}");
                if text.contains('.') {
                    text.trim_end_matches('0').trim_end_matches('.').to_owned()
                } else {
                    text
                }
            }
            None => written.length(value),
        }
    }
}
