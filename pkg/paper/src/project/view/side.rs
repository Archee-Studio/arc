mod iso;
mod stack;

use arc_machine::{Node, Value};

pub(crate) use crate::ink::figure::Figure;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{Anchor, Item, TEXT, Words, turned, wide};
pub(crate) use crate::layout::plan::Paper;
pub(crate) use crate::layout::rules::standard::Margins;
pub(crate) use crate::layout::rules::tongue::Tongue;
use crate::layout::signs::{Look, finish, surface};
use crate::layout::table::block;
pub(crate) use crate::layout::table::block::Row;
use crate::layout::table::title;
pub(crate) use crate::layout::table::title::Title;
use crate::layout::table::{Table, Weight, wrap};
use crate::project::view::holes::charts;

use crate::project::view::side::stack::Stack;

const PLACES: [&str; 5] = [
    "top right",
    "top left",
    "bottom left",
    "above title",
    "beside title",
];
const LEADING: f64 = 2.0;
const EVEN: [f64; 5] = [0.9, 0.8, 0.7, 0.6, 0.55];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    Inner,
    Bom,
    Outer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Beside {
    Left,
    AboveBom,
    Along(f64),
}

#[derive(Clone, Debug)]
pub(crate) struct Block {
    pub(crate) area: Box2,
    pub(crate) items: Vec<Item>,
    pub(crate) span: Span,
}

#[derive(Clone)]
pub(crate) struct Front<'d> {
    pub(crate) root: &'d Node,
    pub(crate) rows: Vec<Row<'d>>,
    pub(crate) from: usize,
    pub(crate) many: bool,
    pub(crate) tall: f64,
    pub(crate) heap: bool,
    pub(crate) corner: bool,
}

struct Text {
    lines: Vec<(f64, String)>,
    title: Option<String>,
    under: bool,
    width: f64,
    height: f64,
}

impl Text {
    fn size(&self) -> (f64, f64) {
        let head = if self.title.is_some() { 1.0 } else { 0.0 };
        let count = self.lines.iter().fold(head, |sum, _| sum + 1.0);
        (self.width, count * self.height * LEADING)
    }

    fn draw(&self, low: P2, items: &mut Vec<Item>) {
        let step = self.height * LEADING;
        let mut y = low.y + self.size().1 - step;
        let head = self.title.iter().map(|title| (0.0, title, self.height * 1.2));
        let rest = self.lines.iter().map(|(set, line)| (*set, line, self.height));
        for (set, line, height) in head.chain(rest) {
            items.push(Item::Words(Words {
                at: P2::new(low.x + set, y),
                text: line.clone(),
                height,
                turn: 0.0,
                anchor: Anchor::Left,
                ink: Ink::Text,
            }));
            y -= step;
        }
        if let Some(title) = self.title.as_ref().filter(|_| self.under) {
            let low = P2::new(low.x, low.y + self.size().1 - step - 1.0);
            let end = low.shift(wide(title, self.height * 1.2), 0.0);
            items.push(Item::Stroke(Stroke {
                ink: Ink::Dim,
                path: Path2::Line(low, end),
            }));
        }
    }
}

pub(crate) fn place(value: &Value, fallback: usize, wrong: &mut Vec<String>) -> usize {
    let Some(wanted) = value.field("place").and_then(Value::text) else {
        return fallback;
    };
    PLACES
        .iter()
        .position(|known| *known == wanted)
        .unwrap_or_else(|| {
            wrong.push(format!(
                "there is no place `{wanted}`; use {}",
                PLACES.join(", ")
            ));
            fallback
        })
}

fn even(text: &str, height: f64, width: f64) -> Vec<String> {
    let usual = wrap(text, height, width);
    let alone = |lines: &[String]| {
        let last = lines.last().filter(|_| lines.len() > 1);
        last.is_some_and(|last| !last.contains(' '))
    };
    if !alone(&usual) {
        return usual;
    }
    let tries = EVEN.map(|share| wrap(text, height, share * width));
    let mut tries = tries.into_iter().filter(|own| own.len() == usual.len() && !alone(own));
    tries.next().unwrap_or(usual)
}

fn leading_number(text: &str) -> Option<&str> {
    let trimmed = text.trim_start();
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let rest = trimmed.get(digits..).unwrap_or("");
    let mark = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?;
    let space = mark.len() - mark.trim_start().len();
    if space == 0 {
        return None;
    }
    trimmed.get(..digits + 1 + space)
}

