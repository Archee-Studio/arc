mod draw;

use std::collections::BTreeSet;

use arc_design::Value;
use arc_syntax::store::intern;

use crate::figure::Figure;
use crate::holes::{Hole, plain};
use crate::paper::{Anchor, TEXT, wide};
use crate::tongue::Tongue;

const PAD: f64 = 1.5;
const TIGHT: f64 = 0.5;
const SMALL: f64 = 2.5;
const LEAST: f64 = 8.0;
const ROLE: &str = "role";
const LEADING: f64 = 1.5;
const SMALLER: [f64; 4] = [1.0, 0.85, 0.7, 0.55];

pub(super) type Known<'k> = (&'k dyn Fn(&str) -> Option<String>, Tongue);

#[derive(Clone, Debug)]
pub(super) struct Cell {
    lines: Vec<String>,
    split: Option<[String; 2]>,
    across: usize,
    down: usize,
    height: Option<f64>,
    anchor: Anchor,
    wrap: bool,
    show: Option<String>,
    head: String,
}

#[derive(Debug, Default)]
pub(super) struct Table {
    pub(super) title: Option<String>,
    pub(super) rows: Vec<Vec<Cell>>,
    pub(super) widths: Vec<Option<f64>>,
    pub(super) row: Option<f64>,
    pub(super) text: Option<f64>,
}

#[derive(Debug)]
struct Placed {
    row: usize,
    column: usize,
    cell: Cell,
}

#[derive(Debug)]
pub(super) struct Laid {
    title: Option<String>,
    owners: Vec<Vec<usize>>,
    placed: Vec<Placed>,
    columns: Vec<f64>,
    rows: Vec<f64>,
    text: f64,
}

impl Cell {
    pub(super) fn plain(text: &str, anchor: Anchor) -> Self {
        Self {
            lines: vec![text.to_owned()],
            split: None,
            across: 1,
            down: 1,
            height: None,
            anchor,
            wrap: false,
            show: None,
            head: String::new(),
        }
    }
}

fn count(value: &Value) -> Option<usize> {
    let base = value.number()?.base;
    (1..=200_u16)
        .find(|n| (f64::from(*n) - base).abs() < 1e-9)
        .map(usize::from)
}

fn shown(value: &Value) -> Vec<String> {
    match value {
        Value::Text(text) => vec![text.clone()],
        Value::List(items) => items.iter().flat_map(shown).collect(),
        other => vec![other.to_string()],
    }
}

fn cell(value: &Value, (known, tongue): Known<'_>, wrong: &mut Vec<String>) -> Cell {
    let shown = |value: &Value| -> Vec<String> {
        shown(value).iter().map(|text| tongue.say(text)).collect()
    };
    let Value::Record(fields) = value else {
        return Cell {
            lines: shown(value),
            ..Cell::plain("", Anchor::Middle)
        };
    };
    let mut out = Cell::plain("", Anchor::Middle);
    for (name, value) in fields {
        match name.as_str() {
            "text" => out.lines = shown(value),
            "show" => {
                let wanted = value.text().unwrap_or("");
                match known(wanted) {
                    Some(text) => {
                        out.lines = vec![text];
                        out.show = Some(wanted.to_owned()).filter(|own| own != ROLE);
                    }
                    None => wrong.push(format!(
                        "there is no `{wanted}` to show; use scale, sheet, or a value of this part"
                    )),
                }
            }
            "across" => out.across = count(value).unwrap_or(1),
            "down" => out.down = count(value).unwrap_or(1),
            "height" => out.height = value.number().map(|q| q.base),
            "align" => out.anchor = side(value.text()),
            "head" => {}
            "wrap" => out.wrap = value.flag() == Some(true),
            "split" => {
                let mut words = shown(value).into_iter();
                out.split = words.next().zip(words.next()).map(|(a, b)| [a, b]);
            }
            other => wrong.push(format!(
                "`{other}` in a cell was ignored; a cell knows text, show, head, across, down, height, align, wrap, split"
            )),
        }
    }
    if let Some(head) = value.field("head").and_then(Value::text) {
        let head = tongue.say(head);
        match out.lines.first_mut() {
            Some(first) => format!("{head} {first}").trim_end().clone_into(first),
            None => out.lines.push(head.clone()),
        }
        out.head = head;
    }
    out
}

pub(super) fn side(word: Option<&str>) -> Anchor {
    match word {
        Some("left") => Anchor::Left,
        Some("right") => Anchor::Right,
        _ => Anchor::Middle,
    }
}

