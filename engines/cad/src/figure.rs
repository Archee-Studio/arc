use arc_design::{Node, Quantity, Value};
use arc_syntax::{Dims, Unit, unit};

use crate::tongue::Tongue;

const LONG: usize = 5;
const FIGURES: usize = 4;
const OTHER: [(&str, &str); 2] = [("rev/min", "rpm"), ("r/min", "rpm")];
const NEAT: [(&str, &str); 4] = [
    ("deg", "\u{b0}"),
    ("mps", "m/s"),
    ("*", "\u{b7}"),
    ("^3", "\u{b3}"),
];
const WRITTEN: [&str; 4] = ["text", "lines", "split", "head"];
const KEPT: [&str; 4] = ["widths", "row", "text", "place"];
const TOP: [&str; 5] = ["notes", "tables", "title", "dims", "marks"];
const INNER: [&str; 2] = ["dims", "marks"];

#[derive(Clone, Debug)]
pub struct Found {
    pub number: String,
    pub word: String,
    pub unit: Option<Unit>,
    from: usize,
    to: usize,
    end: usize,
}

impl Found {
    #[must_use]
    pub fn values(&self) -> Vec<f64> {
        let mut out = Vec::new();
        if let Some((whole, part)) = self.number.rsplit_once(['.', ',']) {
            let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
            out.extend(format!("{whole}.{part}").parse::<f64>().ok());
            if part.len() == 3 && self.number.contains(',') {
                out.extend(format!("{whole}{part}").parse::<f64>().ok());
            }
        } else {
            out.extend(self.number.parse::<f64>().ok());
        }
        out
    }
}

#[must_use]
pub fn named(word: &str) -> Option<Unit> {
    let other = OTHER.iter().find(|(known, _)| *known == word);
    let name = other.map(|(_, name)| *name).or_else(|| Tongue::unit(word));
    unit(name.unwrap_or(word)).filter(|unit| unit.dims != [0; 5])
}

fn number(text: &str) -> usize {
    let mut letters = text.char_indices().peekable();
    let mut end = 0;
    while let Some((at, c)) = letters.next() {
        let next = letters.peek().is_some_and(|(_, c)| c.is_ascii_digit());
        if !(c.is_ascii_digit() || ".,".contains(c) && next) {
            break;
        }
        end = at + 1;
    }
    end
}

fn starts(head: &str) -> bool {
    let mut back = head.chars().rev();
    match back.next() {
        None => true,
        Some('-' | '+') => back.next().is_none_or(char::is_whitespace),
        Some(c) => c.is_whitespace() || "(=\u{2248}~\u{b1}\u{2300}\u{d7}".contains(c),
    }
}

#[must_use]
pub fn found(text: &str) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for (from, c) in text.char_indices() {
        let (Some(head), Some(tail)) = (text.get(..from), text.get(from..)) else {
            continue;
        };
        let past = out.last().is_none_or(|last| from >= last.to);
        if !c.is_ascii_digit() || !past || !starts(head) {
            continue;
        }
        let to = from + number(tail);
        let rest = text.get(to..).unwrap_or("");
        let bare = rest.trim_start_matches([' ', '\u{a0}']);
        let of = |c: char| c.is_alphanumeric() || "/^*\u{b7}".contains(c);
        let word = bare.split(|c| !of(c)).next().unwrap_or("");
        let word = word.trim_end_matches('/');
        let unit = named(word);
        if unit.is_none() && bare.len() == rest.len() && !word.is_empty() {
            continue;
        }
        let end = if unit.is_some() {
            text.len() - bare.len() + word.len()
        } else {
            to
        };
        out.push(Found {
            number: text.get(from..to).unwrap_or("").to_owned(),
            word: word.to_owned(),
            unit,
            from,
            to,
            end,
        });
    }
    out
}

