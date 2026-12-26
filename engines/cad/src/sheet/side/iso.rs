use arc_design::{Node, Quantity, Value};

use super::super::plan::Paper;
use super::super::table::{Laid, Table};
use super::Block;
use super::place;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::limit::general_limit;
use crate::paper::{Anchor, Item, Words};
use crate::standard::Margins;
use crate::tongue::Tongue;

const BAND: f64 = 5.0;
const FILING: f64 = 20.0;
const LABEL_H: f64 = 2.5;
const TRI_HALF: f64 = 2.0;

const LINEAR: [(&str, f64); 8] = [
    ("0.5-3", 1.5),
    (">3-6", 5.0),
    (">6-30", 20.0),
    (">30-120", 80.0),
    (">120-400", 250.0),
    (">400-1000", 600.0),
    (">1000-2000", 1500.0),
    (">2000-4000", 3000.0),
];

const TABLE_WIDTHS: [f64; 9] = [22.0, 13.0, 13.0, 13.0, 16.0, 17.0, 18.0, 19.0, 19.0];
const ROUGH_CLASSES: [(&str, &str, f64); 5] = [
    ("Ra 12.5", "N10", 2.0),
    ("6.3", "N9", 1.0),
    ("3.2", "N8", 2.0),
    ("1.6", "N7", 2.0),
    ("0.8", "N6", 1.0),
];

fn grid_counts(wide: f64) -> (usize, usize) {
    if wide <= 300.0 {
        (6, 4)
    } else if wide <= 450.0 {
        (8, 6)
    } else if wide <= 620.0 {
        (12, 8)
    } else if wide <= 880.0 {
        (16, 12)
    } else {
        (24, 16)
    }
}

fn zone_letter(index: usize) -> String {
    let mut out = String::new();
    if let Some(ch) = ('A'..='Z').nth(index) {
        out.push(ch);
    } else {
        out.push('Z');
    }
    out
}

fn parse_left(value: &Value, margins: Margins) -> Option<f64> {
    match value {
        Value::Flag(true) => Some(FILING.max(margins.left)),
        Value::Flag(false) => None,
        Value::Record(_) => {
            if value.field("enabled").and_then(Value::flag) == Some(false) {
                return None;
            }
            let filing = value.field("filing").and_then(Value::flag) != Some(false);
            Some(if filing {
                FILING.max(margins.left)
            } else {
                margins.left
            })
        }
        _ => None,
    }
}

fn draw_triangles(items: &mut Vec<Item>, (left, right, bottom, top): (f64, f64, f64, f64)) {
    let mid_x = f64::midpoint(left, right);
    let mid_y = f64::midpoint(bottom, top);
    let (out_l, out_r, out_b, out_t) = (left - BAND, right + BAND, bottom - BAND, top + BAND);
    items.extend([
        Item::Fill(vec![
            P2::new(mid_x - TRI_HALF, out_b),
            P2::new(mid_x + TRI_HALF, out_b),
            P2::new(mid_x, bottom),
        ]),
        Item::Fill(vec![
            P2::new(mid_x - TRI_HALF, out_t),
            P2::new(mid_x + TRI_HALF, out_t),
            P2::new(mid_x, top),
        ]),
        Item::Fill(vec![
            P2::new(out_l, mid_y - TRI_HALF),
            P2::new(out_l, mid_y + TRI_HALF),
            P2::new(left, mid_y),
        ]),
        Item::Fill(vec![
            P2::new(out_r, mid_y - TRI_HALF),
            P2::new(out_r, mid_y + TRI_HALF),
            P2::new(right, mid_y),
        ]),
    ]);
}