fn lengths(value: &Value) -> Vec<f64> {
    match value {
        Value::List(items) => items.iter().flat_map(lengths).collect(),
        Value::Number(q) => vec![q.base],
        _ => Vec::new(),
    }
}

pub(super) fn tagged(tag: &str, index: usize) -> &'static str {
    let plain = |c: char| {
        if c.is_alphanumeric() {
            c.to_ascii_uppercase()
        } else {
            '_'
        }
    };
    let tag: String = tag.chars().map(plain).collect();
    intern(match index {
        0 => tag,
        _ => format!("{tag}_{}", index + 1),
    })
}

impl Table {
    pub(super) fn rename(&mut self, from: &str, to: &str) {
        for show in self
            .rows
            .iter_mut()
            .flatten()
            .filter_map(|cell| cell.show.as_mut())
        {
            if let Some(rest) = show.strip_prefix(from) {
                *show = format!("{to}{rest}");
            }
        }
    }

    pub(super) fn holes(holes: &[Hole], value: &Value, (tongue, figure): (Tongue, Figure)) -> Self {
        let title = value.field("title").and_then(Value::text);
        let [hole, size] = ["HOLE", "SIZE"].map(|head| tongue.say(head));
        let cells = |texts: [&str; 4]| {
            let cells = texts.iter().map(|text| Cell::plain(text, Anchor::Middle));
            cells.collect::<Vec<_>>()
        };
        let mut rows = vec![cells([&hole, "X", "Y", &size])];
        rows.extend(holes.iter().map(|hole| {
            let (x, y) = (plain(hole.at.x), plain(hole.at.y));
            let [x, y] = [x, y].map(|text| figure.local(&text));
            cells([&hole.name, &x, &y, &hole.size])
        }));
        let longest = holes.iter().map(|hole| wide(&hole.size, TEXT));
        Self {
            title: title.map(|title| tongue.say(title)),
            rows,
            widths: [14.0, 18.0, 18.0, longest.fold(20.0, f64::max) + 4.0]
                .into_iter()
                .map(Some)
                .collect(),
            row: None,
            text: None,
        }
    }

    pub(super) fn read(value: &Value, known: Known<'_>, wrong: &mut Vec<String>) -> Self {
        let mut out = Self::default();
        let Value::Record(fields) = value else {
            wrong.push("a table is a record such as { rows = [[\"Teeth\", 24]] }".to_owned());
            return out;
        };
        for (name, value) in fields {
            match name.as_str() {
                "title" => out.title = value.text().map(|title| known.1.say(title)),
                "widths" => out.widths = lengths(value).into_iter().map(Some).collect(),
                "row" => out.row = value.number().map(|q| q.base),
                "text" => out.text = value.number().map(|q| q.base),
                "place" => {}
                "rows" => {
                    let Value::List(rows) = value else { continue };
                    for row in rows {
                        let cells = match row {
                            Value::List(cells) => cells.as_slice(),
                            one => std::slice::from_ref(one),
                        };
                        let cells = cells.iter().map(|value| cell(value, known, wrong));
                        out.rows.push(cells.collect());
                    }
                }
                other => wrong.push(format!(
                    "`{other}` in a table was ignored; a table knows title, rows, widths, row, text, place"
                )),
            }
        }
        out
    }

