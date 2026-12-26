use std::sync::OnceLock;

use clap::ValueEnum as _;

use crate::help::guide::{Topic, key};
use crate::help::search::{Entry, Group, entries};

const SHOWN: usize = 10;
const SHORT: usize = 160;
const CUT: f64 = 0.45;
const FITS: f64 = 0.5;
const SMALL: &[&str] = &[
    "a", "an", "and", "are", "do", "for", "how", "i", "is", "it", "my", "of", "or", "the", "to",
    "what", "with", "mm", "deg",
];

#[derive(Clone)]
struct Term {
    raw: String,
    first: u8,
    stem_len: usize,
    bare_len: usize,
    shape: Option<String>,
    eq_end: bool,
}

impl Term {
    fn new(raw: String) -> Self {
        let first = raw.as_bytes().first().copied().unwrap_or(0);
        let stem_len = raw.trim_end_matches(|one: char| one.is_ascii_digit()).len();
        let bare_len = bare(&raw).len();
        let shape = sized(&raw).then(|| shape(&raw));
        let eq_end = raw.ends_with('=');
        Self {
            raw,
            first,
            stem_len,
            bare_len,
            shape,
            eq_end,
        }
    }

    fn bare_str(&self) -> &str {
        self.raw.get(..self.bare_len).unwrap_or(&self.raw)
    }

    fn stem_str(&self) -> &str {
        self.raw.get(..self.stem_len).unwrap_or(&self.raw)
    }
}

struct Line {
    name: Vec<Term>,
    form: Vec<Term>,
    text: Vec<Term>,
    raw_form: String,
    raw_cells: String,
    worth: f64,
    rule: bool,
    shelf: String,
    page: Option<(Topic, bool)>,
    shown: String,
}

pub(crate) struct Ranked {
    pub(crate) lines: Vec<String>,
    pub(crate) share: f64,
    pub(crate) unknown: Vec<String>,
    pub(crate) code: bool,
    pub(crate) exact: bool,
    pub(crate) guessed: Vec<String>,
}

fn words(text: &str) -> Vec<Term> {
    let owned;
    let lower = if text.is_ascii() && !text.bytes().any(|b| b.is_ascii_uppercase()) {
        text
    } else {
        owned = text.to_lowercase();
        owned.as_str()
    };
    let each = lower.split(|one: char| !(one.is_alphanumeric() || one == '_'));
    let mut out = Vec::new();
    for word in each.filter(|word| !word.is_empty()) {
        out.push(Term::new(word.to_owned()));
        if word.contains('_') {
            out.extend(word.split('_').map(|part| Term::new(part.to_owned())));
        }
    }
    out
}

fn sign_terms(text: &str) -> Vec<Term> {
    signs(text).into_iter().map(Term::new).collect()
}

fn signs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if text.is_ascii() {
        for next in text.as_bytes().windows(3) {
            let [a, b, c] = next else { continue };
            let inside = a.is_ascii_alphanumeric() && c.is_ascii_alphanumeric();
            if *b == b'.' && inside || *b == b',' && *c == b' ' || *c == b'{' {
                out.push(
                    if *c == b'{' {
                        "{"
                    } else if *b == b'.' {
                        "."
                    } else {
                        ","
                    }
                    .to_owned(),
                );
            }
        }
    } else {
        let letters: Vec<char> = text.chars().collect();
        for next in letters.windows(3) {
            let [a, b, c] = next else { continue };
            let inside = a.is_alphanumeric() && c.is_alphanumeric();
            if *b == '.' && inside || *b == ',' && *c == ' ' || *c == '{' {
                out.push(
                    if *c == '{' {
                        "{"
                    } else if *b == '.' {
                        "."
                    } else {
                        ","
                    }
                    .to_owned(),
                );
            }
        }
    }
    for (index, _) in text.match_indices('=') {
        let before = text.get(..index).unwrap_or("").trim_end();
        let word = before
            .rsplit(|one: char| !(one.is_alphanumeric() || one == '_'))
            .next();
        let word = word.filter(|word| !word.is_empty());
        out.extend(word.map(|word| format!("{}=", word.to_lowercase())));
    }
    out
}

