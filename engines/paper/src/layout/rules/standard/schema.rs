use std::fmt;

use crate::layout::rules::standard::infer::StandardId;
use crate::lower::text::damerau_levenshtein;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StandardSpec {
    pub(crate) name: &'static str,
    pub(crate) id: StandardId,
    pub(crate) aliases: &'static [&'static str],
}

pub(crate) const STANDARDS: [StandardSpec; 12] = [
    StandardSpec { name: "ISO", id: StandardId::Iso, aliases: &[] },
    StandardSpec { name: "DIN", id: StandardId::Din, aliases: &[] },
    StandardSpec { name: "TCVN", id: StandardId::Tcvn, aliases: &[] },
    StandardSpec { name: "GOST", id: StandardId::Gost, aliases: &[] },
    StandardSpec { name: "ASME", id: StandardId::Asme, aliases: &[] },
    StandardSpec { name: "JIS", id: StandardId::Jis, aliases: &[] },
    StandardSpec { name: "GB", id: StandardId::Gb, aliases: &["GB/T"] },
    StandardSpec { name: "BS", id: StandardId::Bs, aliases: &[] },
    StandardSpec { name: "KS", id: StandardId::Ks, aliases: &[] },
    StandardSpec { name: "IS", id: StandardId::Is, aliases: &[] },
    StandardSpec { name: "NF", id: StandardId::Nf, aliases: &[] },
    StandardSpec { name: "ANSI", id: StandardId::Asme, aliases: &[] },
];

#[must_use]
pub(crate) fn lookup_spec(name: &str) -> Option<&'static StandardSpec> {
    let trimmed = name.trim();
    STANDARDS.iter().find(|spec| {
        spec.name.eq_ignore_ascii_case(trimmed)
            || spec
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(trimmed))
    })
}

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

#[must_use]
pub(crate) fn suggest(input: &str) -> Option<&'static str> {
    let query = input.trim().to_ascii_uppercase();
    if query.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &'static str)> = None;
    for spec in &STANDARDS {
        let candidate = spec.name;
        let dist = damerau_levenshtein(&query, candidate);
        let max_len = query.len().max(candidate.len());
        let allowed = if max_len <= 2 { 1 } else { 2 };
        if dist <= allowed && best.is_none_or(|(prev, _)| dist < prev) {
            best = Some((dist, candidate));
        }
    }
    best.map(|(_, name)| name)
}

#[cfg(test)]
mod tests {
    use super::{lookup_spec, suggest};
    use crate::layout::rules::standard::infer::StandardId;

    #[test]
    fn canonical_table_parses_aliases_and_suggests_ansi() {
        assert_eq!(StandardId::parse("ANSI"), Some(StandardId::Asme));
        assert_eq!(StandardId::parse("gb/t"), Some(StandardId::Gb));
        assert_eq!(lookup_spec("GB/T").map(|s| s.name), Some("GB"));
        assert_eq!(lookup_spec("ansi").map(|s| s.name), Some("ANSI"));
        assert_eq!(suggest("ANSA"), Some("ANSI"));
        assert_eq!("ANSA".parse::<StandardId>().err().and_then(|e| e.suggestion), Some("ANSI"));
    }
}