fn notes(value: &Value, room: f64, head: Option<String>, wrong: &mut Vec<String>) -> Text {
    let lines = value.field("lines").unwrap_or(value);
    let texts: Vec<&str> = match lines {
        Value::List(items) => items.iter().filter_map(Value::text).collect(),
        Value::Text(text) => vec![text],
        _ => Vec::new(),
    };
    if texts.is_empty() {
        wrong.push("notes are a list of texts, or { title = \"...\", lines = [...] }".to_owned());
    }
    let length = |name: &str| value.field(name).and_then(Value::number).map(|q| q.base);
    let height = length("text").unwrap_or(TEXT);
    let width = length("width").unwrap_or(room);
    let under = head.is_some();
    let many = texts.len() > 1;
    let lines = texts.iter().enumerate().flat_map(|(index, text)| {
        let existing = leading_number(text);
        let lead = if many && existing.is_none() {
            format!("{}. ", index + 1)
        } else {
            String::new()
        };
        let set = wide(existing.unwrap_or(&lead), height);
        let rows = even(text, height, width - set).into_iter().enumerate();
        rows.map(move |(row, line)| {
            if row == 0 {
                (0.0, format!("{lead}{line}"))
            } else {
                (set, line)
            }
        })
        .collect::<Vec<_>>()
    });
    let lines: Vec<(f64, String)> = lines.collect();
    let width = lines
        .iter()
        .map(|(set, line)| set + wide(line, height))
        .fold(0.0, f64::max);
    Text {
        lines,
        title: value
            .field("title")
            .and_then(Value::text)
            .map(str::to_owned)
            .or(head),
        under,
        width,
        height,
    }
}

fn edges(value: &Value, tongue: Tongue) -> Option<String> {
    let Value::List(items) = value else {
        return None;
    };
    let [out, inner] = items.as_slice() else {
        return None;
    };
    let (out, inner) = (out.number()?, inner.number()?);
    let sound = out.dims == [6, 0, 0, 0, 0] && out.dims == inner.dims;
    let sign = |size: f64| if size > 0.0 { "+" } else { "" };
    sound.then(|| {
        format!(
            "{} ISO 13715: {} {}{}, {} {}{}",
            tongue.say("Edges"),
            tongue.say("outer"),
            sign(out.base),
            out.base,
            tongue.say("inner"),
            sign(inner.base),
            inner.base
        )
    })
}

pub(crate) fn texts(value: &Value) -> Vec<String> {
    const WRITTEN: [&str; 10] = [
        "text",
        "title",
        "lines",
        "rows",
        "head",
        "split",
        "name",
        "note",
        "project",
        "organisation",
    ];
    match value {
        Value::Text(text) => vec![text.clone()],
        Value::List(items) => items.iter().flat_map(texts).collect(),
        Value::Record(fields) => {
            let read = fields
                .iter()
                .filter(|(name, _)| WRITTEN.contains(&name.as_str()));
            read.flat_map(|(_, field)| texts(field)).collect()
        }
        _ => Vec::new(),
    }
}

fn says(value: &Value, wanted: &str) -> bool {
    match value {
        Value::Text(text) => text.to_lowercase().contains(&wanted.to_lowercase()),
        Value::List(items) => items.iter().any(|item| says(item, wanted)),
        Value::Record(fields) => fields.iter().any(|(_, field)| says(field, wanted)),
        _ => false,
    }
}

fn symbol((cone, rings): (f64, f64), low: P2, items: &mut Vec<Item>) {
    let y = low.y + 5.0;
    let mut put = |ink: Ink, path: Path2| items.push(Item::Stroke(Stroke { ink, path }));
    let cone = low.x + cone;
    let corners = [(0.0, -2.0), (10.0, -4.0), (10.0, 4.0), (0.0, 2.0)];
    let corners = corners.map(|(x, up)| P2::new(cone + x, y + up));
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        put(Ink::Outline, Path2::Line(*a, *b));
    }
    let center = P2::new(low.x + rings, y);
    for radius in [2.0, 4.0] {
        put(
            Ink::Outline,
            Path2::Arc {
                center,
                radius,
                from: 0.0,
                sweep: std::f64::consts::TAU,
            },
        );
    }
    for (a, b) in [
        (P2::new(cone - 1.0, y), P2::new(cone + 11.0, y)),
        (center.shift(-5.0, 0.0), center.shift(5.0, 0.0)),
        (center.shift(0.0, -5.0), center.shift(0.0, 5.0)),
    ] {
        put(Ink::Center, Path2::Line(a, b));
    }
}

fn numeric_finish(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    let other = [
        "unmachined",
        "no removal",
        "as cast",
        "as-cast",
        "any",
        "unspecified",
    ]
    .iter()
    .any(|word| lower.contains(word));
    if other {
        return false;
    }
    let body = lower
        .strip_prefix("ra")
        .or_else(|| lower.strip_prefix("rz"))
        .unwrap_or(&lower)
        .trim();
    body.starts_with(|c: char| c.is_ascii_digit())
}

