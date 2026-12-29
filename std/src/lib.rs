mod crosswalk;
pub mod materials;
pub mod norms;

const SHELF: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/shelf.rs"));

#[must_use]
pub fn text(path: &str) -> Option<&'static str> {
    if let Ok(at) = SHELF.binary_search_by(|(name, _)| (*name).cmp(path)) {
        return SHELF.get(at).map(|(_, text)| *text);
    }
    norms::text(path)
}

pub fn paths() -> impl Iterator<Item = &'static str> {
    SHELF.iter().chain(norms::SHELF).map(|(path, _)| *path)
}

#[must_use]
pub fn home(name: &str) -> Option<String> {
    let declares = |line: &str| {
        ["part", "fn", "enum", "trait", "layer", "type"].iter().any(|kind| {
            line.strip_prefix("pub ")
                .and_then(|rest| rest.strip_prefix(kind)?.strip_prefix(' ')?.strip_prefix(name))
                .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
        })
    };
    let shelves = SHELF.iter().chain(norms::SHELF);
    let found = shelves.filter(|(_, text)| text.lines().any(declares)).map(|(path, _)| *path);
    let path = found.min_by_key(|path| (path.starts_with("std/norms"), path.len()))?;
    Some(path.trim_end_matches(".arcl").replace('/', "."))
}

#[cfg(test)]
mod tests {
    use super::{home, text};

    #[test]
    fn a_name_is_found_in_the_file_that_declares_it() {
        assert_eq!(home("cylinder").as_deref(), Some("std.mcad.shape"));
        assert_eq!(home("Paper").as_deref(), Some("std.paper"));
        assert_eq!(home("Table").as_deref(), Some("std.paper"));
        assert_eq!(home("cylinde"), None);
    }

    #[test]
    fn shelves_are_found_by_path() {
        assert!(text("std/mcad/shape.arcl").is_some());
        assert!(text("std/core/ports.arcl").is_some());
        assert!(text("std/mcad/bearings/bearing.arcl").is_some());
        assert!(text("std/norms/iso/iso.arcl").is_some());
        assert!(text("std/mcad/nothing.arcl").is_none());
    }
}
