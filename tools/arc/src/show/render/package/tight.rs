use arc_cad::{Item, Sheet};

const STACK: char = '\u{1f}';

fn plain(text: &str) -> String {
    let mut parts = text.split(STACK);
    let head = parts.next().unwrap_or_default().trim_end();
    match (parts.next(), parts.next()) {
        (Some(upper), Some(lower)) => format!("{head} ({}/{})", upper.trim(), lower.trim()),
        _ => head.to_owned(),
    }
}

fn leading(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || "+-.".contains(c)))
        .unwrap_or(text.len());
    text.get(..end)?.parse().ok()
}

fn band(text: &str) -> Option<f64> {
    let mut parts = text.split(STACK);
    parts.next()?;
    if let (Some(upper), Some(lower)) = (parts.next(), parts.next()) {
        return Some((leading(upper)? - leading(lower)?).abs());
    }
    let (_, after) = text.split_once('\u{b1}')?;
    Some(2.0 * leading(after)?.abs())
}

pub(super) fn tightest(sheet: &Sheet) -> Option<String> {
    let texts = sheet.items.iter().filter_map(|item| match item {
        Item::Dim(dim) => Some(dim.label.as_str()),
        Item::Words(words) => Some(words.text.as_str()),
        _ => None,
    });
    let bands = texts.filter_map(|text| Some((band(text).filter(|wide| *wide > 0.0)?, text)));
    let least = bands.min_by(|a, b| a.0.total_cmp(&b.0));
    least.map(|(_, text)| plain(text))
}