impl Front<'_> {
    pub(crate) fn cornered(&self) -> bool {
        let top = |value: &Value| value.field("place").and_then(Value::text) == PLACES.first().copied();
        !self.rows.is_empty()
            && match self.hint("tables") {
                Some(Value::List(tables)) => tables.iter().any(top),
                Some(one) => top(one),
                None => false,
            }
    }

    pub(crate) fn hint(&self, name: &str) -> Option<&Value> {
        crate::layout::rules::wrap::sheet_hint(self.root, name)
    }

    fn state(&self, line: String, stack: &mut Stack, wrong: &mut Vec<String>) {
        let text = notes(&Value::List(vec![Value::Text(line)]), 140.0, None, wrong);
        let place = if self.rows.is_empty() { 3 } else { 4 };
        stack.put(place, text.size(), |at, items| text.draw(at, items));
    }

    fn rough(&self, wrong: &mut Vec<String>) -> Option<(usize, (f64, f64), Vec<Item>)> {
        let value = self.hint("roughness").or_else(|| self.hint("finish"))?;
        let raw_text = value
            .text()
            .or_else(|| value.field("text").and_then(Value::text));
        let written = raw_text.map(|text| Look::Finish {
            text: text.to_owned(),
            machined: numeric_finish(text).then_some(true),
            around: false,
            process: String::new(),
        });
        let look = written.or_else(|| surface(&|name| value.field(name).cloned()));
        let Some(look) = look else {
            wrong.push("cad.roughness is \"Ra 3.2\" or { ra = 3.2, machined = true }".to_owned());
            return None;
        };
        let spot = place(value, 0, wrong);
        let other = self
            .root
            .walk()
            .any(|node| match node.hint("cad", "marks") {
                Some(Value::List(marks)) => marks
                    .iter()
                    .any(|mark| surface(&|name| mark.field(name).cloned()).is_some()),
                Some(mark) => surface(&|name| mark.field(name).cloned()).is_some(),
                None => false,
            });
        let foot = P2::new(7.0, 3.0);
        let (sign, long) = finish(&look, foot, 0.0)?;
        let mut items = vec![Item::Sign(Box::new(sign))];
        let mut wide = foot.x + long + 4.0;
        if other {
            let bare = |a: (f64, f64), b: (f64, f64)| {
                let at = foot.shift(long + 8.0, 0.0);
                Item::Stroke(Stroke {
                    ink: Ink::Dim,
                    path: Path2::Line(at.shift(a.0, a.1), at.shift(b.0, b.1)),
                })
            };
            items.extend([bare((0.0, 0.0), (-2.9, 5.0)), bare((0.0, 0.0), (5.8, 10.0))]);
            for (text, x) in [("(", long + 2.0), (")", long + 14.5)] {
                items.push(Item::Words(Words {
                    at: foot.shift(x, 1.5),
                    text: text.to_owned(),
                    height: 7.0,
                    turn: 0.0,
                    anchor: Anchor::Left,
                    ink: Ink::Text,
                }));
            }
            wide += 16.0;
        }
        let high = match &look {
            Look::Finish { text, process, .. } if !text.is_empty() && !process.is_empty() => {
                22.0 + TEXT + 1.2
            }
            _ => 22.0,
        };
        Some((spot, (wide, high), items))
    }

    pub(crate) fn blocks(&self, paper: Paper, scale: f64, wrong: &mut Vec<String>) -> Vec<Block> {
        self.blocks_with(paper, scale, Beside::AboveBom, wrong)
    }

    pub(crate) fn blocks_with(
        &self,
        (paper, wide, high): Paper,
        scale: f64,
        beside: Beside,
        wrong: &mut Vec<String>,
    ) -> Vec<Block> {
        let size = (paper, wide, high);
        let margins = Margins::read(self.root);
        let zone_block = iso::zones(self.root, size);
        let left_margin = zone_block
            .as_ref()
            .map_or(margins.left, |block| block.area.low.x);
        let mut stack = Stack::new(
            Box2 {
                low: P2::new(left_margin, margins.bottom),
                high: P2::new(wide - margins.right, high - margins.top),
            },
            beside,
        );
        let tongue = Tongue::of(self.root);
        let figure = Figure::of(self.root);
        let known = |name: &str| match name {
            "scale" => Some(block::ratio(scale)),
            "sheet" => Some(paper.to_owned()),
            "name" => Some(tongue.say(&block::label(self.root))),
            _ => self.root.fact(name).map(|value| figure.value(value)),
        };
        let title = title::title(self.root, (size, scale), tongue, self.many, &known, wrong);
        let told_units = matches!(title, Some(Title::Plain(_)));
        let drew_symbol = matches!(&title, Some(Title::Plain(plain)) if plain.draws_symbol());
        match title {
            Some(Title::Table(laid)) => {
                stack.grow(Span::Inner, laid.size(), |at, items| laid.block(at, items));
            }
            Some(Title::Plain(plain)) => {
                stack.grow(Span::Inner, plain.size(), |at, items| plain.draw(at, items));
            }
            None => {}
        }
        let Box2 { low, high: top } = stack.inner;
        let base = stack.title.map_or(low.y, |title| title.high.y);
        let title_size = stack.title.map_or((0.0, 0.0), |title| {
            (title.high.x - title.low.x, title.high.y - title.low.y)
        });
        let rooms = (top.y - base, top.y - low.y);
        let lists = self.list((rooms, title_size.0), (tongue, figure), wrong);
        let mut lists = lists.into_iter();
        if let Some(laid) = lists.next() {
            stack.grow(Span::Bom, laid.size(), |at, items| laid.draw(at, items));
        }
        for laid in lists {
            stack.beside(laid.size(), |at, items| laid.draw(at, items));
        }
        let given = self.hint("projection").and_then(Value::text);
        if !drew_symbol && (given.is_some() || self.many) {
            let spots = if given == Some("third") {
                (13.0, 5.0)
            } else {
                (1.0, 18.0)
            };
            stack.put(3, (24.0, 10.0), |at, items| symbol(spots, at, items));
        }
        if let Some((spot, size, items)) = self.rough(wrong) {
            stack.put(spot, size, |at, out| {
                out.extend(items.iter().map(|item| turned(item, 0.0, at)));
            });
        }
        let flush = match beside {
            Beside::Along(_) => 0.0,
            Beside::Left | Beside::AboveBom => title_size.0,
        };
        if let Some((spot, explicit, laid)) = iso::tolerance_table(self.root, (tongue, flush), wrong)
            && (explicit || !stack.put_bottom_beside(laid.size(), |at, items| laid.draw(at, items)))
        {
            stack.put(spot, laid.size(), |at, items| laid.draw(at, items));
        }
        if let Some(value) = self.hint("general") {
            let text = value.text().unwrap_or("");
            let told = self.hint("notes").is_some_and(|notes| says(notes, text))
                || self.hint("title").is_some_and(|title| says(title, text));
            if text.is_empty() {
                wrong.push("cad.general is a text, such as \"ISO 2768-mK\"".to_owned());
            } else if !told {
                let head = tongue.say("General tolerances");
                self.state(format!("{head} {text}"), &mut stack, wrong);
            }
        }
        if !told_units {
            let units = tongue.say("Units");
            self.state(
                format!("{units}: {}", title::unit_label(self.root)),
                &mut stack,
                wrong,
            );
        }
        if let Some(value) = self.hint("edges") {
            match edges(value, tongue) {
                Some(line) => self.state(line, &mut stack, wrong),
                None => wrong.push("cad.edges is the ISO 13715 state of every other edge, outer then inner, such as [-0.3 mm, 0.3 mm]".to_owned()),
            }
        }
        if let Some(value) = self.hint("notes") {
            let beside = !self.rows.is_empty();
            let spot = place(value, if beside { 4 } else { 3 }, wrong);
            let column = stack.title.map_or(140.0, |area| area.high.x - area.low.x);
            let head = self.hint("heading").and_then(Value::text);
            let head = head.map(|head| tongue.say(head));
            let head = head.map(|head| if beside { head.to_uppercase() } else { head });
            let text = notes(value, if beside { 140.0 } else { column }, head, wrong);
            stack.put(spot, text.size(), |at, items| text.draw(at, items));
        }
        let tables = match self.hint("tables") {
            Some(Value::List(tables)) => tables.as_slice(),
            Some(one) => std::slice::from_ref(one),
            None => &[],
        };
        let mut charts = charts(self.root, &mut Vec::new()).into_iter();
        for value in tables {
            let spot = place(value, 0, wrong);
            let table = if value.field("holes").is_some() {
                let holes = charts.next().unwrap_or_default();
                if holes.is_empty() {
                    continue;
                }
                Table::holes(&holes, value, (tongue, figure))
            } else {
                Table::read(value, (&known, tongue), wrong)
            };
            let laid = table.lay().heavy(if self.rows.is_empty() {
                Weight::Edge
            } else {
                Weight::Every
            });
            let corner = self.corner && value.field("place").is_some();
            stack.asked((spot, corner), laid.size(), |at, items| laid.draw(at, items));
        }
        stack.settle();
        if let Some(block) = zone_block {
            stack.blocks.push(block);
        }
        stack.blocks
    }
}
