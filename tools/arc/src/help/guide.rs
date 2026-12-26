use std::sync::OnceLock;

use arc_design::share;
use clap::ValueEnum;

#[must_use]
pub fn guide() -> &'static str {
    Topic::Guide.text().unwrap_or("")
}

const ALL: &str = "all";

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Topic {
    Guide,
    Quick,
    Errors,
    Calc,
    Kit,
    Draw,
    Sheet,
    Checks,
    #[value(alias = "change")]
    Autocad,
    Build,
    Drive,
    Job,
    Questions,
}

impl Topic {
    const fn files(self) -> &'static [&'static str] {
        match self {
            Self::Guide => &["guide"],
            Self::Quick => &["quick"],
            Self::Errors => &["errors"],
            Self::Calc => &["calc"],
            Self::Kit => &["kit"],
            Self::Draw => &["draw"],
            Self::Sheet => &["sheet"],
            Self::Checks => &["checks"],
            Self::Autocad => &["autocad"],
            Self::Build => &["build"],
            Self::Drive => &["drive", "order"],
            Self::Job => &["job", "order"],
            Self::Questions => &["questions"],
        }
    }

    pub(crate) fn text(self) -> Option<&'static str> {
        static PAGES: OnceLock<Vec<(Topic, &'static str)>> = OnceLock::new();
        let pages = PAGES.get_or_init(|| {
            let share = share();
            let each = Self::value_variants().iter().filter_map(|topic| {
                let parts: Option<Vec<&str>> =
                    topic.files().iter().map(|name| share.page(name)).collect();
                let text = match parts?.as_slice() {
                    [one] => *one,
                    many => Box::leak(many.concat().into_boxed_str()),
                };
                Some((*topic, text))
            });
            each.collect()
        });
        pages
            .iter()
            .find(|(topic, _)| *topic == self)
            .map(|(_, text)| *text)
    }

    fn missing(self) -> String {
        let name = self.files().first().copied().unwrap_or("guide");
        format!("no page `{name}.md`: {}\n", share().docs.missing())
    }

    fn name(self) -> String {
        self.to_possible_value()
            .map_or_else(String::new, |value| value.get_name().to_owned())
    }
}

pub(crate) struct Section<'a> {
    pub(crate) key: String,
    pub(crate) title: &'a str,
    pub(crate) body: &'a str,
    keywords: Vec<String>,
}

pub(crate) struct Page<'a> {
    head: &'a str,
    sections: Vec<Section<'a>>,
}

fn norm_word(raw: &str) -> String {
    raw.to_lowercase()
        .replace(|one: char| !one.is_alphanumeric(), "")
}

fn stem_matches(word: &str, asked: &str) -> bool {
    if word == asked {
        return true;
    }
    if word.strip_suffix('s') == Some(asked) || asked.strip_suffix('s') == Some(word) {
        return true;
    }
    word.len() >= 4
        && asked.len() >= 4
        && (word.strip_suffix("es") == Some(asked) || asked.strip_suffix("es") == Some(word))
}

const STOP_WORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "from", "are", "not", "all", "its", "one", "two", "you",
    "your", "can", "use", "only", "when", "into", "this", "each", "has", "was", "but", "how",
];

fn extract_ident_after(rest: &str) -> Option<String> {
    let trimmed = rest.trim_start();
    let end = trimmed
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .unwrap_or(trimmed.len());
    let ident = trimmed.get(..end)?.to_lowercase();
    if ident.len() < 2 || STOP_WORDS.contains(&ident.as_str()) {
        return None;
    }
    let after = trimmed.get(end..)?.trim_start();
    (after.starts_with('=') && !after.starts_with("==")).then_some(ident)
}

fn push_unique(out: &mut Vec<String>, word: String) {
    if word.len() >= 2 && !STOP_WORDS.contains(&word.as_str()) && !out.contains(&word) {
        out.push(word);
    }
}

fn extract_keywords(title: &str, body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in title.split_whitespace() {
        push_unique(&mut out, norm_word(raw));
    }
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(after) = trimmed.strip_prefix("- ")
            && let Some((lead, _)) = after.split_once(':')
        {
            let word = norm_word(lead.trim());
            if !lead.contains(' ') {
                push_unique(&mut out, word);
            }
        }
        let mut scan = trimmed;
        while let Some((_, after)) = scan.split_once('{') {
            if let Some(key) = extract_ident_after(after) {
                push_unique(&mut out, key);
            }
            scan = after;
        }
        let mut scan = trimmed;
        while let Some((_, after)) = scan.split_once(',') {
            if let Some(key) = extract_ident_after(after) {
                push_unique(&mut out, key);
            }
            scan = after;
        }
        if let Some(key) = extract_ident_after(trimmed) {
            push_unique(&mut out, key);
        }
    }
    out
}

pub(crate) fn key(title: &str) -> String {
    let word = title
        .split_whitespace()
        .find(|word| word.chars().any(char::is_alphabetic));
    word.map_or_else(String::new, norm_word)
}

impl<'a> Page<'a> {
    pub(crate) fn of(topic: Topic) -> Option<Self> {
        topic.text().map(Self::parse)
    }

