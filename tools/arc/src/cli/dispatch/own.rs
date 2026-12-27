use crate::show::read::filter_source;

pub(super) fn source(
    file: &str,
    lines: Option<&str>,
    like: &[String],
) -> Option<Result<(String, bool), String>> {
    let named = file.ends_with(".arcl") || file.ends_with(".arql");
    if !named || !std::path::Path::new(file).is_file() {
        return None;
    }
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(err) => return Some(Err(format!("{file} cannot be read: {err}\n"))),
    };
    Some(filter_source(&text, 1, lines, like).map(|shown| (shown, true)))
}
