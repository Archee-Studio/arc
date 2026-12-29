use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

const LIMIT: usize = 3;

static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

const fn column(limit: usize, row: usize, col: usize) -> usize {
    limit + 1 + col - row
}

fn cost(above: usize, left: usize, diagonal: usize, a: char, b: char) -> usize {
    (above + 1)
        .min(left + 1)
        .min(diagonal + usize::from(a != b))
}

fn distance(mut word: &[char], name: &str, limit: usize) -> Option<usize> {
    let mut chars = name.chars().peekable();
    while let Some((head, tail)) = word.split_first() {
        if chars.next_if_eq(head).is_none() {
            break;
        }
        word = tail;
    }
    if word.is_empty() {
        let extra = chars.take(limit + 1).count();
        return (extra <= limit).then_some(extra);
    }
    let far = limit + 1;
    let mut row = [far; 2 * LIMIT + 3];
    let center = limit + 1;
    for j in 0..=limit.min(word.len()) {
        *row.get_mut(center + j)? = j;
    }
    let mut length = 0;
    for ch in chars {
        length += 1;
        if length > word.len() + limit {
            return None;
        }
        let mut next = [far; 2 * LIMIT + 3];
        let mut best = far;
        for j in length.saturating_sub(limit)..=word.len().min(length + limit) {
            let k = column(limit, length, j);
            let step = if j == 0 {
                length
            } else {
                cost(
                    *row.get(k + 1)?,
                    *next.get(k - 1)?,
                    *row.get(k)?,
                    *word.get(j - 1)?,
                    ch,
                )
            };
            *next.get_mut(k)? = step;
            best = best.min(step);
        }
        if best > limit {
            return None;
        }
        row = next;
    }
    if word.len().abs_diff(length) > limit {
        return None;
    }
    let total = *row.get(column(limit, length, word.len()))?;
    (total <= limit).then_some(total)
}

#[must_use]
pub(crate) fn edit_dist(a: &str, b: &str) -> usize {
    let mut prev: Vec<usize> = (0..=b.chars().count()).collect();
    let mut curr = vec![0_usize; prev.len()];
    for (i, ca) in a.chars().enumerate() {
        if let Some(first) = curr.first_mut() {
            *first = i + 1;
        }
        for (j, cb) in b.chars().enumerate() {
            let cost = usize::from(ca != cb);
            let del = prev.get(j + 1).copied().unwrap_or(0) + 1;
            let ins = curr.get(j).copied().unwrap_or(0) + 1;
            let sub = prev.get(j).copied().unwrap_or(0) + cost;
            if let Some(slot) = curr.get_mut(j + 1) {
                *slot = del.min(ins).min(sub);
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev.last().copied().unwrap_or(usize::MAX)
}

fn dp_cell(dp: &[Vec<usize>], i: usize, j: usize) -> usize {
    dp.get(i)
        .and_then(|row| row.get(j))
        .copied()
        .unwrap_or(usize::MAX)
}

#[must_use]
pub(crate) fn damerau_levenshtein(a: &str, b: &str) -> usize {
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
            let del = dp_cell(&dp, i - 1, j).saturating_add(1);
            let ins = dp_cell(&dp, i, j - 1).saturating_add(1);
            let sub = dp_cell(&dp, i - 1, j - 1).saturating_add(cost);
            let mut best = del.min(ins).min(sub);
            if i > 1
                && j > 1
                && left.get(i - 1) == right.get(j - 2)
                && left.get(i - 2) == right.get(j - 1)
            {
                best = best.min(dp_cell(&dp, i - 2, j - 2).saturating_add(1));
            }
            if let Some(cell) = dp.get_mut(i).and_then(|row| row.get_mut(j)) {
                *cell = best;
            }
        }
    }
    dp_cell(&dp, m, n)
}

#[must_use]
pub(crate) fn nearest_within<'a>(
    word: &str,
    known: impl IntoIterator<Item = &'a str>,
    limit: usize,
) -> Option<&'a str> {
    let limit = limit.clamp(1, LIMIT);
    let word: Vec<_> = word.chars().collect();
    known
        .into_iter()
        .filter_map(|name| distance(&word, name, limit).map(|dist| (dist, name)))
        .min()
        .map(|(_, name)| name)
}

#[must_use]
pub(crate) fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (word.len() / 3).clamp(1, LIMIT);
    nearest_within(word, known, limit)
}

#[must_use]
pub(crate) fn snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (index, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() && index > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

#[must_use]
pub(crate) fn intern(text: String) -> &'static str {
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = names.get(text.as_str()) {
        return found;
    }
    let kept: &'static str = Box::leak(text.into_boxed_str());
    let _ = names.insert(kept);
    kept
}
