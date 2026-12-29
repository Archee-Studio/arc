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

#[cfg(test)]
mod tests {
    use super::text;

    #[test]
    fn shelves_are_found_by_path() {
        assert!(text("std/mcad/shape.arcl").is_some());
        assert!(text("std/core/ports.arcl").is_some());
        assert!(text("std/mcad/bearings/bearing.arcl").is_some());
        assert!(text("std/norms/iso/iso.arcl").is_some());
        assert!(text("std/mcad/nothing.arcl").is_none());
    }
}