pub(super) fn zones(root: &Node, (_, wide, high): Paper) -> Option<Block> {
    let margins = Margins::read(root);
    let left = parse_left(crate::wrap::sheet_hint(root, "zones")?, margins)?;
    let (right, bottom, top) = (wide - margins.right, margins.bottom, high - margins.top);
    let (inner_w, inner_h) = (right - left, top - bottom);
    if inner_w <= 0.0 || inner_h <= 0.0 {
        return None;
    }
    let (cols, rows) = grid_counts(wide);
    let (out_l, out_r, out_b, out_t) = (left - BAND, right + BAND, bottom - BAND, top + BAND);
    let mut items = Vec::new();
    let mut line = |a: P2, b: P2| {
        items.push(Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Line(a, b),
        }));
    };
    let corners = [
        P2::new(out_l, out_b),
        P2::new(out_r, out_b),
        P2::new(out_r, out_t),
        P2::new(out_l, out_t),
    ];
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        line(*a, *b);
    }
    let cols_f = f64::from(u32::try_from(cols).unwrap_or(6));
    let rows_f = f64::from(u32::try_from(rows).unwrap_or(4));
    for i in 1..cols {
        let x = left + inner_w * f64::from(u32::try_from(i).unwrap_or(0)) / cols_f;
        line(P2::new(x, out_b), P2::new(x, bottom));
        line(P2::new(x, top), P2::new(x, out_t));
    }
    for j in 1..rows {
        let y = bottom + inner_h * f64::from(u32::try_from(j).unwrap_or(0)) / rows_f;
        line(P2::new(out_l, y), P2::new(left, y));
        line(P2::new(right, y), P2::new(out_r, y));
    }
    let mut word = |at: P2, text: String| {
        items.push(Item::Words(Words {
            at,
            text,
            height: LABEL_H,
            turn: 0.0,
            anchor: Anchor::Middle,
            ink: Ink::Text,
        }));
    };
    for i in 0..cols {
        let x = left + inner_w * (f64::from(u32::try_from(i).unwrap_or(0)) + 0.5) / cols_f;
        let label = (i + 1).to_string();
        word(P2::new(x, out_b + 1.25), label.clone());
        word(P2::new(x, top + 1.25), label);
    }
    for r in 0..rows {
        let y = top - inner_h * (f64::from(u32::try_from(r).unwrap_or(0)) + 0.5) / rows_f - 1.25;
        let label = zone_letter(r);
        word(P2::new(out_l + BAND / 2.0, y), label.clone());
        word(P2::new(right + BAND / 2.0, y), label);
    }
    draw_triangles(&mut items, (left, right, bottom, top));
    Some(Block {
        area: Box2 {
            low: P2::new(left, bottom),
            high: P2::new(right, top),
        },
        items,
        span: super::Span::Outer,
    })
}

fn parse_class(raw: &str) -> Option<char> {
    let lower = raw.trim().to_ascii_lowercase();
    let tail = lower
        .split_once("2768")
        .map_or(lower.as_str(), |(_, rest)| {
            let rest = rest.trim_start_matches(['-', ' ', '_']);
            rest.strip_prefix("1-")
                .or_else(|| rest.strip_prefix("1 "))
                .unwrap_or(rest)
        })
        .trim_start_matches(['-', ' ', '_']);
    let ch = tail.chars().next()?;
    matches!(ch, 'f' | 'm' | 'c' | 'v').then_some(ch)
}

fn radii_limits(class: char) -> [&'static str; 3] {
    match class {
        'f' | 'm' => ["\u{b1}0.2", "\u{b1}0.5", "\u{b1}1"],
        _ => ["\u{b1}0.4", "\u{b1}1", "\u{b1}2"],
    }
}

fn angle_limits(class: char) -> [&'static str; 5] {
    match class {
        'f' | 'm' => [
            "\u{b1}1\u{b0}",
            "\u{b1}0\u{b0}30'",
            "\u{b1}0\u{b0}20'",
            "\u{b1}0\u{b0}10'",
            "\u{b1}0\u{b0}5'",
        ],
        'c' => [
            "\u{b1}1\u{b0}30'",
            "\u{b1}1\u{b0}",
            "\u{b1}0\u{b0}30'",
            "\u{b1}0\u{b0}15'",
            "\u{b1}0\u{b0}10'",
        ],
        _ => [
            "\u{b1}3\u{b0}",
            "\u{b1}2\u{b0}",
            "\u{b1}1\u{b0}",
            "\u{b1}0\u{b0}30'",
            "\u{b1}0\u{b0}20'",
        ],
    }
}

fn text_cell(text: &str) -> Value {
    Value::Text(text.to_owned())
}

fn span_cell(text: &str, across: f64) -> Value {
    Value::Record(vec![
        ("text".to_owned(), text_cell(text)),
        ("across".to_owned(), Value::Number(Quantity::plain(across))),
    ])
}

fn pick_class(value: &Value, key: &str, wrong: &mut Vec<String>) -> Option<char> {
    match value {
        Value::Text(raw) => {
            let found = parse_class(raw);
            if found.is_none() {
                wrong.push(format!(
                    "`cad.{key}` must be one of \"f\", \"m\", \"c\", \"v\", not `{raw}`"
                ));
            }
            found
        }
        Value::Record(_) => {
            let raw = value.field("class").and_then(Value::text)?;
            let found = parse_class(raw);
            if found.is_none() {
                wrong.push(format!(
                    "`cad.{key}.class` must be one of \"f\", \"m\", \"c\", \"v\", not `{raw}`"
                ));
            }
            found
        }
        _ => None,
    }
}

