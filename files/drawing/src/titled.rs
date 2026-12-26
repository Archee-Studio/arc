use arc_geom::sheet::{Item, Lettering, Mark, Sheet, quoted};

use arc_syntax::Lines as _;

const MOST: usize = 24;
const SHOWN: usize = 80;
const ALONE: [&str; 3] = ["scale", "mass", "sheet"];
const STRAIGHT: f64 = 0.2;
const UNDER: f64 = 4.0;

struct Word<'a> {
    handle: &'a str,
    own: &'a Lettering,
}

fn known(text: &str) -> Option<&'static str> {
    let low = text.trim().trim_end_matches([':', '.']).to_lowercase();
    crate::review::title_label(&low)
}

fn headed(text: &str) -> bool {
    let low = text.trim().to_lowercase();
    known(&low).is_some()
        || low
            .char_indices()
            .filter(|(_, own)| own.is_whitespace())
            .any(|(at, _)| low.get(..at).and_then(known) == Some("scale"))
}

fn says(text: &str) -> bool {
    text.lines().any(|line| {
        line.split_once(':')
            .is_some_and(|(head, rest)| headed(head) && rest.chars().any(char::is_alphanumeric))
    })
}

fn under<'a>(label: &Word<'_>, words: &'a [Word<'a>]) -> Option<&'a Word<'a>> {
    let high = label.own.height;
    let below = |own: &Word<'_>| {
        let ([x, y], [a, b]) = (label.own.at, own.own.at);
        ((x - a).abs() <= STRAIGHT * high && y - b > STRAIGHT * high && y - b <= UNDER * high)
            .then_some(y - b)
    };
    let (_, own) = words
        .iter()
        .filter_map(|own| below(own).map(|far| (far, own)))
        .min_by(|(a, _), (b, _)| a.total_cmp(b))?;
    let text = own.own.text.as_str();
    (known(text).is_none() && !says(text) && text.chars().any(char::is_alphanumeric)).then_some(own)
}

fn words(items: &[Item]) -> Vec<Word<'_>> {
    let held = items.iter().filter_map(|item| match &item.mark {
        Mark::Text(own) => Some(Word {
            handle: &item.look.handle,
            own,
        }),
        _ => None,
    });
    held.filter(|own| own.own.rotation.abs() < f64::EPSILON)
        .collect()
}

fn told(word: &Word<'_>) -> String {
    format!("{} {}", word.handle, quoted(&word.own.text, SHOWN))
}

fn rows(items: &[Item], place: &str) -> Vec<String> {
    let words = words(items);
    let mut out = Vec::new();
    for word in &words {
        let [x, y] = word.own.at.map(|own| (own * 10.0).round() / 10.0);
        if says(&word.own.text) {
            out.push(format!(" {} at {x},{y}{place}", told(word)));
        } else if known(&word.own.text).is_some_and(|own| ALONE.contains(&own))
            && let Some(value) = under(word, &words)
        {
            let (label, value) = (told(word), told(value));
            out.push(format!(
                " {label}, right under it {value}, at {x},{y}{place}"
            ));
        }
    }
    out
}

#[must_use]
pub fn titled_text(sheet: &Sheet) -> String {
    let mut all = rows(&sheet.items, "");
    if let Some(model) = &sheet.model {
        all.extend(rows(model, " in the model"));
    }
    let mut out = String::new();
    if all.is_empty() {
        return out;
    }
    out.line(format_args!(
        "what the sheet writes about itself, label and value, {}:",
        all.len()
    ));
    for own in all.iter().take(MOST) {
        out.line(format_args!("{own}"));
    }
    if all.len() > MOST {
        out.line(format_args!(" +{} more", all.len().saturating_sub(MOST)));
    }
    out
}

#[cfg(test)]
#[path = "titled.test.rs"]
mod tests;