fn shape(word: &str) -> String {
    let mut out = String::new();
    for one in word.chars() {
        if !one.is_ascii_digit() {
            out.push(one);
        } else if !out.ends_with('0') {
            out.push('0');
        }
    }
    out
}

fn sized(word: &str) -> bool {
    word.starts_with(|one: char| one.is_alphabetic())
        && word.ends_with(|one: char| one.is_ascii_digit())
}

fn bare(word: &str) -> &str {
    const CUT: [&str; 4] = ["ing", "ed", "es", "s"];
    CUT.iter()
        .find_map(|end| word.strip_suffix(end))
        .filter(|rest| rest.len() > 2)
        .unwrap_or(word)
}

fn like_term(asked: &Term, word: &Term) -> f64 {
    if asked.first != word.first {
        if asked.raw.len() > 4
            && word.raw.len() >= asked.raw.len()
            && !asked.eq_end
            && !word.eq_end
            && word.raw.contains(asked.raw.as_str())
        {
            return 0.5;
        }
        return 0.0;
    }
    if asked.raw == word.raw {
        return 1.0;
    }
    let (a, b) = (asked.stem_len, word.stem_len);
    if a > 2
        && a == b
        && a < asked.raw.len()
        && b < word.raw.len()
        && asked.stem_str() == word.stem_str()
    {
        return 0.8;
    }
    if asked.raw.len() < 3 || word.raw.len() < 3 || asked.eq_end || word.eq_end {
        return 0.0;
    }
    if let (Some(sa), Some(sb)) = (&asked.shape, &word.shape)
        && sa == sb
    {
        return 0.8;
    }
    if asked.bare_str() == word.bare_str() {
        0.9
    } else if word.raw.starts_with(asked.raw.as_str())
        || asked.raw.len() > 4 && word.raw.contains(asked.raw.as_str())
    {
        0.5
    } else {
        0.0
    }
}

fn best(asked: &Term, list: &[Term]) -> f64 {
    let mut hi = 0.0_f64;
    for word in list {
        let score = like_term(asked, word);
        if score > hi {
            hi = score;
            if hi >= 1.0 {
                return 1.0;
            }
        }
    }
    hi
}

fn fields(entry: &Entry) -> String {
    if entry.group != Group::Part {
        return entry.form.clone();
    }
    let inside = entry.form.split_once('{').map_or("", |(_, rest)| rest);
    let each = inside.split(", ").filter_map(|field| {
        let name = field.split([':', '=']).next()?.trim();
        let plain = name.chars().all(|one| one.is_alphanumeric() || one == '_');
        plain.then(|| name.to_owned())
    });
    each.collect::<Vec<_>>().join(" ")
}

fn short(note: &str) -> &str {
    if note.len() <= SHORT {
        return note;
    }
    note.split_once(". ").map_or(note, |(head, _)| head)
}

fn entry(entry: Entry) -> Line {
    let note = if entry.note.is_empty() {
        String::new()
    } else {
        format!("\n    {}", short(&entry.note))
    };
    let field = entry.name.rsplit('.').next().unwrap_or(&entry.name);
    let raw_form = fields(&entry);
    Line {
        name: words(field),
        form: words(&raw_form),
        text: words(&format!("{} {}", entry.note, entry.place)),
        raw_form,
        raw_cells: String::new(),
        page: None,
        rule: entry.group == Group::Rule,
        shelf: if entry.group == Group::Part {
            entry.place.rsplit('/').next().unwrap_or("").to_owned()
        } else {
            String::new()
        },
        worth: if entry.form.contains("...") { 0.8 } else { 1.0 },
        shown: format!("{}  [{}]{note}\n", entry.form, entry.place),
    }
}

