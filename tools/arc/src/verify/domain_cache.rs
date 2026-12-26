use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use arc_design::{Ask, Design, Library, Node, Spot};
use arc_solid::Body;
use arc_syntax::Report;
use arc_syntax::store::{read, write};
use serde::{Deserialize, Serialize};

use super::domain;
use crate::folder::cache::{
    CAP, END, build, field, hash_swaps, key as raw_cache_key, place_in, touch, trim_dir,
};
use crate::folder::project::{SolveMode, solve_library};
use crate::show::steps::{Order, Step, Stuck, Way};

const VERIFY_DOMAIN: &[u8] = b"arc.verify.geo.v1\0";

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedStep {
    put: Vec<String>,
    along: Vec<[f64; 3]>,
    first: Vec<Self>,
}

impl CachedStep {
    fn from_step(step: &Step) -> Self {
        Self {
            put: step.put.clone(),
            along: step.along.iter().map(|way| way.0).collect(),
            first: step.first.iter().map(Self::from_step).collect(),
        }
    }

    fn into_step(self) -> Step {
        Step {
            put: self.put,
            along: self.along.into_iter().map(Way).collect(),
            first: self.first.into_iter().map(Self::into_step).collect(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedStuck {
    bodies: Vec<String>,
    nearest: String,
    along: [f64; 3],
    stopped_by: Vec<String>,
}

impl CachedStuck {
    fn from_stuck(stuck: &Stuck) -> Self {
        Self {
            bodies: stuck.bodies.clone(),
            nearest: stuck.nearest.clone(),
            along: stuck.along.0,
            stopped_by: stuck.stopped_by.clone(),
        }
    }

    fn into_stuck(self) -> Stuck {
        Stuck {
            bodies: self.bodies,
            nearest: self.nearest,
            along: Way(self.along),
            stopped_by: self.stopped_by,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedOrder {
    steps: Vec<CachedStep>,
    stuck: Vec<CachedStuck>,
    skipped: bool,
}

impl CachedOrder {
    fn from_order(order: &Order) -> Self {
        Self {
            steps: order.steps.iter().map(CachedStep::from_step).collect(),
            stuck: order.stuck.iter().map(CachedStuck::from_stuck).collect(),
            skipped: order.skipped,
        }
    }

    fn into_order(self) -> Order {
        Order {
            steps: self.steps.into_iter().map(CachedStep::into_step).collect(),
            stuck: self
                .stuck
                .into_iter()
                .map(CachedStuck::into_stuck)
                .collect(),
            skipped: self.skipped,
        }
    }
}

#[derive(Serialize)]
struct Kept<'a> {
    key: &'a str,
    geo_hex: &'a str,
    raw_key: Option<&'a str>,
    design: &'a Design,
    bodies: &'a [Body],
    order: &'a CachedOrder,
    misses: &'a [String],
}

#[derive(Deserialize)]
struct Entry {
    key: String,
    geo_hex: String,
    raw_key: Option<String>,
    design: Design,
    bodies: Vec<Body>,
    order: CachedOrder,
    misses: Vec<String>,
}

#[derive(Clone)]
pub(crate) struct GeoShelf {
    dir: PathBuf,
    cap: u64,
}

impl GeoShelf {
    #[cfg(test)]
    pub(crate) fn at(dir: PathBuf, cap: u64) -> Self {
        Self { dir, cap }
    }

    pub(crate) fn open() -> Option<Self> {
        let dir = place_in(std::env::var_os("ARC_CACHE").map(PathBuf::from), "verify")?;
        Some(Self { dir, cap: CAP })
    }

    fn path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.{END}"))
    }

    fn get(&self, key: &str, geo_hex: &str) -> Option<Entry> {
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
        if entry.geo_hex != geo_hex {
            return None;
        }
        touch(&path);
        Some(entry)
    }

    fn put(&self, kept: &Kept<'_>) {
        let Ok(bytes) = write(kept) else {
            return;
        };
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        if arc_syntax::keep(self.path(kept.key), &bytes).is_ok() {
            trim_dir(&self.dir, END, self.cap);
        }
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HitKind {
    Miss,
    Exact,
    GeoPatched,
}

pub(crate) struct SaveCtx {
    shelf: GeoShelf,
    key: String,
    geo_hex: String,
    raw_key: Option<String>,
}

pub(crate) struct Resolved {
    pub(crate) design: Design,
    pub(crate) bodies: Vec<Body>,
    pub(crate) cached_order: Option<Order>,
    pub(crate) cached_misses: Option<Vec<String>>,
    #[cfg(test)]
    pub(crate) geo_hex: String,
    #[cfg(test)]
    pub(crate) hit: HitKind,
}

pub(crate) fn geo_key(
    build_id: &str,
    library: &Library,
    part: Option<&str>,
    ask: &Ask,
    geo: &[u8; 32],
) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(VERIFY_DOMAIN);
    field(&mut hash, build_id.as_bytes());
    field(&mut hash, part.unwrap_or("\0").as_bytes());
    hash.update(&[u8::from(ask.study), u8::from(ask.light)]);
    hash.update(&ask.hints.len().to_le_bytes());
    for &hint in ask.hints {
        field(&mut hash, hint.as_bytes());
    }
    hash.update(geo);
    hash_swaps(&mut hash, &ask.swaps);
    let mut files: Vec<(&str, bool)> = library
        .files
        .iter()
        .map(|loaded| (loaded.source.name.as_str(), loaded.lost))
        .collect();
    files.sort_unstable();
    hash.update(&files.len().to_le_bytes());
    for (name, lost) in files {
        field(&mut hash, name.as_bytes());
        hash.update(&[u8::from(lost)]);
    }
    hash.finalize().to_hex().to_string()
}

fn is_meta_fact(name: &str) -> bool {
    matches!(name, "cad" | "dossier")
}

fn patch_node(cached: &mut Node, fresh_map: &BTreeMap<&str, &Node>) {
    if let Some(fresh) = fresh_map.get(cached.path.as_str()) {
        cached.facts.retain(|fact| !is_meta_fact(&fact.name));
        let line_map: BTreeMap<&str, (&str, usize)> = fresh
            .facts
            .iter()
            .filter(|fact| !is_meta_fact(&fact.name))
            .map(|fact| (fact.name.as_str(), (fact.file.as_str(), fact.line)))
            .collect();
        for fact in &mut cached.facts {
            if let Some(&(file, line)) = line_map.get(fact.name.as_str()) {
                fact.file = file.to_owned();
                fact.line = line;
            }
        }
        for fact in fresh.facts.iter().filter(|fact| is_meta_fact(&fact.name)) {
            cached.facts.push(fact.clone());
        }
    }
    for child in &mut cached.nodes {
        patch_node(child, fresh_map);
    }
}

pub(crate) fn patch_from_light(cached: &mut Design, light: &Design) {
    cached.file.clone_from(&light.file);
    let fresh_map: BTreeMap<&str, &Node> = light
        .root
        .walk()
        .map(|node| (node.path.as_str(), node))
        .collect();
    patch_node(&mut cached.root, &fresh_map);

    let check_locs: BTreeMap<(&str, &str), &arc_design::Check> = light
        .checks
        .iter()
        .map(|c| ((c.path.as_str(), c.test.as_str()), c))
        .collect();
    for check in &mut cached.checks {
        if let Some(fresh) = check_locs.get(&(check.path.as_str(), check.test.as_str())) {
            check.file.clone_from(&fresh.file);
            check.line = fresh.line;
            check.label.clone_from(&fresh.label);
            check.say.clone_from(&fresh.say);
        }
    }
}

pub(crate) fn load_or_solve(
    shelf: Option<&GeoShelf>,
    library: &Library,
    part: Option<&str>,
    swaps: &[(Spot, f64)],
) -> Result<(Resolved, Option<SaveCtx>), Vec<Report>> {
    let ask = Ask {
        swaps: swaps.to_vec(),
        light: false,
        ..crate::engine::ask()
    };
    let build_id = build();
    if let (Some(shelf), Some(build_id)) = (shelf, build_id) {
        let digests = domain::digests(library);
        let geo_hex = digests.geo_hex();
        let key = geo_key(build_id, library, part, &ask, &digests.geo);
        let raw_key = raw_cache_key(build_id, library, part, &ask);
        if let Some(mut entry) = shelf.get(&key, &geo_hex) {
            let hit_exact = entry.raw_key.as_deref() == raw_key.as_deref();
            if !hit_exact {
                let (light, _) = solve_library(library, part, swaps, SolveMode::Light)?;
                patch_from_light(&mut entry.design, &light);
                entry.raw_key.clone_from(&raw_key);
                let kept = Kept {
                    key: &entry.key,
                    geo_hex: &entry.geo_hex,
                    raw_key: entry.raw_key.as_deref(),
                    design: &entry.design,
                    bodies: &entry.bodies,
                    order: &entry.order,
                    misses: &entry.misses,
                };
                shelf.put(&kept);
            }
            #[cfg(test)]
            let hit = if hit_exact {
                HitKind::Exact
            } else {
                HitKind::GeoPatched
            };
            return Ok((
                Resolved {
                    design: entry.design,
                    bodies: entry.bodies,
                    cached_order: Some(entry.order.into_order()),
                    cached_misses: Some(entry.misses),
                    #[cfg(test)]
                    geo_hex,
                    #[cfg(test)]
                    hit,
                },
                None,
            ));
        }
        let (design, bodies) = solve_library(library, part, swaps, SolveMode::Full)?;
        let save = SaveCtx {
            shelf: shelf.clone(),
            key,
            #[cfg(test)]
            geo_hex: geo_hex.clone(),
            #[cfg(not(test))]
            geo_hex,
            raw_key,
        };
        return Ok((
            Resolved {
                design,
                bodies,
                cached_order: None,
                cached_misses: None,
                #[cfg(test)]
                geo_hex,
                #[cfg(test)]
                hit: HitKind::Miss,
            },
            Some(save),
        ));
    }

    let (design, bodies) = solve_library(library, part, swaps, SolveMode::Full)?;
    #[cfg(test)]
    let geo_hex = domain::digests(library).geo_hex();
    Ok((
        Resolved {
            design,
            bodies,
            cached_order: None,
            cached_misses: None,
            #[cfg(test)]
            geo_hex,
            #[cfg(test)]
            hit: HitKind::Miss,
        },
        None,
    ))
}

pub(crate) fn store(
    ctx: SaveCtx,
    design: &Design,
    bodies: &[Body],
    order: &Order,
    misses: &[String],
) {
    let order = CachedOrder::from_order(order);
    let kept = Kept {
        key: &ctx.key,
        geo_hex: &ctx.geo_hex,
        raw_key: ctx.raw_key.as_deref(),
        design,
        bodies,
        order: &order,
        misses,
    };
    ctx.shelf.put(&kept);
}

#[cfg(test)]
#[path = "domain_cache.test.rs"]
mod tests;
