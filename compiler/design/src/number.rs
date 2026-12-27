use crate::{Node, Value};

fn text(title: Option<&Value>) -> Option<&str> {
    let number = title?.field("number")?.text()?.trim();
    (!number.is_empty()).then_some(number)
}

fn listed<'d>(root: &'d Node, path: &str) -> Option<&'d str> {
    let Some(Value::List(rows)) = root.hint("cad", "sheets") else {
        return None;
    };
    let named = |row: &&Value| row.field("of").and_then(Value::text) == Some(path);
    text(rows.iter().find(named)?.field("title"))
}

fn counted(whole: &str, item: usize) -> String {
    let head = whole.trim_end_matches(|c: char| c.is_ascii_digit());
    let tail = whole.get(head.len()..).unwrap_or("");
    if !tail.is_empty() && tail.bytes().all(|digit| digit == b'0') {
        return format!("{head}{item:0width$}", width = tail.len());
    }
    let mark = whole.chars().rev().find(|c| !c.is_alphanumeric());
    let mark = match mark {
        Some(mark) if mark.is_whitespace() => '.',
        Some(mark) => mark,
        None => '-',
    };
    format!("{whole}{mark}{item:02}")
}

#[must_use]
pub fn sheet_number(root: &Node, path: &str, item: usize) -> Option<String> {
    let whole = text(root.hint("cad", "title"));
    if item == 0 {
        return whole.map(str::to_owned);
    }
    let own = root
        .find(path)
        .and_then(|node| text(node.hint("cad", "title")));
    item_number(whole, listed(root, path).or(own), Some(item))
}

#[must_use]
pub fn item_number(whole: Option<&str>, own: Option<&str>, item: Option<usize>) -> Option<String> {
    let count = |own: &str| own.bytes().all(|digit| digit.is_ascii_digit());
    let made = whole.zip(item).map(|(whole, item)| counted(whole, item));
    match own {
        Some(own) if made.is_none() || !count(own) => Some(own.to_owned()),
        _ => made,
    }
}

#[cfg(test)]
#[path = "number.test.rs"]
mod tests;
