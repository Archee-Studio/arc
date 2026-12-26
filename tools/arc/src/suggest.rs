mod enrich;

use std::collections::BTreeSet;

pub(crate) use enrich::enrich_reports;

pub(crate) const MAX_AVAILABLE: usize = 6;
const MIN_SUBSTR_LEN: usize = 3;
const MIN_PREFIX_LEN: usize = 3;
const MIN_TOKEN_LEN: usize = 3;

#[must_use]
pub(crate) fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let left: Vec<char> = a.chars().flat_map(char::to_lowercase).collect();
    let right: Vec<char> = b.chars().flat_map(char::to_lowercase).collect();
    let n = left.len();
    let m = right.len();
    if n == 0 {
        return m;
    }
    if m == 0 {
        return n;
    }
    let cols = m + 1;
    let mut table = vec![0_usize; (n + 1) * cols];
    for i in 0..=n {
        if let Some(cell) = table.get_mut(i * cols) {
            *cell = i;
        }
    }
    for j in 0..=m {
        if let Some(cell) = table.get_mut(j) {
            *cell = j;
        }
    }
    for i in 1..=n {
        for j in 1..=m {
            let ca = left.get(i - 1).copied();
            let cb = right.get(j - 1).copied();
            let cost = usize::from(ca != cb);
            let del = table
                .get((i - 1) * cols + j)
                .copied()
                .unwrap_or(usize::MAX / 2)
                + 1;
            let ins = table
                .get(i * cols + (j - 1))
                .copied()
                .unwrap_or(usize::MAX / 2)
                + 1;
            let sub = table
                .get((i - 1) * cols + (j - 1))
                .copied()
                .unwrap_or(usize::MAX / 2)
                + cost;
            let mut val = del.min(ins).min(sub);
            if i > 1 && j > 1 {
                let pa = left.get(i - 2).copied();
                let pb = right.get(j - 2).copied();
                if ca == pb && pa == cb {
                    let swap = table
                        .get((i - 2) * cols + (j - 2))
                        .copied()
                        .unwrap_or(usize::MAX / 2)
                        + 1;
                    val = val.min(swap);
                }
            }
            if let Some(cell) = table.get_mut(i * cols + j) {
                *cell = val;
            }
        }
    }
    table.get(n * cols + m).copied().unwrap_or(n.max(m))
}

fn max_edits(word: &str) -> usize {
    let len = word.chars().count();
    if len <= 3 { 1 } else { 2 }
}

fn common_prefix_len(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(ca, cb)| ca == cb)
        .count()
}

fn shared_token_chars(a: &str, b: &str) -> usize {
    let right: Vec<&str> = b
        .split(|c: char| !(c.is_ascii_alphanumeric()))
        .filter(|tok| tok.len() >= MIN_TOKEN_LEN)
        .collect();
    a.split(|c: char| !(c.is_ascii_alphanumeric()))
        .filter(|tok| tok.len() >= MIN_TOKEN_LEN && right.contains(tok))
        .map(str::len)
        .sum()
}

fn score_pair(needle: &str, needle_lower: &str, cand: &str) -> Option<(u8, usize)> {
    let cand_lower = cand.to_ascii_lowercase();
    if cand_lower == needle_lower || cand_lower.is_empty() {
        return None;
    }
    let limit = max_edits(needle);
    let dist = damerau_levenshtein(needle_lower, &cand_lower);
    if dist > 0 && dist <= limit {
        return Some((0, dist));
    }
    if needle_lower.len() >= MIN_SUBSTR_LEN
        && cand_lower.len() >= MIN_SUBSTR_LEN
        && (cand_lower.contains(needle_lower) || needle_lower.contains(&cand_lower))
    {
        return Some((1, cand_lower.len().abs_diff(needle_lower.len())));
    }
    let prefix = if needle_lower.len() >= 4 && cand_lower.len() >= 4 {
        common_prefix_len(needle_lower, &cand_lower)
    } else {
        0
    };
    let tokens = shared_token_chars(needle_lower, &cand_lower);
    let shared = prefix.max(tokens);
    if shared >= MIN_PREFIX_LEN {
        return Some((2, usize::MAX.saturating_sub(shared)));
    }
    None
}

fn unique<'a>(candidates: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for cand in candidates {
        let trimmed = cand.trim();
        if !trimmed.is_empty() && seen.insert(trimmed) {
            out.push(trimmed);
        }
    }
    out
}

pub(crate) fn rank<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Vec<&'a str> {
    let needle_trimmed = needle.trim();
    if needle_trimmed.is_empty() || limit == 0 {
        return Vec::new();
    }
    let needle_lower = needle_trimmed.to_ascii_lowercase();
    let mut scored: Vec<(u8, usize, &str)> = unique(candidates)
        .into_iter()
        .filter_map(|cand| {
            score_pair(needle_trimmed, &needle_lower, cand).map(|(t, s)| (t, s, cand))
        })
        .collect();
    scored.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
    scored
        .into_iter()
        .take(limit)
        .map(|(_, _, cand)| cand)
        .collect()
}

pub(crate) fn best<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    rank(needle, candidates, 1).into_iter().next()
}

pub(crate) fn available_list<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> (Vec<&'a str>, usize) {
    let all = unique(candidates);
    let total = all.len();
    let ranked = rank(needle, all.iter().copied(), MAX_AVAILABLE);
    let mut out: Vec<&str> = ranked;
    let mut rest: Vec<&str> = all.into_iter().filter(|cand| !out.contains(cand)).collect();
    rest.sort_unstable();
    for cand in rest {
        if out.len() >= MAX_AVAILABLE {
            break;
        }
        out.push(cand);
    }
    (out, total)
}

pub(crate) fn format_available(shown: &[&str], total: usize) -> String {
    if total > shown.len() {
        format!("{}, ... (+{} more)", shown.join(", "), total - shown.len())
    } else {
        shown.join(", ")
    }
}

pub(crate) fn format_fix<'a>(
    needle: &str,
    candidates: impl IntoIterator<Item = &'a str>,
    empty_msg: &str,
) -> String {
    let (shown, total) = available_list(needle, candidates);
    if total == 0 {
        return empty_msg.to_owned();
    }
    let avail = format_available(&shown, total);
    match best(needle, shown.iter().copied()) {
        Some(near) if total == 1 => format!("did you mean `{near}`?"),
        Some(near) => format!("did you mean `{near}`? (available: {avail})"),
        None => format!("available: {avail}"),
    }
}

#[cfg(test)]
#[path = "suggest.test.rs"]
mod tests;
