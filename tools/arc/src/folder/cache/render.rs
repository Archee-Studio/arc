use std::fs;
use std::path::PathBuf;

use arc_design::{Design, Node, Value};
use arc_solid::Body;
use arc_syntax::store::{read, write};
use serde::{Deserialize, Serialize};

use super::CAP;
use super::END;
use super::build;
use super::field;
use super::place_in;
use super::touch;
use super::trim_dir;
use crate::verify::domain::{digests, is_pure_cad_key};

#[derive(Serialize)]
pub(crate) struct Kept<'a> {
    pub(crate) key: &'a str,
    pub(crate) bytes: &'a [u8],
    pub(crate) about: &'a str,
    pub(crate) notes: &'a [String],
    pub(crate) lost_a_size: bool,
}

#[derive(Deserialize)]
pub(crate) struct Entry {
    key: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) about: String,
    pub(crate) notes: Vec<String>,
    pub(crate) lost_a_size: bool,
}

pub(crate) struct Shelf {
    dir: PathBuf,
    cap: u64,
}

impl Shelf {
    pub(crate) fn at(dir: PathBuf, cap: u64) -> Self {
        Self { dir, cap }
    }

    pub(crate) fn open() -> Option<Self> {
        let dir = place_in(std::env::var_os("ARC_CACHE").map(PathBuf::from), "render")?;
        Some(Self::at(dir, CAP))
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.{END}"))
    }

    pub(crate) fn get(&self, key: &str) -> Option<Entry> {
        let path = self.path(key);
        let raw = fs::read(&path).ok()?;
        let entry: Entry = match read(&raw) {
            Ok(entry) => entry,
            Err(_) => {
                let _gone = fs::remove_file(&path);
                return None;
            }
        };
        if entry.key != key {
            let _gone = fs::remove_file(&path);
            return None;
        }
        touch(&path);
        Some(entry)
    }

    pub(crate) fn put(&self, kept: &Kept<'_>) {
        let Ok(raw) = write(kept) else { return };
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        if arc_syntax::keep(self.path(kept.key), &raw).is_ok() {
            trim_dir(&self.dir, END, self.cap);
        }
    }
}

pub(crate) fn open() -> Option<Shelf> {
    Shelf::open()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Solid,
    Sheet,
}

fn bare(node: &mut Node, scope: Scope) {
    node.facts.retain(|fact| fact.name != "dossier");
    for fact in &mut node.facts {
        fact.file.clear();
        fact.line = 0;
        fact.spot = None;
    }
    if scope == Scope::Solid {
        node.facts.retain_mut(|fact| match &mut fact.value {
            Value::Record(fields) if fact.name == "cad" => {
                fields.retain(|(name, _)| !is_pure_cad_key(name));
                !fields.is_empty()
            }
            _ => true,
        });
    }
    for child in &mut node.nodes {
        bare(child, scope);
    }
}

fn own(design: &Design, bodies: &[Body], scope: Scope) -> Option<Vec<u8>> {
    let mut root = design.root.clone();
    bare(&mut root, scope);
    let inside = |path: &str| {
        path.strip_prefix(root.path.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
    };
    let overlaps: Vec<&(String, String)> = design
        .overlaps
        .iter()
        .filter(|(mover, _)| inside(mover))
        .collect();
    write(&(&design.arc, &root, overlaps, bodies)).ok()
}

fn hash_library(hash: &mut blake3::Hasher, design: &Design) {
    let Ok(library) = crate::folder::find::library(&design.file) else {
        hash.update(&[0]);
        return;
    };
    hash.update(&[1]);
    hash.update(&digests(&library).cad2d);
}

pub(crate) fn sheet_base(design: &Design, bodies: &[Body], source: Option<&str>) -> Option<String> {
    let may_move = !design.root.path.contains('.') && design.root.facts.iter().any(|f| f.input);
    let mut hash = blake3::Hasher::new();
    field(&mut hash, build()?.as_bytes());
    field(&mut hash, b"sheet");
    field(&mut hash, &own(design, bodies, Scope::Sheet)?);
    hash.update(&[u8::from(may_move)]);
    if may_move {
        hash_library(&mut hash, design);
    }
    match source {
        Some(tag) => {
            hash.update(&[1]);
            field(&mut hash, tag.as_bytes());
        }
        None => {
            hash.update(&[0]);
        }
    }
    Some(hash.finalize().to_hex().to_string())
}

pub(crate) fn solid_base(design: &Design, bodies: &[Body]) -> Option<String> {
    let mut hash = blake3::Hasher::new();
    field(&mut hash, build()?.as_bytes());
    field(&mut hash, b"solid");
    field(&mut hash, &own(design, bodies, Scope::Solid)?);
    Some(hash.finalize().to_hex().to_string())
}

pub(crate) fn entry_key(kind: &str, base: &str, ending: &str) -> String {
    let mut hash = blake3::Hasher::new();
    field(&mut hash, kind.as_bytes());
    field(&mut hash, base.as_bytes());
    field(&mut hash, ending.as_bytes());
    hash.finalize().to_hex().to_string()
}

#[cfg(test)]
#[path = "render.test.rs"]
mod tests;
