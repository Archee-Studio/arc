use regex::{Regex, RegexBuilder};

const SIGNS: [char; 8] = ['\\', '^', '$', '(', '[', '*', '+', '?'];

pub(crate) struct Words {
    plain: Vec<String>,
    shapes: Vec<Regex>,
}

fn shape(item: &str) -> Option<Regex> {
    if !item.contains(SIGNS) {
        return None;
    }
    RegexBuilder::new(item).case_insensitive(true).build().ok()
}

impl Words {
    pub(crate) fn new(like: &[String]) -> Self {
        let like: Vec<String> = like.iter().map(|item| item.replace("\\|", "|")).collect();
        let like = like.as_slice();
        let whole = like.join(",");
        let joined = like.len() > 1 && like.iter().any(|item| shape(item).is_none());
        if joined && let Some(one) = shape(&whole) {
            return Self {
                plain: Vec::new(),
                shapes: vec![one],
            };
        }
        let mut plain = Vec::new();
        let mut shapes = Vec::new();
        for item in like {
            match shape(item) {
                Some(one) => shapes.push(one),
                None => plain.extend(
                    item.split('|')
                        .map(|part| part.trim().to_lowercase())
                        .filter(|part| !part.is_empty()),
                ),
            }
        }
        Self { plain, shapes }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.plain.is_empty() && self.shapes.is_empty()
    }

    pub(crate) fn hit(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        self.plain.iter().any(|word| lower.contains(word.as_str()))
            || self.shapes.iter().any(|one| one.is_match(text))
    }
}

pub(crate) fn asked(like: &[String], name: &str) -> bool {
    like.iter().any(|item| {
        item.split(|c: char| !(c.is_alphanumeric() || c == '_'))
            .any(|word| word.eq_ignore_ascii_case(name))
    })
}

#[cfg(test)]
#[path = "words.test.rs"]
mod tests;