fn page(topic: Topic, out: &mut Vec<Line>) {
    let name = topic.to_possible_value();
    let name = name.map_or_else(String::new, |value| value.get_name().to_owned());
    let mut head = String::new();
    let mut asked = String::new();
    let mut code = false;
    for line in topic.text().unwrap_or("").lines() {
        let line = line.trim();
        if line.starts_with("```") {
            code = !code;
            continue;
        }
        if let Some(title) = line.strip_prefix('#') {
            title.trim_start_matches('#').trim().clone_into(&mut head);
            asked = if line.starts_with("## ") {
                format!(" {}", key(&head))
            } else {
                String::new()
            };
            continue;
        }
        if line.len() < 12 || line.starts_with("| ---") || line.starts_with("part ") {
            continue;
        }
        let cells = line.trim_matches('|').trim();
        let shown = cells.replace(" | ", "  ");
        let first = cells.split(" | ").next().unwrap_or("");
        let first = if line.starts_with('|') || code {
            first
        } else {
            ""
        };
        out.push(Line {
            name: Vec::new(),
            form: words(first),
            text: words(&format!("{cells} {head}")),
            raw_form: if code {
                first.to_owned()
            } else {
                String::new()
            },
            raw_cells: cells.to_owned(),
            page: Some((topic, code)),
            rule: false,
            shelf: String::new(),
            worth: if matches!(topic, Topic::Job | Topic::Questions) {
                0.5
            } else {
                0.8
            },
            shown: format!("{shown}\n    arc --skill {name}{asked}\n"),
        });
    }
}

fn pairs(asked: &[Term], text: &[Term]) -> usize {
    let near = |pair: &[Term]| {
        let [a, b] = pair else { return false };
        text.windows(2).any(|next| {
            let [c, d] = next else { return false };
            like_term(a, c) > 0.8 && like_term(b, d) > 0.8
        })
    };
    asked.windows(2).filter(|pair| near(pair)).count()
}

fn count(number: usize) -> f64 {
    f64::from(u32::try_from(number).unwrap_or(u32::MAX))
}

fn build_corpus() -> Vec<Line> {
    let topics = Topic::value_variants();
    let (mut lines, doc_chunks) = crate::pool::join(
        || entries().into_iter().map(entry).collect::<Vec<Line>>(),
        || {
            crate::pool::map_lpt(
                topics,
                |topic| topic.text().map_or(1, str::len),
                |topic| {
                    let mut chunk = Vec::new();
                    page(*topic, &mut chunk);
                    chunk
                },
            )
        },
    );
    lines.extend(doc_chunks.into_iter().flatten());
    lines
}

fn corpus() -> &'static [Line] {
    static CORPUS: OnceLock<Vec<Line>> = OnceLock::new();
    if let Some(ready) = CORPUS.get() {
        return ready.as_slice();
    }
    drop(CORPUS.set(build_corpus()));
    CORPUS.get().map_or(&[], Vec::as_slice)
}

fn split_guesses(all: &mut Vec<String>, lines: &[&Line]) -> Vec<String> {
    let known = |word: &String| {
        let has = |line: &&Line| {
            line.name.iter().any(|t| t.raw == *word) || line.form.iter().any(|t| t.raw == *word)
        };
        lines.iter().any(has)
    };
    let (kept, guessed): (Vec<String>, Vec<String>) =
        (all.iter().cloned()).partition(|word| !word.contains('_') || known(word));
    if !guessed.is_empty() {
        let parts = guessed.iter().flat_map(|word| word.split('_'));
        let parts = parts.filter(|part| !part.is_empty() && !SMALL.contains(part));
        *all = kept.into_iter().chain(parts.map(str::to_owned)).collect();
    }
    guessed
}

