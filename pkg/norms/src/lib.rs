mod crosswalk;

pub use crosswalk::{
    CrosswalkEntry, NormDomain, NormTopic, StandardRef, all_entries, equivalents, find_by_code,
    resolve, resolve_source, topics_in_domain, translate_code,
};

const SHELF: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/shelf.rs"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NormPack {
    Iso,
    Tcvn,
    Asme,
    Iec,
    Ipc,
}

pub const FIRST_CLASS_PACKS: [NormPack; 5] = [
    NormPack::Iso,
    NormPack::Tcvn,
    NormPack::Asme,
    NormPack::Iec,
    NormPack::Ipc,
];

impl NormPack {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Tcvn => "TCVN",
            Self::Asme => "ASME",
            Self::Iec => "IEC",
            Self::Ipc => "IPC",
        }
    }

    #[must_use]
    pub const fn dir(&self) -> &'static str {
        match self {
            Self::Iso => "pkg/norms/iso",
            Self::Tcvn => "pkg/norms/tcvn",
            Self::Asme => "pkg/norms/asme",
            Self::Iec => "pkg/norms/iec",
            Self::Ipc => "pkg/norms/ipc",
        }
    }

    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        let trimmed = code.trim();
        FIRST_CLASS_PACKS
            .into_iter()
            .find(|pack| pack.code().eq_ignore_ascii_case(trimmed))
    }
}

#[must_use]
pub fn text(path: &str) -> Option<&'static str> {
    let at = SHELF.binary_search_by(|(name, _)| (*name).cmp(path)).ok()?;
    SHELF.get(at).map(|(_, text)| *text)
}

#[must_use]
pub fn all() -> &'static [(&'static str, &'static str)] {
    SHELF
}

pub fn files_for(pack: NormPack) -> impl Iterator<Item = (&'static str, &'static str)> {
    let dir = pack.dir();
    SHELF.iter().copied().filter(move |(path, _)| {
        path.strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
    })
}

#[cfg(test)]
mod tests {
    use super::{FIRST_CLASS_PACKS, NormPack, all, files_for, text};

    #[test]
    fn first_class_packs_are_present_and_total_fifty_files() {
        assert_eq!(all().len(), 50);
        let mut counted = 0usize;
        for pack in FIRST_CLASS_PACKS {
            let count = files_for(pack).count();
            assert!(count > 0);
            counted += count;
            assert_eq!(NormPack::parse(pack.code()), Some(pack));
            assert_eq!(NormPack::parse(&pack.code().to_lowercase()), Some(pack));
        }
        assert_eq!(counted, 50);
        assert_eq!(NormPack::parse("UNKNOWN"), None);
    }

    #[test]
    fn norm_files_resolve_by_path() {
        assert!(text("pkg/norms/iso/iso.arcl").is_some());
        assert!(text("pkg/norms/tcvn/tcvn.arcl").is_some());
        assert!(text("pkg/norms/asme/asme.arcl").is_some());
        assert!(text("pkg/norms/iec/enclosure_ip.arcl").is_some());
        assert!(text("pkg/norms/ipc/ipc.arcl").is_some());
        assert!(text("pkg/norms/iso/missing.arcl").is_none());
    }
}
