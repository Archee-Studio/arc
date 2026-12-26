const SHELF: [&str; 11] = [
    include_str!("../../terms/shape.md"),
    include_str!("../../terms/join.md"),
    include_str!("../../terms/motion.md"),
    include_str!("../../terms/exact.md"),
    include_str!("../../terms/strength.md"),
    include_str!("../../terms/make.md"),
    include_str!("../../terms/drawing.md"),
    include_str!("../../terms/job.md"),
    include_str!("../../terms/edit.md"),
    include_str!("../../terms/mark.md"),
    include_str!("../../terms/box.md"),
];

const FILLER: &[&str] = &[
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "be",
    "but",
    "by",
    "can",
    "do",
    "does",
    "for",
    "from",
    "get",
    "gets",
    "goes",
    "how",
    "i",
    "in",
    "into",
    "is",
    "it",
    "its",
    "my",
    "not",
    "of",
    "on",
    "one",
    "or",
    "out",
    "part",
    "so",
    "some",
    "something",
    "that",
    "the",
    "thing",
    "this",
    "to",
    "too",
    "two",
    "up",
    "want",
    "we",
    "when",
    "where",
    "which",
    "with",
    "you",
];

const SHOWN: usize = 4;
const CLOSE: f64 = 0.4;
const SHORT: f64 = 0.6;

#[derive(Debug, Clone, Copy)]
pub struct Term {
    pub name: &'static str,
    pub local: &'static str,
    pub said: &'static str,
    pub means: &'static str,
    pub settle: &'static str,
    pub find: &'static str,
}

#[must_use]
pub fn terms() -> Vec<Term> {
    SHELF
        .iter()
        .flat_map(|text| text.lines())
        .filter_map(row)
        .collect()
}

fn row(line: &'static str) -> Option<Term> {
    let mut cells = line
        .strip_prefix('|')?
        .strip_suffix('|')?
        .split('|')
        .map(str::trim);
    let term = Term {
        name: cells.next()?,
        local: cells.next()?,
        said: cells.next()?,
        means: cells.next()?,
        settle: cells.next()?,
        find: cells.next()?,
    };
    (term.name != "Term" && !term.name.starts_with('-')).then_some(term)
}

fn stem(word: &str) -> &str {
    for end in ["ing", "ed", "es", "s", "e"] {
        if let Some(root) = word.strip_suffix(end)
            && root.chars().count() >= 3
        {
            let mut back = root.chars().rev();
            let last = back.next();
            if last == back.next()
                && let Some(single) = last.and_then(|letter| root.strip_suffix(letter))
                && single.chars().count() >= 3
            {
                return single;
            }
            return root;
        }
    }
    word
}

fn roots(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out: Vec<String> = lower
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty() && !FILLER.contains(word))
        .map(|word| stem(word).to_owned())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn weigh(all: &[Vec<String>], root: &str) -> f64 {
    let seen = all
        .iter()
        .filter(|said| said.iter().any(|word| word == root))
        .count();
    let total = f64::from(u32::try_from(all.len()).unwrap_or(u32::MAX));
    let seen = f64::from(u32::try_from(seen).unwrap_or(u32::MAX));
    ((total + 1.0) / (seen + 0.5)).ln()
}

pub(crate) fn called(words: &str) -> Option<Term> {
    let own = |term: &Term| term.name == words || term.said.split("; ").any(|said| said == words);
    terms().into_iter().find(own)
}

pub(crate) fn heard(words: &str) -> Vec<Term> {
    let asked = roots(words);
    let plain = words.trim().to_lowercase();
    let terms = terms();
    let texts: Vec<Vec<String>> = terms
        .iter()
        .map(|term| {
            roots(&format!(
                "{} {} {} {}",
                term.name, term.local, term.said, term.means
            ))
        })
        .collect();
    let whole: f64 = asked.iter().map(|root| weigh(&texts, root)).sum();
    if whole <= 0.0 {
        return Vec::new();
    }
    let least = if asked.len() > 3 { CLOSE } else { SHORT };
    let mut found: Vec<(f64, Term)> = terms
        .iter()
        .zip(&texts)
        .filter_map(|(term, text)| {
            if plain == term.name || plain == term.local.to_lowercase() {
                return Some((2.0, *term));
            }
            let hit: f64 = asked
                .iter()
                .filter(|root| text.contains(root))
                .map(|root| weigh(&texts, root))
                .sum();
            let share = hit / whole;
            (share >= least).then_some((share, *term))
        })
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found
        .into_iter()
        .take(SHOWN)
        .map(|(_, term)| term)
        .collect()
}