fn build_signs() -> Vec<(Vec<Term>, Vec<Term>)> {
    corpus()
        .iter()
        .map(|line| {
            let f = if line.raw_form.is_empty() {
                Vec::new()
            } else {
                sign_terms(&line.raw_form)
            };
            let t = if line.raw_cells.is_empty() {
                Vec::new()
            } else {
                sign_terms(&line.raw_cells)
            };
            (f, t)
        })
        .collect()
}

fn corpus_signs() -> &'static [(Vec<Term>, Vec<Term>)] {
    static SIGNS: OnceLock<Vec<(Vec<Term>, Vec<Term>)>> = OnceLock::new();
    if let Some(ready) = SIGNS.get() {
        return ready.as_slice();
    }
    drop(SIGNS.set(build_signs()));
    SIGNS.get().map_or(&[], Vec::as_slice)
}

pub(crate) fn rank(text: &str) -> Ranked {
    let code = text.contains(['=', '{', '[', '*', '\\']) || text.contains(", ");
    let base = corpus();
    let code_extra = code.then(corpus_signs);
    let rows: Vec<(usize, &Line)> = base
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            code || !matches!(
                line.page,
                Some((
                    Topic::Calc | Topic::Draw | Topic::Build | Topic::Drive | Topic::Kit,
                    true
                ))
            )
        })
        .collect();
    let plain = text.replace("\\.", "a.a").replace(".*", "a ");
    let mut marks = if code { signs(&plain) } else { Vec::new() };
    marks.sort_unstable();
    marks.dedup();
    marks.retain(|mark| {
        rows.iter().any(|&(line_idx, line)| {
            line.form.iter().any(|term| term.raw == *mark)
                || code_extra
                    .and_then(|extra| extra.get(line_idx))
                    .is_some_and(|(fs, _)| fs.iter().any(|term| term.raw == *mark))
        })
    });
    let mut all: Vec<String> = text
        .split(|one: char| !(one.is_alphanumeric() || one == '_'))
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty() && !SMALL.contains(&word.as_str()))
        .collect();
    all.retain(|word| !marks.contains(&format!("{word}=")));
    let line_refs: Vec<&Line> = rows.iter().map(|(_, line)| *line).collect();
    let guessed = split_guesses(&mut all, &line_refs);
    let spoken_raw = all.clone();
    let spoken: Vec<Term> = spoken_raw.iter().cloned().map(Term::new).collect();
    all.extend(marks);
    let all_terms: Vec<Term> = all.iter().cloned().map(Term::new).collect();
    let total = count(rows.len());
    let n_terms = all_terms.len();
    let mut often_counts = vec![0_usize; n_terms];
    let mut line_hits: Vec<Vec<(usize, f64, f64, f64)>> = Vec::with_capacity(rows.len());
    for &(line_idx, line) in &rows {
        let extra = code_extra.and_then(|s| s.get(line_idx));
        let mut hits = Vec::new();
        for (idx, word) in all_terms.iter().enumerate() {
            let name = best(word, &line.name);
            let mut form = best(word, &line.form);
            let mut text = best(word, &line.text);
            if let Some((fs, ts)) = extra {
                form = form.max(best(word, fs));
                text = text.max(best(word, ts));
            }
            if name > 0.0 || form > 0.0 || text > 0.0 {
                if let Some(slot) = often_counts.get_mut(idx) {
                    *slot += 1;
                }
                hits.push((idx, name, form, text));
            }
        }
        line_hits.push(hits);
    }
    let number = |word: &str| word.chars().all(|one| one.is_ascii_digit());
    let mut unknown = Vec::new();
    let mut rares = vec![0.0_f64; n_terms];
    let mut whole = 0.0_f64;
    for (idx, word) in all_terms.iter().enumerate() {
        let often = count(often_counts.get(idx).copied().unwrap_or(0));
        if often == 0.0 && number(&word.raw) {
            continue;
        }
        if often == 0.0 {
            unknown.push(word.raw.clone());
        }
        let rare = ((total + 1.0) / (often + 1.0)).ln().max(0.1);
        let weight = if number(&word.raw) { rare * 0.4 } else { rare };
        if let Some(slot) = rares.get_mut(idx) {
            *slot = weight;
        }
        whole += weight;
    }
    let title = if code { 1.2 } else { 3.0 };
    let wants_rule = spoken_raw
        .iter()
        .any(|word| matches!(word.as_str(), "rule" | "rules" | "lint" | "arql" | "verify"));
    let mut found: Vec<(f64, f64, bool, &Line)> = Vec::new();
    for ((_, line), hits) in rows.into_iter().zip(line_hits) {
        if hits.is_empty() || whole <= 0.0 {
            continue;
        }
        let mut worth = if code {
            match line.page {
                Some((Topic::Guide, false)) => line.worth * 1.4,
                Some((Topic::Draw | Topic::Build | Topic::Drive | Topic::Kit, true)) => line.worth,
                Some((_, true)) => line.worth * 1.2,
                _ => line.worth,
            }
        } else {
            line.worth
        };
        if !wants_rule && line.rule {
            worth *= 0.2;
        }
        let (mut score, mut share) = (0.0, 0.0);
        for (idx, name, form, text) in hits {
            let rare = rares.get(idx).copied().unwrap_or(0.0);
            if rare <= 0.0 {
                continue;
            }
            score += rare * (title * name).max(1.6 * form).max(text);
            share += rare * name.max(form).max(text).min(1.0);
        }
        if score <= 0.0 {
            continue;
        }
        let share = share / whole;
        let run = pairs(&spoken, &line.form).max(pairs(&spoken, &line.text));
        let exact = all_terms.len() == line.name.len()
            && pairs(&line.name, &all_terms) + 1 == all_terms.len();
        let exact = exact && line.name.iter().all(|word| best(word, &all_terms) > 0.8);
        let long = count(line.form.len() + line.text.len()).ln() * 0.3;
        let score = score
            * share
            * worth
            * if spoken_raw.len() == 1 && spoken_raw.contains(&line.shelf) {
                1.3
            } else {
                1.0
            }
            * 0.5f64.mul_add(count(run), 1.0)
            * if exact { 2.0 } else { 1.0 }
            / (1.0 + long);
        let whole = all_terms.len() > 1 && run + 1 == all_terms.len();
        found.push((score, share, exact || whole, line));
    }
    let asked_name = text.to_lowercase();
    let behind = |one: &(f64, f64, bool, &Line)| {
        one.3.rule && one.3.name.first().is_none_or(|name| name.raw != asked_name)
    };
    let answered = found.iter().any(|one| !behind(one) && one.1 >= FITS);
    let tier = |one: &(f64, f64, bool, &Line)| answered && (behind(one) || one.1 < FITS);
    found.sort_by(|a, b| tier(a).cmp(&tier(b)).then(b.0.total_cmp(&a.0)));
    let top = found.first().map_or(0.0, |one| one.0);
    let share = found.first().map_or(0.0, |one| one.1);
    let share = if all.len() > 3 { share + 0.1 } else { share };
    let most = if share < FITS { 3 } else { SHOWN };
    let exact = found.first().is_some_and(|one| one.2);
    let full = |one: &(f64, f64, bool, &Line)| one.1 > 0.99 && one.3.page.is_none();
    let kept = found
        .into_iter()
        .filter(|one| one.0 >= top * CUT || full(one));
    Ranked {
        lines: kept
            .take(most)
            .map(|(.., line)| line.shown.clone())
            .collect(),
        share,
        unknown,
        code,
        exact,
        guessed,
    }
}

impl Ranked {
    pub(crate) fn fits(&self) -> bool {
        self.share >= FITS
    }
}

#[cfg(test)]
#[path = "rank.test.rs"]
mod tests;