pub(super) fn tolerance_table(
    root: &Node,
    tongue: Tongue,
    wrong: &mut Vec<String>,
) -> Option<(usize, Laid)> {
    let table_hint = crate::wrap::sheet_hint(root, "tolerance_table");
    let iso_hint = crate::wrap::sheet_hint(root, "iso2768");
    if table_hint.and_then(Value::flag) == Some(false) {
        return None;
    }
    if table_hint.is_none() && iso_hint.is_none() {
        return None;
    }
    let general_class = crate::wrap::sheet_hint(root, "general")
        .and_then(Value::text)
        .and_then(parse_class);
    let from_iso = iso_hint.and_then(|v| pick_class(v, "iso2768", wrong));
    let from_table = table_hint.and_then(|v| pick_class(v, "tolerance_table", wrong));
    let class = from_iso.or(from_table).or(general_class).or_else(|| {
        (table_hint.and_then(Value::flag) == Some(true)
            || table_hint.is_some_and(|v| matches!(v, Value::Record(_))))
        .then_some('m')
    })?;
    let spot = table_hint
        .filter(|v| v.field("place").is_some())
        .or_else(|| iso_hint.filter(|v| v.field("place").is_some()))
        .map_or(3, |v| place(v, 3, wrong));
    let mut lin_head = vec![text_cell("Linear (mm)")];
    let mut lin_vals = vec![text_cell("\u{b1} (mm)")];
    for (range, sample) in LINEAR {
        lin_head.push(text_cell(range));
        let val = general_limit(class, sample).map_or_else(|| "-".to_owned(), |v| format!("{v}"));
        lin_vals.push(text_cell(&val));
    }
    let [r0, r1, r2] = radii_limits(class);
    let rad_head = vec![
        text_cell("Radii / Ch."),
        span_cell("0.5-3", 2.0),
        span_cell(">3-6", 2.0),
        span_cell(">6", 4.0),
    ];
    let rad_vals = vec![
        text_cell("\u{b1} (mm)"),
        span_cell(r0, 2.0),
        span_cell(r1, 2.0),
        span_cell(r2, 4.0),
    ];
    let [a0, a1, a2, a3, a4] = angle_limits(class);
    let ang_head = vec![
        text_cell("Angles (mm)"),
        span_cell("<=10", 2.0),
        span_cell(">10-50", 2.0),
        span_cell(">50-120", 2.0),
        text_cell(">120-400"),
        text_cell(">400"),
    ];
    let ang_vals = vec![
        text_cell("\u{b1}"),
        span_cell(a0, 2.0),
        span_cell(a1, 2.0),
        span_cell(a2, 2.0),
        text_cell(a3),
        text_cell(a4),
    ];
    let mut ra_head = vec![text_cell("ISO 1302 Ra")];
    let mut ra_vals = vec![text_cell("Class")];
    for (ra, cls, across) in ROUGH_CLASSES {
        ra_head.push(span_cell(ra, across));
        ra_vals.push(span_cell(cls, across));
    }
    let widths = TABLE_WIDTHS
        .into_iter()
        .map(|w| Value::Number(Quantity::length(w)))
        .collect();
    let spec = Value::Record(vec![
        ("title".to_owned(), text_cell(&format!("ISO 2768-{class}"))),
        ("widths".to_owned(), Value::List(widths)),
        ("row".to_owned(), Value::Number(Quantity::length(5.0))),
        ("text".to_owned(), Value::Number(Quantity::length(2.0))),
        (
            "rows".to_owned(),
            Value::List(vec![
                Value::List(lin_head),
                Value::List(lin_vals),
                Value::List(rad_head),
                Value::List(rad_vals),
                Value::List(ang_head),
                Value::List(ang_vals),
                Value::List(ra_head),
                Value::List(ra_vals),
            ]),
        ),
    ]);
    let table = Table::read(&spec, (&|_| None, tongue), wrong);
    Some((spot, table.lay()))
}

#[cfg(test)]
pub(super) fn roughness_strip(tongue: Tongue, wrong: &mut Vec<String>) -> Laid {
    let mut head = vec![text_cell("ISO 1302 Ra")];
    let mut vals = vec![text_cell("Class")];
    for (ra, cls, _) in ROUGH_CLASSES {
        head.push(text_cell(ra));
        vals.push(text_cell(cls));
    }
    let widths = [24.0, 18.0, 15.0, 15.0, 15.0, 15.0]
        .into_iter()
        .map(|w| Value::Number(Quantity::length(w)))
        .collect();
    let spec = Value::Record(vec![
        ("title".to_owned(), text_cell("ISO 1302")),
        ("widths".to_owned(), Value::List(widths)),
        ("row".to_owned(), Value::Number(Quantity::length(5.0))),
        ("text".to_owned(), Value::Number(Quantity::length(2.0))),
        (
            "rows".to_owned(),
            Value::List(vec![Value::List(head), Value::List(vals)]),
        ),
    ]);
    Table::read(&spec, (&|_| None, tongue), wrong).lay()
}

#[cfg(test)]
#[path = "iso.test.rs"]
mod tests;
