#[cfg(not(target_arch = "wasm32"))]
use std::env;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

mod built {
    include!(concat!(env!("OUT_DIR"), "/share.rs"));
}

pub(crate) const SHARE_VAR: &str = "ARC_SHARE";
pub(crate) const STD_VAR: &str = "ARC_STD";
const SIGNS: &str = "signs.txt";
#[cfg(not(target_arch = "wasm32"))]
const SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Embedded,
    Folder(PathBuf),
    Missing(Vec<PathBuf>),
}

#[derive(Debug)]
pub struct Share {
    pub std: Origin,
    pub docs: Origin,
    pub parts: Vec<(&'static str, &'static str)>,
    pub rules: Vec<(&'static str, &'static str)>,
    pub words: Vec<(&'static str, &'static str)>,
    pub tables: Vec<(&'static str, &'static str)>,
    pub signs: &'static str,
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
    pub fn read(std: Origin, docs: Origin) -> Self {
        let mut share = Self {
            parts: Vec::new(),
            rules: Vec::new(),
            words: Vec::new(),
            tables: Vec::new(),
            signs: "",
            pages: Vec::new(),
            std,
            docs,
        };
        for (name, text) in files(&share.std, "std") {
            if name == SIGNS {
                share.signs = text;
            } else if name.ends_with(".arcl") {
                share.parts.push((name, text));
            } else if name.ends_with(".arql") {
                share.rules.push((name, text));
            } else if name.ends_with(".txt") {
                share.words.push((name, text));
            } else if name.ends_with(".tsv") {
                share.tables.push((name, text));
            }
        }
        share.pages = files(&share.docs, "docs");
        share.pages.retain(|(name, _)| name.ends_with(".md"));
        share
    }
}

fn files(origin: &Origin, folder: &str) -> Vec<(&'static str, &'static str)> {
    match origin {
        Origin::Embedded => built::FILES
            .iter()
            .filter_map(|(path, text)| {
                let name = path.strip_prefix(folder)?.strip_prefix('/')?;
                Some((name, *text))
            })
            .collect(),
        #[cfg(not(target_arch = "wasm32"))]
        Origin::Folder(dir) => listed(dir),
        #[cfg(target_arch = "wasm32")]
        Origin::Folder(_) => Vec::new(),
        Origin::Missing(_) => Vec::new(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn listed(dir: &Path) -> Vec<(&'static str, &'static str)> {
    let folders = [
        ("", ""),
        ("parts", ""),
        ("robots", ""),
        ("rules", ""),
        ("standards", "tables/"),
        ("tables", "tables/"),
    ];
    folders
        .iter()
        .flat_map(|(folder, lead)| {
            let mut found = listed_in(&dir.join(folder), lead);
            found.sort_unstable();
            found
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn listed_in(dir: &Path, lead: &str) -> Vec<(&'static str, &'static str)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let text = fs::read_to_string(entry.path()).ok()?;
            Some((leak(format!("{lead}{name}")), leak(text)))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

#[cfg(not(target_arch = "wasm32"))]
fn origin(set: Option<PathBuf>, folder: &str) -> Origin {
    let set = match set {
        Some(dir) if dir.is_dir() => return Origin::Folder(dir),
        other => other,
    };
    if built::EMBEDDED {
        return Origin::Embedded;
    }
    let beside = env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("share/arc")));
    let found = beside
        .into_iter()
        .map(|root| root.join(folder))
        .chain([PathBuf::from(SOURCE).join(if folder == "docs" {
            "docs/guide"
        } else {
            folder
        })]);
    let mut tried: Vec<PathBuf> = set.into_iter().chain(found).collect();
    match tried.iter().position(|dir| dir.is_dir()) {
        Some(at) => Origin::Folder(tried.swap_remove(at)),
        None => Origin::Missing(tried),
    }
}

#[must_use]
pub fn share() -> &'static Share {
    static SHARE: OnceLock<Share> = OnceLock::new();
    SHARE.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let root = env::var_os(SHARE_VAR).map(PathBuf::from);
            let std = env::var_os(STD_VAR)
                .map(PathBuf::from)
                .or_else(|| Some(root.as_ref()?.join("std")));
            let docs = root.map(|root| root.join("docs"));
            Share::read(origin(std, "std"), origin(docs, "docs"))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Share::read(Origin::Embedded, Origin::Embedded)
        }
    })
}

impl Origin {
    #[must_use]
    pub fn missing(&self) -> String {
        match self {
            Self::Missing(tried) => {
                let tried: Vec<String> =
                    tried.iter().map(|one| one.display().to_string()).collect();
                format!(
                    "arc found no share folder (looked in {}); set {SHARE_VAR} to a folder that holds std/ and docs/",
                    tried.join(", ")
                )
            }
            Self::Folder(dir) => format!("{} holds no such file", dir.display()),
            Self::Embedded => "this arc build carries no such file".to_owned(),
        }
    }
}

#[cfg(test)]
#[path = "share.test.rs"]
mod tests;
