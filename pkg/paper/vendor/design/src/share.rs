use std::sync::OnceLock;

mod built {
    include!(concat!(env!("OUT_DIR"), "/share.rs"));
}

const SIGNS: &str = "signs.txt";
const MOVED: &str = "moved.txt";

#[derive(Debug)]
pub struct Share {
    pub parts: Vec<(&'static str, &'static str)>,
    pub rules: Vec<(&'static str, &'static str)>,
    pub words: Vec<(&'static str, &'static str)>,
    pub signs: &'static str,
    moves: &'static str,
    pages: Vec<(&'static str, &'static str)>,
}

impl Share {
    #[must_use]
    pub fn page(&self, name: &str) -> Option<&'static str> {
        self.pages
            .iter()
            .find(|(known, _)| known.strip_suffix(".md") == Some(name))
            .map(|(_, text)| *text)
    }

    #[must_use]
    pub fn renamed(&self, old: &str) -> Option<&'static str> {
        let mut rows = self.moves.lines().filter_map(|row| row.split_once(" = "));
        rows.find(|(known, _)| *known == old).map(|(_, new)| new)
    }

    #[must_use]
    pub fn moved(&self, path: &str) -> Option<String> {
        let asked = path.strip_prefix("std/")?;
        let bare = asked.strip_suffix(".arcl").unwrap_or(asked);
        let new = self.renamed(asked).or_else(|| {
            let rows = self.moves.lines().filter_map(|row| row.split_once(" = "));
            let mut rules = rows.filter(|(old, _)| old.strip_suffix(".arql") == Some(bare));
            rules.next().map(|(_, new)| new)
        })?;
        Some(format!("std/{}", new.strip_suffix(".arcl").unwrap_or(new)))
    }

    fn read() -> Self {
        let mut share = Self {
            parts: Vec::new(),
            rules: Vec::new(),
            words: Vec::new(),
            signs: "",
            moves: "",
            pages: Vec::new(),
        };
        for (name, text) in files("std") {
            if name == SIGNS {
                share.signs = text;
            } else if name == MOVED {
                share.moves = text;
            } else if name.ends_with(".arcl") {
                share.parts.push((name, text));
            } else if name.ends_with(".arql") {
                share.rules.push((name, text));
            } else if name.ends_with(".txt") {
                share.words.push((name, text));
            }
        }
        share.pages = files("docs");
        share.pages.retain(|(name, _)| name.ends_with(".md"));
        share
    }
}

fn files(folder: &str) -> Vec<(&'static str, &'static str)> {
    built::FILES
        .iter()
        .filter_map(|(path, text)| {
            let name = path.strip_prefix(folder)?.strip_prefix('/')?;
            Some((name, *text))
        })
        .collect()
}

#[must_use]
pub fn share() -> &'static Share {
    static SHARE: OnceLock<Share> = OnceLock::new();
    SHARE.get_or_init(Share::read)
}
