use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use arc_design::{Ask, Design, Library, attempt, share};
use arc_solid::Body;
use arc_syntax::Report;
use arc_syntax::store::{read, write};
use serde::{Deserialize, Serialize};

pub(crate) mod laid;
pub(crate) mod render;

pub(crate) const CAP: u64 = 256 * 1024 * 1024;
pub(crate) const END: &str = "cbor";

pub(crate) type Solved = (Design, Vec<Body>);

#[derive(Serialize)]
struct Kept<'a> {
    key: &'a str,
    #[serde(default, skip_serializing_if = "str::is_empty")]
    geo_hex: &'a str,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    raw_key: Option<&'a str>,
    design: &'a Design,
    bodies: &'a [Body],
}

#[derive(Deserialize)]
pub(crate) struct Entry {
    key: String,
    #[serde(default)]
    pub(crate) geo_hex: String,
    #[serde(default)]
    pub(crate) raw_key: Option<String>,
    pub(crate) design: Design,
    pub(crate) bodies: Vec<Body>,
}

pub(crate) struct Shelf {
    dir: PathBuf,
    cap: u64,
}

impl Shelf {
    pub(crate) fn at(dir: PathBuf, cap: u64) -> Self {
        Self { dir, cap }
    }

    fn open() -> Option<Self> {
        let dir = place(std::env::var_os("ARC_CACHE").map(PathBuf::from))?;
        Some(Self::at(dir, CAP))
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.{END}"))
    }

    fn get_entry(&self, key: &str) -> Option<Entry> {
        let path = self.path(key);
        let bytes = fs::read(&path).ok()?;
        let entry: Entry = match read(&bytes) {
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

    pub(crate) fn get(&self, key: &str) -> Option<Solved> {
        let entry = self.get_entry(key)?;
        Some((entry.design, entry.bodies))
    }

    pub(crate) fn get_geo(&self, key: &str, geo_hex: &str) -> Option<Entry> {
        let entry = self.get_entry(key)?;
        if entry.geo_hex != geo_hex {
            return None;
        }
        Some(entry)
    }

    pub(crate) fn put_geo(
        &self,
        key: &str,
        geo_hex: &str,
        raw_key: Option<&str>,
        design: &Design,
        bodies: &[Body],
    ) {
        let kept = Kept {
            key,
            geo_hex,
            raw_key,
            design,
            bodies,
        };
        let Ok(bytes) = write(&kept) else { return };
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        if arc_syntax::keep(self.path(key), &bytes).is_ok() {
            self.trim();
        }
    }

    #[cfg(test)]
    pub(crate) fn put(&self, key: &str, design: &Design, bodies: &[Body]) {
        self.put_geo(key, "", None, design, bodies);
    }

    fn trim(&self) {
        trim_dir(&self.dir, END, self.cap);
    }
}

pub(crate) fn trim_dir(dir: &Path, end: &str, cap: u64) {
    let Ok(found) = fs::read_dir(dir) else {
        return;
    };
    let mut kept: Vec<(SystemTime, u64, PathBuf)> = found
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == end))
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok()?;
            Some((meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), path))
        })
        .collect();
    let mut total: u64 = kept.iter().map(|(_, size, _)| size).sum();
    kept.sort_by_key(|a| a.0);
    for (_, size, path) in kept {
        if total <= cap {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

pub(crate) fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _touched = file.set_modified(SystemTime::now());
    }
}

fn cache_root() -> Option<PathBuf> {
    let home = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".cache")))?;
    Some(home.join("arc"))
}

pub(crate) fn place_in(asked: Option<PathBuf>, sub: &str) -> Option<PathBuf> {
    match asked {
        Some(dir) if dir.as_os_str() == "off" => None,
        Some(dir) if !dir.as_os_str().is_empty() => Some(dir.join(sub)),
        _ => cache_root().map(|root| root.join(sub)),
    }
}

fn place(asked: Option<PathBuf>) -> Option<PathBuf> {
    match asked {
        Some(dir) if dir.as_os_str() == "off" => None,
        Some(dir) if !dir.as_os_str().is_empty() => Some(dir),
        _ => cache_root().map(|root| root.join("solve")),
    }
}

pub(crate) fn build() -> Option<&'static str> {
    static BUILD: OnceLock<Option<String>> = OnceLock::new();
    BUILD
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            let meta = fs::metadata(&exe).ok()?;
            let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            let mut hash = blake3::Hasher::new();
            field(&mut hash, arc_syntax::VERSION.as_bytes());
            field(&mut hash, exe.to_string_lossy().as_bytes());
            hash.update(&meta.len().to_le_bytes());
            hash.update(&at.as_nanos().to_le_bytes());
            let std = share();
            for (name, text) in std
                .parts
                .iter()
                .chain(&std.rules)
                .chain(&std.words)
                .chain(&std.tables)
            {
                field(&mut hash, name.as_bytes());
                field(&mut hash, text.as_bytes());
            }
            field(&mut hash, std.signs.as_bytes());
            Some(hash.finalize().to_hex().to_string())
        })
        .as_deref()
}