fn chamfer(head: &str) -> bool {
    head.strip_suffix('C').is_some_and(|before| {
        before
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

fn times_angle(rest: &str) -> bool {
    let Some(after_x) = rest
        .strip_prefix('x')
        .or_else(|| rest.strip_prefix('\u{d7}'))
    else {
        return false;
    };
    let after_num = after_x.trim_start_matches(|c: char| c.is_ascii_digit() || ".,".contains(c));
    after_num.len() < after_x.len() && after_num.starts_with('\u{b0}')
}

fn assigned(head: &str) -> bool {
    let Some(lhs) = head.trim_end().strip_suffix('=') else {
        return false;
    };
    let name = lhs
        .trim_end()
        .rsplit(|c: char| !c.is_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    name.len() == 1 && name.chars().all(|c| c.is_ascii_alphabetic())
}

fn designated(head: &str) -> bool {
    if chamfer(head) {
        return false;
    }
    let run = |c: char| c.is_ascii_digit() || ".,x".contains(c);
    let first = head.trim_end_matches(run).chars().next_back();
    first.is_some_and(|c| c.is_alphabetic() && c != 'R')
}

fn sized(head: &str) -> bool {
    let other = head.trim_end_matches(|c: char| c.is_ascii_digit() || ".,x".contains(c));
    let run = head.strip_prefix(other).unwrap_or(head);
    run.ends_with('x') && run.split('x').filter(|part| !part.is_empty()).count() > 1
}

fn measured(head: &str, rest: &str) -> bool {
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let ratio = head.strip_suffix(':').map(|head| head.chars().next_back());
    let over = rest.strip_prefix(':').map(|rest| rest.chars().next());
    let word = rest.trim_start_matches([' ', '\u{a0}']);
    let word = word.split(|c: char| !(c.is_alphanumeric() || "/^*\u{b7}".contains(c)));
    ["Ra ", "Rz ", " x ", "R", "\u{2300}", "\u{b1}"]
        .iter()
        .any(|sign| head.ends_with(sign))
        || ["\u{b0}", " x "].iter().any(|sign| rest.starts_with(sign))
        || chamfer(head)
        || times_angle(rest)
        || sized(head)
        || assigned(head)
        || ratio.is_some_and(digit)
        || over.is_some_and(digit)
        || word.into_iter().next().and_then(named).is_some()
}

pub(crate) fn decimals((text, size): (&str, bool)) -> String {
    let size =
        size && text.starts_with(|c: char| c.is_ascii_digit() || "\u{2300}R(\u{b1}".contains(c));
    let mut out = String::new();
    let mut last = 0;
    for (at, _) in text.match_indices('.') {
        let (Some(before), Some(after)) = (text.get(..at), text.get(at + 1..)) else {
            continue;
        };
        let head = before.trim_end_matches(|c: char| c.is_ascii_digit());
        let rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
        let whole = head.len() < before.len() && rest.len() < after.len();
        let dated = head.ends_with('.') || rest.starts_with('.');
        if !whole || dated || designated(head) || !(size || measured(head, rest)) {
            continue;
        }
        out.push_str(text.get(last..at).unwrap_or(""));
        out.push(',');
        last = at + 1;
    }
    out.push_str(text.get(last..).unwrap_or(""));
    out
}

const fn exact(dims: Dims) -> bool {
    matches!(dims, [_, 0, 0, 0, 0] | [0, 0, 0, 0, _])
}

fn short(number: &str) -> String {
    let digits = number.trim_start_matches(['0', '.']);
    let count = digits.chars().filter(char::is_ascii_digit).count();
    let whole = number.split('.').next().unwrap_or("");
    let Ok(value) = number.parse::<f64>() else {
        return number.to_owned();
    };
    if count <= LONG || !number.contains('.') {
        return number.to_owned();
    }
    let places = if value < 1.0 {
        let zeros = number.len().saturating_sub(digits.len() + 1);
        zeros + FIGURES - 1
    } else {
        FIGURES.saturating_sub(whole.len())
    };
    let text = format!("{value:.places$}");
    if places == 0 {
        return text;
    }
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Figure {
    tongue: Tongue,
    comma: bool,
}

impl Figure {
    pub(crate) fn of(root: &Node) -> Self {
        let style = crate::wrap::sheet_hint(root, "style");
        let comma = style.and_then(|style| style.field("comma"));
        Self {
            tongue: Tongue::of(root),
            comma: comma.and_then(Value::flag) == Some(true),
        }
    }

    pub(crate) fn local(self, number: &str) -> String {
        if self.comma && !number.contains(',') {
            return number.replacen('.', ",", 1);
        }
        number.to_owned()
    }

    fn word(self, word: &str) -> String {
        if let Some(own) = self.tongue.word(word) {
            return format!(" {own}");
        }
        let known = NEAT.iter().fold(word.to_owned(), |word, (from, to)| {
            if from.len() > 2 && word != *from {
                return word;
            }
            word.replace(from, to)
        });
        if known == "\u{b0}" {
            return known;
        }
        format!(" {known}")
    }

    pub(crate) fn text(self, text: &str) -> String {
        let mut out = String::new();
        let mut last = 0;
        for one in found(text) {
            out.push_str(text.get(last..one.from).unwrap_or(""));
            last = one.end;
            let rest = text.get(one.to..).unwrap_or("");
            let beside = out.ends_with(" x ") || rest.starts_with(" x ");
            let number = match &one.unit {
                Some(unit) if !exact(unit.dims) => self.local(&short(&one.number)),
                None if !beside => one.number,
                _ => self.local(&one.number),
            };
            out.push_str(&number);
            if one.unit.is_some() {
                out.push_str(&self.word(&one.word));
            }
        }
        out.push_str(text.get(last..).unwrap_or(""));
        out
    }

    fn number(self, quantity: &Quantity) -> String {
        let text = quantity.to_string();
        if quantity.dims == [0; 5] {
            return self.local(&text);
        }
        self.text(&text)
    }

    pub(crate) fn value(self, value: &Value) -> String {
        match value {
            Value::Number(quantity) => self.number(quantity),
            Value::Text(text) => self.text(text),
            other => other.to_string(),
        }
    }

    fn cell(self, value: &mut Value) {
        match value {
            Value::Number(_) | Value::Text(_) => *value = Value::Text(self.value(value)),
            Value::List(items) => items.iter_mut().for_each(|item| self.cell(item)),
            Value::Record(fields) => {
                let own = fields.iter_mut();
                let own = own.filter(|(name, _)| WRITTEN.contains(&name.as_str()));
                own.for_each(|(_, value)| self.cell(value));
            }
            _ => {}
        }
    }

    fn table(self, value: &mut Value) {
        match value {
            Value::List(items) => items.iter_mut().for_each(|item| self.table(item)),
            Value::Record(fields) => {
                let own = fields.iter_mut();
                let own = own.filter(|(name, _)| !KEPT.contains(&name.as_str()));
                own.for_each(|(_, value)| self.cell(value));
            }
            _ => {}
        }
    }

    fn mark(self, value: &mut Value) {
        match value {
            Value::List(items) => items.iter_mut().for_each(|item| self.mark(item)),
            Value::Record(fields) => {
                for (name, value) in fields {
                    match value {
                        Value::Text(text) if ["text", "say"].contains(&name.as_str()) => {
                            *text = self.text(text);
                        }
                        other => self.mark(other),
                    }
                }
            }
            _ => {}
        }
    }

    fn facts(self, node: &mut Node, read: &[&str]) {
        let own = node.facts.iter_mut().filter(|fact| fact.name == "cad");
        for fact in own {
            let Value::Record(fields) = &mut fact.value else {
                continue;
            };
            let read = fields
                .iter_mut()
                .filter(|(name, _)| read.contains(&name.as_str()));
            for (name, value) in read {
                match name.as_str() {
                    "notes" => self.cell(value),
                    "tables" | "title" => self.table(value),
                    _ => self.mark(value),
                }
            }
        }
    }

    fn inner(self, node: &mut Node) {
        self.facts(node, &INNER);
        for inner in &mut node.nodes {
            self.inner(inner);
        }
    }

    pub(crate) fn write(self, root: &mut Node) {
        self.facts(root, &TOP);
        for inner in &mut root.nodes {
            self.inner(inner);
        }
    }
}

#[cfg(test)]
#[path = "figure.test.rs"]
mod tests;
