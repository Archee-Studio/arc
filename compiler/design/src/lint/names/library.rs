use std::collections::HashSet;
use std::sync::OnceLock;

use crate::share::share;

fn std_parts() -> &'static HashSet<&'static str> {
    static NAMES: OnceLock<HashSet<&'static str>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let files = share().parts.iter().filter(|(file, _)| {
            std::path::Path::new(file)
                .extension()
                .is_some_and(|end| end == "arcl")
        });
        files
            .flat_map(|(_, text)| text.lines())
            .filter_map(|line| {
                let line = line.strip_prefix("export ").unwrap_or(line);
                let rest = line.strip_prefix("part ")?;
                let end = rest.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))?;
                rest.get(..end)
            })
            .collect()
    })
}

pub(super) fn in_std(name: &str) -> bool {
    std_parts().contains(name)
}
