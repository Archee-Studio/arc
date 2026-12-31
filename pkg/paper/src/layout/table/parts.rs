use arc_machine::Value;

pub(crate) use crate::ink::figure::Figure;
pub(crate) use crate::ink::paper::Anchor;
pub(crate) use crate::layout::rules::tongue::Tongue;
use crate::layout::table::block::Row;
use crate::layout::table::{Cell, Laid, Table, Weight, side};
pub(crate) use crate::project::view::side::Front;

const COLUMNS: [(&str, &str, f64); 4] = [
    ("NO", "number", 12.0),
    ("NAME", "name", 68.0),
    ("QTY", "count", 15.0),
    ("MATERIAL", "material", 45.0),
];
const STANDARD: (&str, &str, f64) = ("STANDARD", "standard", 28.0);
const SPARE: [&str; 3] = ["code", "note", "mass"];
pub(crate) const TALL_LIST: f64 = 0.68;
pub(crate) const SHORT_LISTS: [f64; 2] = [0.5, 0.35];
pub(crate) const HEAPED_LISTS: [f64; 3] = [0.5, 0.45, 0.4];
const BOM_BOTTOM_PAD: f64 = 2.0;
const BOM_COL_GAP: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WrapMode {
    Split(f64),
    Heap(f64),
    Single,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BomFootprint {
    pub(crate) columns: usize,
    pub(crate) near: usize,
    pub(crate) far: usize,
    pub(crate) col_width: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

fn to_f64(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}

fn split_columns(total: usize, first_limit: usize, full_limit: usize) -> (usize, usize) {
    if total <= first_limit {
        return (total, total);
    }
    let full_limit = full_limit.max(1);
    let rest = total - first_limit;
    let extra_cols = rest.div_ceil(full_limit);
    let cols = 1 + extra_cols;
    let balanced = total.div_ceil(cols);
    let min_near = total.saturating_sub(extra_cols * full_limit);
    let near = balanced.max(min_near).min(first_limit).max(1);
    let far = (total - near).div_ceil(extra_cols).min(full_limit).max(1);
    (near, far)
}

pub(crate) fn bom_footprint(
    total: usize,
    row: f64,
    col_width: f64,
    (first, full): (f64, f64),
    (title_w, title_h): (f64, f64),
    wrap: WrapMode,
) -> BomFootprint {
    if total == 0 {
        return BomFootprint {
            columns: 0,
            near: 0,
            far: 0,
            col_width: 0.0,
            width: title_w,
            height: title_h,
        };
    }
    let fits = |high: f64| {
        let count = (0..total).take_while(|index| {
            let held = (0..*index + 2).fold(0.0, |sum, _| sum + row);
            held <= high + 1e-6
        });
        count.count().max(1)
    };
    let (near, far) = match wrap {
        WrapMode::Split(share) | WrapMode::Heap(share) => {
            let used_title = (full - first).max(title_h).max(0.0);
            let usable_first = (first - BOM_BOTTOM_PAD).max(0.0);
            let usable_full = (full - BOM_BOTTOM_PAD).max(0.0);
            let single_cap = (full * share - used_title)
                .max(0.0)
                .min(usable_first);
            let single_limit = fits(single_cap);
            if total <= single_limit {
                (total, total)
            } else {
                let first_limit = single_limit;
                let full_limit = fits(usable_full.min(full * share));
                if matches!(wrap, WrapMode::Heap(_)) {
                    (first_limit, full_limit)
                } else {
                    split_columns(total, first_limit, full_limit)
                }
            }
        }
        WrapMode::Single => (total, total),
    };
    let rest = total.saturating_sub(near);
    let extra = if rest == 0 {
        0
    } else {
        rest.div_ceil(far.max(1))
    };
    let columns = 1 + extra;
    let first_h = to_f64(near + 1) * row;
    let extra_h = if extra == 0 {
        0.0
    } else {
        to_f64(rest.min(far) + 1) * row + BOM_BOTTOM_PAD
    };
    let width = to_f64(extra).mul_add(col_width + BOM_COL_GAP, col_width.max(title_w));
    let height = (title_h + first_h).max(extra_h);
    BomFootprint {
        columns,
        near,
        far,
        col_width,
        width,
        height,
    }
}

struct Column {
    head: String,
    show: String,
    width: Option<f64>,
    anchor: Anchor,
}

fn coded(name: &str, code: &str) -> String {
    let tight = |text: &str| text.replace(' ', "");
    let code = tight(code);
    let mut starts = vec![0];
    starts.extend(name.match_indices(' ').map(|(at, _)| at + 1));
    let mut ends: Vec<usize> = name.match_indices([' ', ',']).map(|(at, _)| at).collect();
    ends.push(name.len());
    for from in starts.into_iter().filter(|_| !code.is_empty()) {
        for to in ends.iter().filter(|to| **to > from) {
            let own = name.get(from..*to).map(tight);
            if own.as_deref() == Some(code.as_str()) {
                let (before, after) = (name.get(..from), name.get(*to..));
                let left = before.unwrap_or("").trim_end();
                let right = after.unwrap_or("").trim();
                let rest = if left.is_empty() || right.is_empty() || right.starts_with(',') {
                    format!("{left}{right}")
                } else {
                    format!("{left} {right}")
                };
                if !rest.is_empty() {
                    return rest;
                }
            }
        }
    }
    name.to_owned()
}

fn columns(given: Option<&Value>, rows: &[Row<'_>]) -> Vec<Column> {
    let Some(Value::List(columns)) = given else {
        let usual = |(head, show, width): &(&str, &str, f64)| Column {
            head: (*head).to_owned(),
            show: (*show).to_owned(),
            width: Some(*width),
            anchor: Anchor::Middle,
        };
        let bought = rows.iter().any(|row| row.show(STANDARD.1, 0).is_some());
        let mut all: Vec<Column> = COLUMNS.iter().map(usual).collect();
        if bought {
            all.insert(2, usual(&STANDARD));
        }
        return all;
    };
    let own = |column: &Value| {
        let text = |name| column.field(name).and_then(Value::text);
        let width = column.field("width").and_then(Value::number);
        Column {
            head: text("head").unwrap_or("").to_owned(),
            show: text("show").unwrap_or("").to_owned(),
            width: width.map(|q| q.base),
            anchor: side(text("align").or(Some("middle"))),
        }
    };
    columns.iter().map(own).collect()
}

fn shown(
    row: &Row<'_>,
    show: &str,
    (number, split): (usize, bool),
    tongue: Tongue,
) -> Option<String> {
    let text = row.show(show, number)?;
    Some(match show {
        "name" => {
            let code = row.show("code", number).filter(|_| split);
            tongue.say(&code.map_or_else(|| text.clone(), |code| coded(&text, &code)))
        }
        "material" | "note" => tongue.say(&text),
        _ => text,
    })
}

fn check_duplicate_names(entries: &[(String, Option<String>)], wrong: &mut Vec<String>) {
    let mut seen: Vec<(&str, Option<&str>)> = Vec::new();
    let mut warned: Vec<(&str, Option<&str>)> = Vec::new();
    for (name, code) in entries {
        if name.is_empty() {
            continue;
        }
        let key = (name.as_str(), code.as_deref());
        if seen.contains(&key) {
            if !warned.contains(&key) {
                warned.push(key);
                wrong.push(format!(
                    "two distinct parts share the BOM name \"{name}\" — give each distinct part a unique name"
                ));
            }
        } else {
            seen.push(key);
        }
    }
}

fn is_parts_title(title: &str) -> bool {
    let lower = title.trim().to_ascii_lowercase();
    let words = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    ["parts list", "bom", "bill of materials"]
        .into_iter()
        .any(|prefix| {
            words.strip_prefix(prefix).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(|ch: char| !ch.is_ascii_alphanumeric())
            })
        })
}

fn has_custom_parts_table(tables: Option<&Value>) -> bool {
    let items = match tables {
        Some(Value::List(items)) => items.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => return false,
    };
    items.iter().any(|table| {
        table
            .field("title")
            .and_then(Value::text)
            .is_some_and(is_parts_title)
    })
}

pub(crate) fn wants_mass(custom: Option<&Value>) -> bool {
    let Some(Value::List(cols)) = custom.and_then(|value| value.field("columns")) else {
        return false;
    };
    cols.iter()
        .any(|col| col.field("show").and_then(Value::text) == Some("mass"))
}

impl Front<'_> {
    pub(crate) fn names(&self, tongue: Tongue) -> impl Iterator<Item = String> {
        let rows = self.rows.iter();
        let both = ["name", "note"];
        rows.flat_map(move |row| both.map(|show| shown(row, show, (0, false), tongue)))
            .flatten()
    }

    pub(crate) fn list(
        &self,
        ((first, full), flush): ((f64, f64), f64),
        (tongue, figure): (Tongue, Figure),
        wrong: &mut Vec<String>,
    ) -> Vec<Laid> {
        let custom = self.hint("parts");
        if self.rows.is_empty()
            || custom.and_then(Value::flag) == Some(false)
            || has_custom_parts_table(self.hint("tables"))
        {
            return Vec::new();
        }
        let given = custom
            .and_then(|value| value.field("columns"))
            .filter(|value| matches!(value, Value::List(items) if !items.is_empty()));
        let mut columns = columns(given, &self.rows);
        if given.is_none() {
            let wide: f64 = columns.iter().filter_map(|column| column.width).sum();
            let spare = (flush - wide).max(0.0);
            for column in &mut columns {
                let share: f64 = match column.show.as_str() {
                    "name" => 0.6,
                    "material" => 0.4,
                    _ => 0.0,
                };
                column.width = column.width.map(|own| share.mul_add(spare, own));
            }
        }
        let size = |name: &str, usual: f64| {
            let own = custom.and_then(|value| value.field(name));
            own.and_then(Value::number)
                .map(|q| q.base)
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(usual)
        };
        let row = size("row", 6.5);
        let split = columns.iter().any(|column| column.show == "code");
        let has_name = columns.iter().any(|column| column.show == "name");
        let mut empty: Vec<bool> = columns.iter().map(|_| true).collect();
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        let mut names: Vec<(String, Option<String>)> = Vec::new();
        for (index, own) in self.rows.iter().enumerate() {
            let mut row_name: Option<String> = None;
            let mut row_code: Option<String> = None;
            let cells = columns.iter().zip(&mut empty).map(|(column, empty)| {
                let text = shown(own, &column.show, (index + self.from, split), tongue);
                let text = text.map(|text| match column.show.as_str() {
                    "name" => figure.text(&text),
                    _ => text,
                });
                if column.show == "name" {
                    row_name.clone_from(&text);
                } else if split && column.show == "code" {
                    row_code.clone_from(&text);
                }
                *empty &= text.is_none();
                Cell::plain(&text.unwrap_or_default(), column.anchor)
            });
            rows.push(cells.collect());
            if has_name && let Some(name) = row_name {
                names.push((name, row_code));
            }
        }
        check_duplicate_names(&names, wrong);
        for (Column { show, .. }, _) in columns.iter().zip(&empty).filter(|(_, empty)| **empty) {
            if given.is_some() && !SPARE.contains(&show.as_str()) {
                wrong.push(format!(
                    "no part has a value `{show}` for the parts list; give the parts one, such as {show} = \"...\""
                ));
            }
        }
        let wrap = if custom
            .and_then(|value| value.field("continue"))
            .and_then(Value::flag)
            .unwrap_or(true)
        {
            if self.heap {
                WrapMode::Heap(self.tall)
            } else {
                WrapMode::Split(self.tall)
            }
        } else {
            WrapMode::Single
        };
        let title = custom
            .and_then(|value| value.field("title"))
            .and_then(Value::text)
            .filter(|text| !text.is_empty())
            .map(|text| tongue.say(text));
        let top = custom
            .and_then(|value| value.field("order"))
            .and_then(Value::text)
            == Some("top");
        let title_h = if title.is_some() { row } else { 0.0 };
        let col_width = columns.iter().filter_map(|column| column.width).sum();
        let footprint =
            bom_footprint(rows.len(), row, col_width, (first, full), (0.0, title_h), wrap);
        let (near, far) = (footprint.near, footprint.far);
        let (start, rest) = rows.split_at(near.min(rows.len()));
        let widths: Vec<Option<f64>> = columns.iter().map(|column| column.width).collect();
        let span = columns.len();
        let block = |some: &[Vec<Cell>]| {
            let heads: Vec<Cell> = columns
                .iter()
                .map(|column| Cell::plain(&tongue.say(&column.head), column.anchor))
                .collect();
            let mut rows = Vec::with_capacity(some.len() + 2);
            if let Some(banner) = &title {
                rows.push(vec![Cell::spanned(banner, span, Anchor::Middle)]);
            }
            if top {
                rows.push(heads);
                rows.extend(some.iter().cloned());
            } else {
                rows.extend(some.iter().rev().cloned());
                rows.push(heads);
            }
            let table = Table {
                rows,
                widths: widths.clone(),
                row: Some(row),
                text: Some(size("text", 2.5)),
                title: None,
            };
            let weight = if top { Weight::Every } else { Weight::Columns };
            table.lay().heavy(weight)
        };
        std::iter::once(start)
            .chain(rest.chunks(far))
            .map(block)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use arc_machine::Value;

    use super::{coded, has_custom_parts_table, is_parts_title};

    #[test]
    fn coded_trims_leading_space_after_prefix() {
        assert_eq!(
            coded("DIN 912 Cylinder Head Cap Screw", "DIN 912"),
            "Cylinder Head Cap Screw"
        );
        assert_eq!(coded("Cap DIN 912 Screw", "DIN 912"), "Cap Screw");
        assert_eq!(coded("Screw DIN 912, M3", "DIN 912"), "Screw, M3");
    }

    #[test]
    fn custom_parts_title_detection_is_precise() {
        assert!(is_parts_title("PARTS LIST"));
        assert!(is_parts_title("parts list (51 items)"));
        assert!(is_parts_title("BOM"));
        assert!(is_parts_title("Bill of Materials — Page 1"));
        assert!(!is_parts_title("TECHNICAL DATA"));
        assert!(!is_parts_title("BOMBSHELL"));
        let table = Value::Record(vec![(
            "title".to_owned(),
            Value::Text("PARTS LIST (GOM)".to_owned()),
        )]);
        assert!(has_custom_parts_table(Some(&Value::List(vec![table]))));
        let other = Value::Record(vec![(
            "title".to_owned(),
            Value::Text("TECHNICAL DATA".to_owned()),
        )]);
        assert!(!has_custom_parts_table(Some(&Value::List(vec![other]))));
    }
}