pub(crate) fn field(hash: &mut blake3::Hasher, bytes: &[u8]) {
    hash.update(&bytes.len().to_le_bytes());
    hash.update(bytes);
}

pub(crate) fn hash_swaps(hash: &mut blake3::Hasher, swaps: &[(arc_design::Spot, f64)]) {
    let mut sorted: Vec<(usize, usize, u64)> = swaps
        .iter()
        .map(|&(spot, val)| {
            let raw = val.to_bits();
            let bits = if raw == (-0.0_f64).to_bits() { 0 } else { raw };
            (spot.file, spot.start, bits)
        })
        .collect();
    sorted.sort_unstable();
    hash.update(&sorted.len().to_le_bytes());
    for (file, start, bits) in sorted {
        hash.update(&file.to_le_bytes());
        hash.update(&start.to_le_bytes());
        hash.update(&bits.to_le_bytes());
    }
}

pub(crate) fn key(build: &str, library: &Library, part: Option<&str>, ask: &Ask) -> Option<String> {
    let mut hash = blake3::Hasher::new();
    field(&mut hash, build.as_bytes());
    field(&mut hash, part.unwrap_or("\0").as_bytes());
    hash.update(&[u8::from(ask.study), u8::from(ask.light)]);
    hash.update(&ask.hints.len().to_le_bytes());
    for &hint in ask.hints {
        field(&mut hash, hint.as_bytes());
    }
    hash_swaps(&mut hash, &ask.swaps);
    hash.update(&library.files.len().to_le_bytes());
    for loaded in &library.files {
        field(&mut hash, loaded.source.name.as_bytes());
        field(&mut hash, loaded.source.text.as_bytes());
        hash.update(&[u8::from(loaded.lost)]);
    }
    Some(hash.finalize().to_hex().to_string())
}

pub(crate) fn through_geo(
    shelf: Option<&Shelf>,
    build: &str,
    library: &Library,
    part: Option<&str>,
    ask: &Ask,
    solve: impl FnOnce() -> Result<Solved, Vec<Report>>,
    light_solve: impl FnOnce(&Ask) -> Result<Solved, Vec<Report>>,
) -> Result<Solved, Vec<Report>> {
    let Some(shelf) = shelf else {
        return solve();
    };
    let Some(raw) = key(build, library, part, ask) else {
        return solve();
    };
    let digests = crate::verify::domain::digests(library);
    let geo_hex = digests.geo_hex();
    let gkey = crate::verify::domain_cache::geo_key(build, library, part, ask, &digests.geo);
    if let Some(mut entry) = shelf.get_geo(&gkey, &geo_hex) {
        if entry.raw_key.as_deref() == Some(raw.as_str()) {
            return Ok((entry.design, entry.bodies));
        }
        let light_ask = Ask {
            swaps: ask.swaps.clone(),
            study: ask.study,
            light: true,
            hints: ask.hints,
        };
        let (light, _) = light_solve(&light_ask)?;
        crate::verify::domain_cache::patch_from_light(&mut entry.design, &light);
        shelf.put_geo(&gkey, &geo_hex, Some(&raw), &entry.design, &entry.bodies);
        return Ok((entry.design, entry.bodies));
    }
    let solved = solve()?;
    shelf.put_geo(&gkey, &geo_hex, Some(&raw), &solved.0, &solved.1);
    Ok(solved)
}

pub(crate) fn through(
    shelf: Option<&Shelf>,
    key: Option<&str>,
    solve: impl FnOnce() -> Result<Solved, Vec<Report>>,
) -> Result<Solved, Vec<Report>> {
    let (Some(shelf), Some(key)) = (shelf, key) else {
        return solve();
    };
    if let Some(found) = shelf.get(key) {
        return Ok(found);
    }
    let solved = solve()?;
    shelf.put_geo(key, "", None, &solved.0, &solved.1);
    Ok(solved)
}

pub(crate) fn attempted(
    library: &Library,
    part: Option<&str>,
    ask: &Ask,
) -> Result<Solved, Vec<Report>> {
    let shelf = Shelf::open();
    let Some(build) = build() else {
        return attempt(library, part, ask);
    };
    if ask.light {
        let key = key(build, library, part, ask);
        return through(shelf.as_ref(), key.as_deref(), || {
            attempt(library, part, ask)
        });
    }
    through_geo(
        shelf.as_ref(),
        build,
        library,
        part,
        ask,
        || attempt(library, part, ask),
        |light_ask| attempt(library, part, light_ask),
    )
}

#[cfg(test)]
#[path = "cache.test.rs"]
mod tests;
