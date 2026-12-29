use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StandardParseError {
    pub(crate) input: String,
    pub(crate) suggestion: Option<&'static str>,
}

impl fmt::Display for StandardParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.suggestion {
            Some(best) => write!(
                f,
                "unknown standard \"{}\"; did you mean \"{best}\"?",
                self.input
            ),
            None => write!(f, "unknown standard \"{}\"", self.input),
        }
    }
}

fn get_cell(dp: &[Vec<usize>], i: usize, j: usize) -> usize {
    dp.get(i)
        .and_then(|r| r.get(j))
        .copied()
        .unwrap_or(usize::MAX)
}

fn damerau_levenshtein(a: &str, b: &str) -> usize {
    let left: Vec<char> = a.chars().collect();
    let right: Vec<char> = b.chars().collect();
    let (m, n) = (left.len(), right.len());
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for (i, row) in dp.iter_mut().enumerate() {
        if let Some(cell) = row.first_mut() {
            *cell = i;
        }
    }
    if let Some(first) = dp.first_mut() {
        for (j, cell) in first.iter_mut().enumerate() {
            *cell = j;
        }
    }
    for i in 1..=m {
        for j in 1..=n {
            let cost = usize::from(left.get(i - 1) != right.get(j - 1));
            let del = get_cell(&dp, i - 1, j).saturating_add(1);
            let ins = get_cell(&dp, i, j - 1).saturating_add(1);
            let sub = get_cell(&dp, i - 1, j - 1).saturating_add(cost);
            let mut best = del.min(ins).min(sub);
            if i > 1
                && j > 1
                && left.get(i - 1) == right.get(j - 2)
                && left.get(i - 2) == right.get(j - 1)
            {
                best = best.min(get_cell(&dp, i - 2, j - 2).saturating_add(1));
            }
            if let Some(cell) = dp.get_mut(i).and_then(|r| r.get_mut(j)) {
                *cell = best;
            }
        }
    }
    get_cell(&dp, m, n)
}

fn closest_match(input: &str, candidates: &[&'static str]) -> Option<&'static str> {
    let query = input.trim().to_ascii_uppercase();
    if query.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &'static str)> = None;
    for &candidate in candidates {
        let dist = damerau_levenshtein(&query, candidate);
        let max_len = query.len().max(candidate.len());
        let allowed = if max_len <= 2 { 1 } else { 2 };
        if dist <= allowed && best.is_none_or(|(prev, _)| dist < prev) {
            best = Some((dist, candidate));
        }
    }
    best.map(|(_, name)| name)
}

#[must_use]
pub(crate) fn suggest_standard(input: &str) -> Option<&'static str> {
    const CODES: [&str; 11] = [
        "ISO", "DIN", "TCVN", "GOST", "ASME", "JIS", "GB", "BS", "KS", "IS", "NF",
    ];
    closest_match(input, &CODES)
}

#[must_use]
pub(crate) fn suggest_profile(input: &str) -> Option<&'static str> {
    const CODES: [&str; 12] = [
        "ISO", "DIN", "TCVN", "GOST", "ASME", "ANSI", "JIS", "GB", "BS", "KS", "IS", "NF",
    ];
    closest_match(input, &CODES)
}
