use crate::write::outfile::coded;

pub(crate) fn measured(label: &str, value: f64) -> String {
    let value = format!("{value:.2}");
    let value = value.trim_end_matches('0').trim_end_matches('.');
    let sign = label.find('\u{2300}').map(|at| at + '\u{2300}'.len_utf8());
    let from = sign
        .or_else(|| label.find("x ").map(|at| at + 2))
        .or_else(|| label.starts_with(['R', '(']).then_some(1))
        .unwrap_or(0);
    let (before, after) = label.split_at(from);
    let rest = after
        .strip_prefix(value)
        .or_else(|| after.strip_prefix(value.replace('.', ",").as_str()))
        .filter(|rest| !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ','));
    coded(&rest.map_or_else(|| label.to_owned(), |rest| format!("{before}<>{rest}")))
}