    pub(super) fn lay(self) -> Laid {
        let text = self.text.unwrap_or(TEXT);
        let mut taken: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut placed: Vec<Placed> = Vec::new();
        let count = self.rows.len();
        for (row, cells) in self.rows.into_iter().enumerate() {
            let mut column = 0;
            for mut cell in cells {
                while taken.contains(&(row, column)) {
                    column += 1;
                }
                cell.down = cell.down.min(count - row);
                for r in row..row + cell.down {
                    taken.extend((column..column + cell.across).map(|c| (r, c)));
                }
                let next = column + cell.across;
                placed.push(Placed { row, column, cell });
                column = next;
            }
        }
        let wide_by = taken
            .iter()
            .map(|(_, column)| column + 1)
            .max()
            .unwrap_or(0);
        let mut owners = vec![vec![usize::MAX; wide_by]; count];
        for (index, it) in placed.iter().enumerate() {
            for line in owners.iter_mut().skip(it.row).take(it.cell.down) {
                for slot in line.iter_mut().skip(it.column).take(it.cell.across) {
                    *slot = index;
                }
            }
        }
        let columns: Vec<f64> = (0..wide_by)
            .map(|column| {
                let given = self.widths.get(column).copied().flatten();
                if let Some(given) = given.filter(|w| *w > 0.0) {
                    given
                } else {
                    let own = placed
                        .iter()
                        .filter(|it| it.column == column && it.cell.across == 1);
                    let need = own
                        .clone()
                        .map(|it| it.cell.need(text))
                        .fold(LEAST, f64::max)
                        .ceil();
                    let word = own.map(|it| it.cell.word(text)).fold(0.0, f64::max);
                    need.max(word)
                }
            })
            .collect();
        let height = |row: usize| {
            let own = placed
                .iter()
                .filter(|it| it.row == row && it.cell.down == 1);
            let room = |it: &Placed| {
                let own = columns.iter().skip(it.column).take(it.cell.across);
                own.sum::<f64>() - 2.0 * TIGHT
            };
            let tall = own.map(|it| it.cell.tall(text).max(it.cell.folded(text, room(it))));
            let need = tall.fold(0.0, f64::max);
            need.max(self.row.unwrap_or(2.0 * text))
        };
        let rows = (0..count).map(height).collect();
        Laid {
            title: self.title,
            owners,
            placed,
            columns,
            rows,
            text,
        }
    }
}

impl Cell {
    fn need(&self, text: f64) -> f64 {
        let height = self.height.unwrap_or(text);
        let split = self
            .split
            .iter()
            .map(|[a, b]| wide(a, height) + wide(b, height));
        let lines = self.lines.iter().map(|line| wide(line, height));
        lines.chain(split).fold(0.0, f64::max) + 2.0 * PAD
    }

    fn least(&self, text: f64) -> f64 {
        self.height.unwrap_or(text).min(SMALL)
    }

    fn word(&self, text: f64) -> f64 {
        let words = self.lines.iter().flat_map(|line| line.split_whitespace());
        let longest = words.map(|word| wide(word, self.least(text)));
        longest.fold(0.0, f64::max) + 2.0 * TIGHT
    }

    fn folded(&self, text: f64, room: f64) -> f64 {
        let height = self.height.unwrap_or(text);
        let least = self.least(text);
        if self.split.is_some()
            || room <= 0.0
            || self.lines.iter().all(|line| wide(line, height) <= room)
        {
            return 0.0;
        }
        let joined = self.lines.join(" ");
        let (lines, used_h) = SMALLER
            .iter()
            .map(|part| {
                let h = (height * part).max(least);
                let wrapped = wrap(&joined, h, room);
                (wrapped, h)
            })
            .find(|(wrapped, h)| wrapped.iter().all(|line| wide(line, *h) <= room))
            .unwrap_or_else(|| (wrap(&joined, least, room), least));
        let extra = f64::from(u32::try_from(lines.len().saturating_sub(1)).unwrap_or(u32::MAX));
        extra.mul_add(used_h * LEADING, used_h * LEADING + used_h * 0.5)
    }

    fn tall(&self, text: f64) -> f64 {
        let height = self.height.unwrap_or(text);
        let lines = self.lines.iter().fold(0.0, |sum, _| sum + 1.0_f64);
        let lines = if self.split.is_some() { 2.0 } else { lines };
        height * LEADING * lines + height / 2.0
    }
}

pub(super) fn wrap(text: &str, height: f64, width: f64) -> Vec<String> {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut parts: Vec<String> = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let near = |step: usize| words.get(step).copied().unwrap_or("");
        let before = digit(near(at.wrapping_sub(1)).chars().next_back());
        let after = digit(near(at + 1).chars().next());
        let sized = *word == "x" && before && after;
        let next = near(at.wrapping_sub(1)) == "x" && digit(word.chars().next());
        let next = next && digit(near(at.wrapping_sub(2)).chars().next_back());
        match parts.last_mut() {
            Some(last) if (sized || next) && wide(&format!("{last} {word}"), height) <= width => {
                last.push(' ');
                last.push_str(word);
            }
            _ => parts.push((*word).to_owned()),
        }
    }
    let mut lines = vec![String::new()];
    for part in &parts {
        let Some(line) = lines.last_mut() else {
            continue;
        };
        if line.is_empty() {
            line.clone_from(part);
        } else if wide(line, height) + wide(part, height) + wide(" ", height) <= width {
            line.push(' ');
            line.push_str(part);
        } else {
            lines.push(part.clone());
        }
    }
    lines
}
