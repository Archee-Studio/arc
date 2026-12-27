use std::collections::BTreeMap;
use std::sync::LazyLock;

use arc_design::{Node, Quantity, Value, share};

use super::graph::library;
use super::rule::{Way, places};

const SHEET: &str = include_str!("../../cad/data/language/vi.txt");
const OWN: &str = include_str!("vi.txt");
const KEPT: usize = 4;
const FINEST: usize = 10;
const FEW: usize = 3;
const TINY: f64 = 1e-4;
const HUGE: f64 = 1e7;
const MANY: usize = 9;
const MAX_WRAP: usize = 16;

fn has_geometry(node: &Node) -> bool {
    if node.cut {
        return false;
    }
    node.pieces.iter().any(|piece| !piece.cut)
        || node
            .rounds
            .iter()
            .any(|round| round.pieces.iter().any(|piece| !piece.cut))
        || node.nodes.iter().any(has_geometry)
}

fn direct_child(node: &Node) -> Option<&Node> {
    if node.solid || node.cut || !node.pieces.is_empty() || !node.rounds.is_empty() {
        return None;
    }
    let mut geom = node.nodes.iter().filter(|child| has_geometry(child));
    let child = geom.next()?;
    if geom.next().is_some() {
        return None;
    }
    if child.solid || child.cut || child.poses.len() != 1 {
        return None;
    }
    Some(child)
}

pub(crate) fn language(root: &Node) -> Option<&str> {
    if let Some(value) = root.hint("cad", "language").and_then(Value::text) {
        return Some(value);
    }
    let mut cur = root;
    for _ in 0..MAX_WRAP {
        let Some(next) = direct_child(cur) else {
            break;
        };
        if let Some(value) = next.hint("cad", "language").and_then(Value::text) {
            return Some(value);
        }
        cur = next;
    }
    None
}

static WORDS: LazyLock<BTreeMap<String, &str>> = LazyLock::new(|| {
    let parts = share().words.iter().flat_map(|(_, text)| text.lines());
    let lines = SHEET.lines().chain(parts).chain(OWN.lines());
    let pairs = lines.filter_map(|line| line.split_once(" = "));
    pairs.map(|(a, b)| (a.to_lowercase(), b)).collect()
});

#[derive(Clone, Copy)]
pub(super) struct Speech {
    pub(super) foreign: bool,
}

pub(super) fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

pub(super) fn plain(name: &str) -> String {
    name.replace(['_', '.'], " ").trim().to_owned()
}

pub(super) fn clause(about: &str) -> &str {
    let words = |text: &str| text.split_whitespace().count();
    let ends = about.match_indices([';', '(', ':', ',']).map(|(at, _)| at);
    let ends = ends.filter_map(|at| about.get(..at));
    let cut = ends.into_iter().find(|text| words(text) >= FEW);
    let cut = cut.unwrap_or(about).trim();
    let shorter = [" from ", " with "].into_iter().filter_map(|word| {
        let (head, _) = cut.split_once(word)?;
        (words(head) >= FEW).then_some(head)
    });
    let first = shorter.min_by_key(|head| head.len());
    first
        .filter(|_| words(cut) > MANY)
        .unwrap_or(cut)
        .trim_end_matches('.')
}