    pub(crate) fn parse(text: &'a str) -> Self {
        let mut cuts: Vec<usize> = text.match_indices("\n## ").map(|(at, _)| at + 1).collect();
        cuts.push(text.len());
        let first = cuts.first().copied().unwrap_or(text.len());
        let sections = cuts
            .windows(2)
            .filter_map(|pair| {
                let [from, to] = pair else { return None };
                let body = text.get(*from..*to)?;
                let body = body.strip_suffix("---\n").unwrap_or(body);
                let title = body.lines().next()?.trim_start_matches("## ").trim();
                Some(Section {
                    key: key(title),
                    title,
                    keywords: extract_keywords(title, body),
                    body,
                })
            })
            .collect();
        Self {
            head: text.get(..first).unwrap_or(text),
            sections,
        }
    }

    fn index(&self, name: &str) -> String {
        let lines = self.sections.iter().map(|one| {
            if one.title.to_lowercase() == one.key {
                format!("- {}\n", one.key)
            } else {
                format!("- {}: {}\n", one.key, one.title)
            }
        });
        let lines: String = lines.collect();
        format!(
            "Sections: `arc --skill {name} KEY...` prints those, `{ALL}` the whole page.\n{lines}\n"
        )
    }

    fn shown(&self, name: &str, _whole: Whole) -> String {
        let mut out = format!("{}{}", self.head, self.index(name));
        for one in &self.sections {
            out.push_str(one.body);
        }
        out
    }

    fn key_score(body: &str, asked: &str) -> usize {
        let pat_eq = format!("{asked} =");
        let pat_cad = format!("cad = {{ {asked} =");
        let lower = body.to_lowercase();
        lower.matches(&pat_cad).count() * 4 + lower.matches(&pat_eq).count()
    }

    fn find(&self, asked: &str) -> Option<&Section<'a>> {
        let asked_raw = asked.to_lowercase();
        let asked = norm_word(asked);
        if asked.is_empty() {
            return None;
        }
        let exact = self
            .sections
            .iter()
            .find(|one| one.key == asked || one.title.to_lowercase() == asked_raw);
        if exact.is_some() {
            return exact;
        }
        let title_word = {
            let mut inside = self.sections.iter().filter(|one| {
                one.title
                    .split_whitespace()
                    .any(|word| stem_matches(&norm_word(word), &asked))
            });
            let first = inside.next();
            if inside.next().is_none() { first } else { None }
        };
        if title_word.is_some() {
            return title_word;
        }
        let key_prefix = {
            let mut near = self
                .sections
                .iter()
                .filter(|one| one.key.starts_with(&asked));
            let first = near.next();
            if near.next().is_none() { first } else { None }
        };
        if key_prefix.is_some() {
            return key_prefix;
        }
        let kw_matches: Vec<&Section<'a>> = self
            .sections
            .iter()
            .filter(|one| one.keywords.iter().any(|kw| stem_matches(kw, &asked)))
            .collect();
        if let [only] = kw_matches.as_slice() {
            return Some(only);
        }
        if !kw_matches.is_empty() {
            let best = kw_matches
                .iter()
                .copied()
                .max_by_key(|one| Self::key_score(one.body, &asked));
            if let Some(winner) = best
                && Self::key_score(winner.body, &asked) > 0
            {
                return Some(winner);
            }
        }
        let mut kw_prefix = self
            .sections
            .iter()
            .filter(|one| one.keywords.iter().any(|kw| kw.starts_with(&asked)));
        let first = kw_prefix.next()?;
        kw_prefix.next().is_none().then_some(first)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whole {
    Main,
    All,
}

pub(crate) fn skill(words: &[String], whole: Whole) -> Result<String, String> {
    let named = words
        .first()
        .and_then(|first| Topic::from_str(first, true).ok());
    let (topic, keys) = match named {
        Some(topic) => (topic, words.get(1..).unwrap_or_default()),
        None => (Topic::Guide, words),
    };
    let name = topic.name();
    let page = Page::of(topic).ok_or_else(|| topic.missing())?;
    if keys.is_empty() || keys.iter().any(|one| one == ALL) {
        let whole = if keys.is_empty() { whole } else { Whole::All };
        return Ok(page.shown(&name, whole));
    }
    let mut out = String::new();
    for asked in keys {
        if let Some(one) = page.find(asked) {
            out.push_str(one.body);
        } else if let Some((other, one)) = elsewhere(asked) {
            out.push_str("(from `arc --skill ");
            out.push_str(&other);
            out.push_str("`)\n");
            out.push_str(one.body);
        } else {
            let pages: Vec<String> = Topic::value_variants()
                .iter()
                .map(|one| one.name())
                .collect();
            let place = if named.is_some() {
                format!("no section `{asked}` in `arc --skill {name}`")
            } else {
                format!("no page or section `{asked}`")
            };
            return Err(format!(
                "{place}.\n{}Pages: {}\n",
                page.index(&name),
                pages.join(", ")
            ));
        }
    }
    Ok(out)
}

fn elsewhere(asked: &str) -> Option<(String, Section<'static>)> {
    let asked = asked.to_lowercase();
    Topic::value_variants().iter().find_map(|topic| {
        let page = Page::of(*topic)?;
        let found = page.find(&asked)?;
        Some((
            topic.name(),
            Section {
                key: found.key.clone(),
                title: found.title,
                body: found.body,
                keywords: found.keywords.clone(),
            },
        ))
    })
}

pub(crate) fn section(words: &str) -> Option<&'static str> {
    let words = words.trim().to_lowercase();
    Topic::value_variants().iter().find_map(|topic| {
        let page = Page::of(*topic)?;
        let found = page
            .sections
            .iter()
            .find(|one| one.title.to_lowercase() == words)?;
        Some(found.body)
    })
}

#[cfg(test)]
#[path = "guide.test.rs"]
mod tests;
