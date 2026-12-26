use std::path::Path;

use crate::ink::{Drawing, Word};

#[derive(Debug)]
pub(crate) struct Title {
    pub(crate) part: String,
    pub(crate) head: String,
}

fn below<'d>(words: &'d [Word], label: &str) -> Option<&'d Word> {
    let head = words
        .iter()
        .find(|word| word.text.trim_end_matches(':').eq_ignore_ascii_case(label))?;
    words
        .iter()
        .filter(|word| {
            word.paper == head.paper
                && (word.at.x - head.at.x).abs() < 0.5 * head.height
                && word.at.y < head.at.y - 1e-6
                && head.at.y - word.at.y < 4.0 * head.height
                && word.height > head.height
        })
        .max_by(|a, b| a.at.y.total_cmp(&b.at.y))
}

fn part(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut out: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if !out.starts_with(|c: char| c.is_ascii_lowercase()) {
        out.insert_str(0, "part_");
    }
    out
}

fn quoted(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| {
            if c == '"' || c == '\\' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    format!("\"{}\"", flat.trim())
}

pub(crate) fn title(drawing: &Drawing, path: &Path) -> Title {
    let words: Vec<Word> = drawing
        .words
        .iter()
        .filter(|word| !word.text.is_empty())
        .cloned()
        .collect();
    let part = part(path);
    let mut head = format!("arc {}\n\npart {part} {{\n", arc_syntax::VERSION);
    let mut line = |name: &str, text: &str| {
        head.push_str("  ");
        head.push_str(name);
        head.push_str(" = ");
        head.push_str(&quoted(text));
        head.push('\n');
    };
    let known = |tag: &str| {
        let own = drawing.fields.iter().filter(|(name, _)| {
            let rest = name
                .strip_prefix(tag)
                .map(|rest| rest.strip_prefix('_').unwrap_or(rest));
            rest.is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
        });
        let text: Vec<&str> = own.map(|(_, text)| text.as_str()).collect();
        let text = text.join(" ").trim().to_owned();
        (!text.is_empty()).then_some(text)
    };
    let material = below(&words, "MATERIAL");
    let tall = words
        .iter()
        .filter(|word| word.paper)
        .max_by(|a, b| a.height.total_cmp(&b.height))
        .filter(|_| {
            words
                .iter()
                .any(|word| word.paper && word.text == "MATERIAL")
        });
    let name = tall.or_else(|| below(&words, "NAME").or_else(|| below(&words, "TITLE")));
    if let Some(name) = known("NAME").or_else(|| Some(name?.text.clone())) {
        line("name", &name);
    }
    if let Some(material) = known("MATERIAL").or_else(|| Some(material?.text.clone())) {
        line("material", &material);
    }
    Title { part, head }
}

pub(crate) fn thickness(drawing: &Drawing) -> Option<f64> {
    drawing.words.iter().find_map(|word| {
        let text = word.text.to_ascii_lowercase();
        let rest = text
            .strip_prefix("thickness")
            .or_else(|| text.strip_prefix("thk"))
            .or_else(|| text.strip_prefix("t ="))
            .or_else(|| text.strip_prefix("t="))?;
        let rest = rest.trim_start_matches([' ', '=', ':']);
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        rest.get(..end)?.parse().ok().filter(|size| *size > 0.0)
    })
}
