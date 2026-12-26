#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sort {
    Round,
    Radius,
    Thread,
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Value {
    pub(crate) sort: Sort,
    pub(crate) size: f64,
    pub(crate) step: f64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Said {
    pub(crate) count: Option<usize>,
    pub(crate) values: Vec<Value>,
    pub(crate) aside: bool,
}

const ROUND: [char; 8] = [
    '\u{2300}', '\u{d8}', '\u{f8}', '\u{2205}', '\u{3a6}', '\u{3c6}', '\u{278}', '\u{424}',
];
const COUNTED: [&str; 6] = ["holes", "places", "plcs", "off", "pcs", "times"];

pub(crate) fn tidy(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let digit = |index: Option<usize>| {
        index
            .and_then(|index| letters.get(index))
            .is_some_and(char::is_ascii_digit)
    };
    letters
        .iter()
        .enumerate()
        .map(|(index, c)| match c {
            ',' if digit(index.checked_sub(1)) && digit(Some(index + 1)) => '.',
            '\u{d7}' | '*' => 'x',
            c if ROUND.contains(c) => '\u{2300}',
            c => *c,
        })
        .collect()
}

fn number(letters: &[char], from: usize) -> Option<(f64, f64, usize)> {
    let mut end = from;
    let mut dot = None;
    while let Some(c) = letters.get(end) {
        if *c == '.' && dot.is_none() && letters.get(end + 1).is_some_and(char::is_ascii_digit) {
            dot = Some(end);
        } else if !c.is_ascii_digit() {
            break;
        }
        end += 1;
    }
    let text: String = letters.get(from..end)?.iter().collect();
    let size = text.parse().ok()?;
    let places = dot.map_or(0, |dot| end - dot - 1);
    let step = (0..places).fold(1.0, |step, _| step / 10.0);
    Some((size, step, end))
}

fn blank(letters: &[char], from: usize) -> usize {
    let spaces = letters.iter().skip(from).take_while(|c| **c == ' ').count();
    from + spaces
}

fn counted(letters: &[char]) -> Option<(usize, usize)> {
    let start = blank(letters, 0);
    let (_, step, end) = number(letters, start).filter(|one| one.1 > 0.5)?;
    let count: usize = letters
        .get(start..end)?
        .iter()
        .collect::<String>()
        .parse()
        .ok()?;
    let next = blank(letters, end);
    let rest: String = letters.get(next..)?.iter().collect();
    let low = rest.to_lowercase();
    if COUNTED.iter().any(|word| low.starts_with(word)) {
        return (step > 0.5).then_some((count, next));
    }
    if !low.starts_with('x') {
        return None;
    }
    let next = blank(letters, next + 1);
    let angle = number(letters, next)
        .is_some_and(|(_, _, end)| letters.get(blank(letters, end)) == Some(&'\u{b0}'));
    (count > 0 && count < 1000 && !angle).then_some((count, next))
}

pub(crate) fn read(text: &str) -> Said {
    let text = tidy(text);
    let letters: Vec<char> = text.chars().collect();
    let (count, mut at) = match counted(&letters) {
        Some((count, next)) => (Some(count), next),
        None => (None, 0),
    };
    let mut values = Vec::new();
    while let Some(c) = letters.get(at).copied() {
        let before = at.checked_sub(1).and_then(|index| letters.get(index));
        let free = before.is_none_or(|c| !c.is_alphanumeric() && !matches!(c, '.' | '-' | '+'));
        let sort = match c {
            '\u{2300}' => Some(Sort::Round),
            'R' if free => Some(Sort::Radius),
            'M' if free => Some(Sort::Thread),
            c if c.is_ascii_digit() && free => Some(Sort::Plain),
            _ => None,
        };
        let from = match sort {
            Some(Sort::Plain) => at,
            Some(_) => blank(&letters, at + 1),
            None => {
                at += 1;
                continue;
            }
        };
        match (sort, number(&letters, from)) {
            (Some(sort), Some((size, step, end))) => {
                values.push(Value { sort, size, step });
                at = end.max(at + 1);
            }
            _ => at += 1,
        }
    }
    let trimmed = text.trim();
    Said {
        count,
        values,
        aside: trimmed.starts_with('(') && trimmed.ends_with(')'),
    }
}

impl Said {
    pub(crate) fn of(&self, sort: Sort) -> impl Iterator<Item = &Value> {
        self.values.iter().filter(move |own| own.sort == sort)
    }
}

impl Value {
    pub(crate) fn fits(&self, real: f64) -> bool {
        (self.size - real).abs() <= 0.51_f64.mul_add(self.step, 0.011)
    }
}