fn rounded(text: &str, kept: usize) -> String {
    let Ok(value) = text.parse::<f64>() else {
        return text.to_owned();
    };
    if !text.contains('.') {
        return text.to_owned();
    }
    let whole = text.trim_start_matches('-').split('.').next();
    let whole = whole.filter(|whole| *whole != "0").map_or(0, str::len);
    let zeros = text
        .split('.')
        .nth(1)
        .map_or(0, |tail| tail.len() - tail.trim_start_matches('0').len());
    let places = if whole == 0 {
        kept + zeros - 1
    } else {
        kept.saturating_sub(whole)
    };
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn powered(text: &str) -> Option<String> {
    let value: f64 = text.parse().ok()?;
    let size = value.abs();
    if size == 0.0 || (TINY..HUGE).contains(&size) {
        return None;
    }
    let text = format!("{value:.3e}");
    let (number, power) = text.split_once('e')?;
    let number = number.trim_end_matches('0').trim_end_matches('.');
    let raised = power.chars().map(|one| match one {
        '-' => '\u{207b}',
        '1' => '\u{b9}',
        '2' => '\u{b2}',
        '3' => '\u{b3}',
        digit => {
            let place = digit.to_digit(10).unwrap_or_default();
            char::from_u32(0x2070 + place).unwrap_or(digit)
        }
    });
    let raised: String = raised.collect();
    Some(match number {
        "1" => format!("10{raised}"),
        number => format!("{number}\u{b7}10{raised}"),
    })
}

fn decimal(text: &str) -> String {
    let marks: Vec<char> = text.chars().collect();
    let dot = |at: usize| {
        let digit = |at: Option<usize>| {
            at.and_then(|at| marks.get(at))
                .is_some_and(char::is_ascii_digit)
        };
        marks.get(at) == Some(&'.') && digit(at.checked_sub(1)) && digit(Some(at + 1))
    };
    let shown = marks
        .iter()
        .enumerate()
        .map(|(at, one)| if dot(at) { ',' } else { *one });
    shown.collect()
}

impl Speech {
    pub(super) fn of(root: &Node) -> Self {
        let short = language(root)
            .map(str::to_lowercase)
            .and_then(|name| name.split('-').next().map(str::to_owned));
        Self {
            foreign: short.as_deref() == Some("vi"),
        }
    }

    pub(super) fn known(self, text: &str) -> Option<&'static str> {
        self.foreign
            .then(|| WORDS.get(&text.to_lowercase()).copied())?
    }

    pub(super) fn name_or(self, text: &str) -> String {
        let small = text.chars().all(|letter| letter.is_ascii_lowercase());
        let known = self.known(&format!("{text} [text]"));
        match known {
            Some(known) => known.to_owned(),
            None if small => self.name(text),
            None => text.to_owned(),
        }
    }

    pub(super) fn part(self, text: &str) -> String {
        let pieces = text.split(", ").map(|piece| {
            let ends = piece
                .match_indices(' ')
                .map(|(at, _)| at)
                .chain([piece.len()]);
            let ends: Vec<usize> = ends.collect();
            let found = ends.into_iter().rev().find_map(|at| {
                let (head, rest) = piece.split_at_checked(at)?;
                Some(format!("{}{rest}", self.known(head)?))
            });
            found.unwrap_or_else(|| piece.to_owned())
        });
        let whole = pieces.collect::<Vec<_>>().join(", ");
        let words = whole.split_inclusive([' ', '=']).map(|word| {
            if word.starts_with(|one: char| one.is_ascii_digit()) {
                self.decimals(word)
            } else {
                word.to_owned()
            }
        });
        words.collect()
    }

    pub(super) fn say(self, text: &str) -> String {
        self.known(text).unwrap_or(text).to_owned()
    }

    pub(super) fn fill(self, text: &str, values: &[&str]) -> String {
        let text = self.say(text);
        values
            .iter()
            .fold(text, |text, value| text.replacen("{}", value, 1))
    }

    pub(super) fn name(self, name: &str) -> String {
        let name = plain(name);
        let small = |known: &str| {
            let mut letters = known.chars();
            let first = letters.next().into_iter().flat_map(char::to_lowercase);
            first.chain(letters).collect::<String>()
        };
        let counted = || {
            let (head, count) = name.rsplit_once(' ')?;
            let digits = count.chars().all(|one| one.is_ascii_digit());
            digits.then(|| Some(format!("{} {count}", small(self.known(head)?))))?
        };
        let found = self.known(&name).map(small).or_else(counted);
        found.unwrap_or(name)
    }

    pub(super) fn cite(self, place: &str) -> String {
        if let Some(known) = self.known(place) {
            return known.to_owned();
        }
        let words = place.split(' ').map(|word| {
            let bare = word.trim_end_matches([',', ';', ':']);
            let rest = word.get(bare.len()..).unwrap_or_default();
            let known = self.known(&format!("{bare} [cite]"));
            known.map_or_else(|| word.to_owned(), |known| format!("{known}{rest}"))
        });
        words.collect::<Vec<_>>().join(" ")
    }

    pub(super) fn swap(self, text: &str, piece: &str, by: &str) -> String {
        let word = |one: Option<char>| one.is_some_and(char::is_alphanumeric);
        let starts = word(piece.chars().next());
        let ends = word(piece.chars().next_back());
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find(piece).filter(|_| !piece.is_empty()) {
            let before = rest.get(..at).and_then(|head| head.chars().next_back());
            let after = rest
                .get(at + piece.len()..)
                .and_then(|tail| tail.chars().next());
            let (head, tail) = rest.split_at(at + piece.len());
            if !(starts && word(before)) && !(ends && word(after)) {
                out.push_str(head.get(..at).unwrap_or_default());
                out.push_str(by);
            } else {
                out.push_str(head);
            }
            rest = tail;
        }
        out.push_str(rest);
        out
    }

    pub(super) fn decimals(self, text: &str) -> String {
        if self.foreign {
            decimal(text)
        } else {
            text.to_owned()
        }
    }

    pub(super) fn label(self, node: &Node, name: &str, value: &Value) -> String {
        let name = name.rsplit('.').next().unwrap_or(name);
        let known = || self.known(&format!("{}.{name}", node.of));
        let labels = node.facts.iter().find(|fact| fact.name == "labels");
        let own = labels.and_then(|fact| Some((fact, fact.value.field(name)?.text()?)));
        match own {
            Some((fact, own)) if fact.file.starts_with("std/") => known().unwrap_or(own).to_owned(),
            Some((_, own)) => own.to_owned(),
            None => known().map_or_else(|| self.field(name, value), str::to_owned),
        }
    }

    fn field(self, name: &str, value: &Value) -> String {
        let unit = match value {
            Value::Number(number) => number.shown().1,
            Value::Record(_) => "record".to_owned(),
            _ => "text".to_owned(),
        };
        let unit = if unit.is_empty() { "1" } else { &unit };
        let known = self.known(&format!("{} [{unit}]", plain(name)));
        known.map_or_else(|| self.name(name), str::to_owned)
    }

    pub(super) fn note(self, node: &Node, name: &str) -> String {
        let known = self.known(&format!("{}.notes.{name}", node.of));
        let note = || node.fact("notes")?.field(name)?.text();
        known.or_else(note).unwrap_or_default().to_owned()
    }

    pub(super) fn warned(self, node: &Node, say: &str) -> String {
        let known = self.known(&format!("{}: {say}", node.of));
        known.map_or_else(|| self.say(say), str::to_owned)
    }

    pub(super) fn quoted(self, text: &str) -> String {
        let pieces: Vec<&str> = text.split('`').collect();
        let plain = pieces.iter().step_by(2).copied();
        let form = plain.collect::<Vec<_>>().join("{}");
        let names = pieces.iter().skip(1).step_by(2).map(|one| {
            let known = self.known(one).map(str::to_owned);
            known.unwrap_or_else(|| self.name(one.rsplit('.').next().unwrap_or(one)))
        });
        let names: Vec<String> = names.collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        if self.known(&form).is_none()
            && let Some((count, rest)) = form.split_once(' ')
            && !count.is_empty()
            && count.bytes().all(|byte| byte.is_ascii_digit())
            && self.known(&format!("{{}} {rest}")).is_some()
        {
            let mut all = Vec::with_capacity(names.len() + 1);
            all.push(count);
            all.extend(names);
            return self.fill(&format!("{{}} {rest}"), &all);
        }
        self.fill(&form, &names)
    }

    pub(super) fn retold(self, text: &str, pieces: &[String]) -> String {
        let told = pieces.iter().fold(text.to_owned(), |told, piece| {
            let bare = piece.trim();
            let known = self.known(&format!("{bare} [why]"));
            let known = known.or_else(|| self.known(bare));
            known.map_or_else(|| told.clone(), |known| self.swap(&told, bare, known))
        });
        self.decimals(&told)
    }

    pub(super) fn homed(self, name: &str) -> String {
        let said = self.home(name);
        if self.foreign && said == plain(name) {
            return String::new();
        }
        said
    }

    pub(super) fn home(self, name: &str) -> String {
        let spaced = plain(name);
        let known = self.known(&format!("{spaced} [at]"));
        known.map_or_else(|| self.name(name), str::to_owned)
    }

    pub(super) fn path(self, raw: &str) -> String {
        let parts: Vec<String> = raw
            .split('.')
            .filter(|seg| !seg.is_empty())
            .map(|seg| self.home(seg))
            .filter(|seg| !seg.is_empty())
            .collect();
        if parts.is_empty() {
            plain(raw)
        } else {
            parts.join(" / ")
        }
    }

    pub(super) fn digits(self, number: &str) -> String {
        self.kept(number, KEPT)
    }

    fn kept(self, number: &str, kept: usize) -> String {
        let number = rounded(number, kept);
        let number = powered(&number).unwrap_or(number);
        let number = if self.foreign {
            number.replace('.', ",")
        } else {
            number
        };
        number.replace('-', "\u{2212}")
    }

    pub(super) fn unit(self, unit: &str) -> String {
        let unit = match unit {
            "mps" => "m/s",
            "deg" => "\u{b0}",
            "Nm" => "N\u{b7}m",
            "kNm" => "kN\u{b7}m",
            "Nmm" => "N\u{b7}mm",
            "rpm" if self.foreign => "vg/ph",
            unit => unit,
        };
        let unit = self.known(unit).unwrap_or(unit);
        let pairs = [
            ("um", "\u{b5}m"),
            ("^1", ""),
            ("^2", "\u{b2}"),
            ("^3", "\u{b3}"),
            ("^4", "\u{2074}"),
            ("*", "\u{b7}"),
            ("/", "/\u{2060}"),
        ];
        pairs
            .into_iter()
            .fold(unit.to_owned(), |unit, (old, new)| unit.replace(old, new))
    }

    pub(super) fn measure(self, number: &Quantity) -> (String, String) {
        let (digits, unit) = self.told_in(number);
        (self.digits(&digits), unit)
    }

    fn told_in(self, number: &Quantity) -> (String, String) {
        let step = arc_syntax::DIM_STEP;
        let [length, mass, time, heat, turn] = number.dims;
        let (digits, unit) = number.shown();
        if unit.contains('^') && [mass, time, heat, turn] == [step, -2 * step, 0, 0] {
            let digits = Quantity::plain(number.base / 1000.0).shown().0;
            let power = length / step - 1;
            if length % step == 0 && power > 0 {
                return (digits, self.unit(&format!("N*mm^{power}")));
            }
        }
        if unit.contains('^') && [mass, time, heat, turn] == [-step, 2 * step, 0, 0] {
            let digits = Quantity::plain(number.base * 1000.0).shown().0;
            return match length / step + 1 {
                0 => (digits, "1/N".to_owned()),
                power => (digits, self.unit(&format!("mm^{power}/N"))),
            };
        }
        (digits, self.unit(&unit))
    }

    pub(super) fn pair(self, (a, b): (&Quantity, &Quantity), way: Way) -> (String, String) {
        let pass = way.holds(a.base, b.base).into();
        let (x, y) = (a.shown(), b.shown());
        let told = |kept: &usize| {
            let (x, y) = (rounded(&x.0, *kept), rounded(&y.0, *kept));
            places(&x, &y, way, pass)
        };
        let same = x.1 == y.1;
        let kept = (KEPT..FINEST).find(told).filter(|_| same).unwrap_or(KEPT);
        (self.exact(a, kept), self.exact(b, kept))
    }

    pub(super) fn number(self, number: &Quantity) -> String {
        self.exact(number, KEPT)
    }

    fn exact(self, number: &Quantity, kept: usize) -> String {
        let (digits, unit) = self.told_in(number);
        let fit = number.fit.as_deref().unwrap_or_default();
        let gap = if unit.is_empty() { "" } else { "\u{a0}" };
        let text = format!("{}{gap}{unit} {fit}", self.kept(&digits, kept));
        text.trim_end().to_owned()
    }

    pub(super) fn shown(self, value: &Value) -> String {
        match value {
            Value::Number(number) => self.number(number),
            Value::Text(text) => self.name_or(text),
            Value::Flag(flag) => self.say(if *flag { "yes" } else { "no" }),
            Value::Record(fields) => {
                let fields = fields.iter().map(|(name, value)| {
                    format!("{} = {}", self.field(name, value), self.shown(value))
                });
                fields.collect::<Vec<_>>().join("; ")
            }
            value => value.to_string(),
        }
    }

    pub(super) fn title(self, node: &Node) -> String {
        let named = node.fact("name").and_then(Value::text);
        if let Some(told) = self.known(&node.of).filter(|_| library(node)) {
            return capital(told);
        }
        let about = node.fact("about").and_then(Value::text);
        let text = match (named.filter(|_| !library(node)), about) {
            (Some(name), _) => name.to_owned(),
            (None, Some(about)) => clause(about).replace('_', " "),
            (None, None) => plain(&node.of),
        };
        capital(&self.say(&text))
    }
}

#[cfg(test)]
#[path = "speech.test.rs"]
mod tests;
