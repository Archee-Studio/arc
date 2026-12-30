const FAR: usize = 3;

fn distance(a: &str, b: &str) -> usize {
    let (left, right): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows: Vec<Vec<usize>> = vec![(0..=right.len()).collect()];
    let at = |rows: &[Vec<usize>], i: usize, j: usize| {
        rows.get(i).and_then(|row| row.get(j)).copied().unwrap_or(usize::MAX)
    };
    for (i, one) in left.iter().enumerate() {
        let mut row = vec![i.saturating_add(1)];
        for (j, other) in right.iter().enumerate() {
            let above = at(&rows, i, j.saturating_add(1)).saturating_add(1);
            let beside = row.last().copied().unwrap_or(usize::MAX).saturating_add(1);
            let mut best = at(&rows, i, j).saturating_add(usize::from(one != other)).min(above).min(beside);
            if let (Some(up), Some(back)) = (i.checked_sub(1), j.checked_sub(1))
                && left.get(up) == Some(other)
                && right.get(back) == Some(one)
            {
                best = best.min(at(&rows, up, back).saturating_add(1));
            }
            row.push(best);
        }
        rows.push(row);
    }
    at(&rows, left.len(), right.len())
}

fn apart(word: &str, name: &str) -> Option<usize> {
    let (low, known) = (word.to_ascii_lowercase(), name.to_ascii_lowercase());
    if low == known {
        return Some(0);
    }
    let begins = low.len() > 1 && known.starts_with(&low);
    let short = known.len() == 1 && low.starts_with(&known);
    let limit = word.chars().count().div_ceil(3).clamp(1, FAR);
    let letters = |text: &str| {
        let mut all: Vec<char> = text.chars().collect();
        all.sort_unstable();
        all
    };
    let far = if letters(&low) == letters(&known) { 1 } else { distance(&low, &known) };
    if far <= limit {
        Some(far)
    } else if begins || short {
        Some(FAR.saturating_add(1))
    } else {
        None
    }
}

#[must_use]
pub fn nearest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    known
        .into_iter()
        .filter_map(|name| Some((apart(word, name)?, name)))
        .min()
        .map(|(_, name)| name)
}

pub(crate) fn listed<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let quoted: Vec<String> = names.into_iter().map(|name| format!("`{name}`")).collect();
    quoted.join(", ")
}

pub(crate) fn meant<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> String {
    nearest(word, known).map_or_else(String::new, |near| format!("; did you mean `{near}`?"))
}

#[cfg(test)]
mod tests {
    use super::nearest;

    #[test]
    fn a_near_name_is_found_by_spelling_by_its_start_and_by_its_letter() {
        let known = ["d", "length", "start_chamfer"];
        assert_eq!(nearest("lenght", known), Some("length"));
        assert_eq!(nearest("form", ["from", "r"]), Some("from"));
        assert_eq!(nearest("len", known), Some("length"));
        assert_eq!(nearest("diameter", known), Some("d"));
        assert_eq!(nearest("colour", known), None);
    }
}
