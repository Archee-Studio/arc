use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use arc_cad::{Note, Sheet};
use arc_design::Design;
use arc_solid::Body;
use arc_syntax::store::{read, write};
use serde::{Deserialize, Serialize};

use super::{CAP, END, build, field, place_in, touch, trim_dir};
use crate::folder::find;

const HELD: usize = 6;

pub(crate) type Laid = (Sheet, Vec<Note>);

static NEAR: Mutex<Vec<(String, Arc<Laid>)>> = Mutex::new(Vec::new());

fn key(design: &Design, bodies: &[Body]) -> Option<String> {
    let mut hash = blake3::Hasher::new();
    field(&mut hash, build()?.as_bytes());
    field(&mut hash, &write(&(design, bodies)).ok()?);
    if let Ok(library) = find::library(&design.file) {
        for file in &library.files {
            field(&mut hash, file.source.name.as_bytes());
            field(&mut hash, file.source.text.as_bytes());
        }
    }
    Some(hash.finalize().to_hex().to_string())
}

fn near(key: &str) -> Option<Arc<Laid>> {
    let held = NEAR.lock().unwrap_or_else(PoisonError::into_inner);
    held.iter()
        .find(|(known, _)| known == key)
        .map(|(_, laid)| Arc::clone(laid))
}

fn hold(key: String, laid: &Arc<Laid>) {
    let mut held = NEAR.lock().unwrap_or_else(PoisonError::into_inner);
    if held.iter().any(|(known, _)| *known == key) {
        return;
    }
    if held.len() >= HELD {
        held.remove(0);
    }
    held.push((key, Arc::clone(laid)));
}

#[derive(Serialize)]
struct Kept<'a> {
    key: &'a str,
    sheet: &'a Sheet,
    notes: Vec<&'a str>,
}

#[derive(Deserialize)]
struct Entry {
    key: String,
    sheet: Sheet,
    notes: Vec<String>,
}

fn shelf() -> Option<PathBuf> {
    place_in(std::env::var_os("ARC_CACHE").map(PathBuf::from), "laid")
}

fn kept(dir: &Path, key: &str) -> Option<Laid> {
    let path = dir.join(format!("{key}.{END}"));
    let raw = fs::read(&path).ok()?;
    let Some(entry) = read::<Entry>(&raw).ok().filter(|entry| entry.key == key) else {
        let _gone = fs::remove_file(&path);
        return None;
    };
    touch(&path);
    Some((entry.sheet, entry.notes.into_iter().map(Note).collect()))
}

fn put(dir: &Path, key: &str, (sheet, notes): &Laid) {
    let notes = notes.iter().map(|note| note.0.as_str()).collect();
    let Ok(raw) = write(&Kept { key, sheet, notes }) else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    if arc_syntax::keep(dir.join(format!("{key}.{END}")), &raw).is_ok() {
        trim_dir(dir, END, CAP);
    }
}

pub(crate) fn compose(design: &Design, bodies: &[Body]) -> Arc<Laid> {
    compose_on(shelf().as_deref(), design, bodies)
}

fn compose_on(shelf: Option<&Path>, design: &Design, bodies: &[Body]) -> Arc<Laid> {
    let lay = || arc_cad::compose(design, bodies, &|| find::moves(design));
    let Some(key) = key(design, bodies) else {
        return Arc::new(lay());
    };
    if let Some(laid) = near(&key) {
        return laid;
    }
    let laid = if let Some(laid) = shelf.and_then(|shelf| kept(shelf, &key)) {
        Arc::new(laid)
    } else {
        let laid = Arc::new(lay());
        if let Some(shelf) = shelf {
            put(shelf, &key, &laid);
        }
        laid
    };
    hold(key, &laid);
    laid
}

#[cfg(test)]
#[path = "laid.test.rs"]
mod tests;
