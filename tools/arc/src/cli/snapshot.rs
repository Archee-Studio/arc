use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use arc_design::{Design, Library, Node};
use arc_mesh::skin_of;
use arc_solid::Body;
use arc_syntax::{Lines as _, Source, TokenKind, keep, lex};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::Outcome;
use crate::folder::project::{FsStore, LoadedProject, SolveMode, solve_library};
use crate::show::weigh::density_kg_m3;

const SCHEMA: &str = "arc.snapshot/v1";
const SNAP_FILE: &str = "arc.snap.json";
const DEFAULT_TOL: f64 = 1e-4;

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(help = "A .arcl file or project folder to snapshot")]
    file: String,
    #[arg(
        long,
        conflicts_with = "check",
        help = "Write or refresh arc.snap.json"
    )]
    update: bool,
    #[arg(
        long,
        conflicts_with = "update",
        help = "Compare current build against arc.snap.json"
    )]
    check: bool,
    #[arg(
        short,
        long,
        value_name = "PATH",
        help = "Snapshot file path (defaults to arc.snap.json beside the design)"
    )]
    out: Option<String>,
    #[arg(
        long,
        default_value_t = DEFAULT_TOL,
        value_name = "TOL",
        help = "Relative tolerance for volume, surface area, and mass checks"
    )]
    tol: f64,
    #[arg(long, help = "Print JSON output")]
    json: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct PartSnapshot {
    pub(crate) path: String,
    pub(crate) kind: String,
    pub(crate) volume_mm3: f64,
    pub(crate) surface_area_mm2: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) mass_kg: Option<f64>,
    pub(crate) bodies: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Snapshot {
    pub(crate) schema: String,
    pub(crate) file: String,
    pub(crate) semantic_sha256: String,
    pub(crate) bom: BTreeMap<String, usize>,
    pub(crate) checks_passed: Vec<String>,
    pub(crate) checks_failed: Vec<String>,
    pub(crate) parts: Vec<PartSnapshot>,
}

#[derive(Clone, Debug, Serialize)]
struct Drift {
    field: String,
    expected: String,
    actual: String,
}

#[derive(Serialize)]
struct CheckReport {
    pass: bool,
    snapshot: String,
    tolerance: f64,
    drifts: Vec<Drift>,
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let (Some(&a), Some(&b)) = (HEX.get(hi), HEX.get(lo)) {
            out.push(char::from(a));
            out.push(char::from(b));
        }
    }
    out
}

fn hash_bytes(hasher: &mut Sha256, tag: u8, bytes: &[u8]) {
    hasher.update([tag]);
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    hasher.update(len.to_le_bytes());
    hasher.update(bytes);
}

fn hash_f64(hasher: &mut Sha256, value: f64) {
    let norm = if value == 0.0 { 0.0_f64 } else { value };
    hasher.update(norm.to_bits().to_le_bytes());
}

fn hash_semantic_tokens(hasher: &mut Sha256, name: &str, text: &str) {
    hash_bytes(hasher, b'F', name.as_bytes());
    let source = Source::new(name, text);
    let (tokens, reports) = lex(&source);
    hasher.update([u8::from(reports.is_empty())]);
    for token in &tokens {
        match &token.kind {
            TokenKind::Comment | TokenKind::Newline | TokenKind::End => continue,
            TokenKind::Word(word) => hash_bytes(hasher, b'W', word.as_bytes()),
            TokenKind::Number { value, unit, fit } => {
                hasher.update(*b"N");
                hash_f64(hasher, *value);
                match unit {
                    Some(u) => hash_bytes(hasher, b'U', u.name.as_bytes()),
                    None => hasher.update(*b"u"),
                }
                match fit {
                    Some(f) => hash_bytes(hasher, b'I', f.as_bytes()),
                    None => hasher.update(*b"i"),
                }
            }
            TokenKind::Percent(value) => {
                hasher.update(*b"P");
                hash_f64(hasher, *value);
            }
            TokenKind::Scale { num, denom, .. } => {
                hasher.update(*b"S");
                hash_f64(hasher, *num);
                hash_f64(hasher, *denom);
            }
            TokenKind::AsymTol { upper, lower } => {
                hasher.update(*b"A");
                hash_f64(hasher, upper.0);
                hash_f64(hasher, lower.0);
            }
            TokenKind::FitPair(pair) => hash_bytes(hasher, b'K', pair.as_bytes()),
            TokenKind::Text(val) => hash_bytes(hasher, b'T', val.as_bytes()),
            TokenKind::Mark(mark) => hash_bytes(hasher, b'M', mark.as_bytes()),
        }
    }
    if !reports.is_empty() {
        hash_bytes(hasher, b'E', text.trim().as_bytes());
    }
}

pub(crate) fn library_semantic_sha256(library: &Library) -> String {
    let mut files: Vec<(&str, &str)> = library
        .files
        .iter()
        .filter(|loaded| !crate::folder::project::is_std(&loaded.source.name))
        .map(|loaded| (loaded.source.name.as_str(), loaded.source.text.as_str()))
        .collect();
    files.sort_by_key(|(name, _)| *name);
    let mut hasher = Sha256::new();
    hash_bytes(&mut hasher, b'V', arc_syntax::VERSION.as_bytes());
    for (name, text) in files {
        hash_semantic_tokens(&mut hasher, name, text);
    }
    let digest = hasher.finalize();
    hex_encode(&digest)
}

fn resolve_entry(path: &Path) -> Result<(LoadedProject, String, PathBuf), String> {
    if !path.exists() {
        return Err(format!("path not found: {}\n", path.display()));
    }
    let project = LoadedProject::load(path, &[], &FsStore).map_err(|err| err.shown())?;
    let (entry, default_dir) = if path.is_dir() {
        let entry = project
            .manifest
            .as_ref()
            .map(|m| m.project.entry.clone())
            .or_else(|| project.files.first().cloned())
            .ok_or_else(|| format!("no .arcl file found in `{}`\n", path.display()))?;
        (
            path.join(entry).to_string_lossy().into_owned(),
            path.to_path_buf(),
        )
    } else {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        (path.to_string_lossy().into_owned(), parent)
    };
    Ok((project, entry, default_dir))
}

fn collect_bom(node: &Node, bom: &mut BTreeMap<String, usize>) {
    if node.solid {
        *bom.entry(node.of.clone()).or_insert(0) += node.poses.len().max(1);
    }
    for child in &node.nodes {
        collect_bom(child, bom);
    }
}

fn node_owner_path(design: &Design, body_path: &str) -> String {
    let base = body_path.split('#').next().unwrap_or(body_path);
    if design.root.path == base {
        return base.to_owned();
    }
    let mut best = design.root.path.clone();
    for node in design.root.walk() {
        if node.path == base && !node.solid {
            return node.path.clone();
        }
        if base
            .strip_prefix(&node.path)
            .is_some_and(|rest| rest.starts_with('.'))
            && !node.solid
            && node.path.len() > best.len()
        {
            best.clone_from(&node.path);
        }
    }
    best
}

fn build_snapshot(entry_label: String, library: &Library) -> Result<Snapshot, String> {
    let (design, bodies) = solve_library(library, None, &[], SolveMode::Full)
        .map_err(|reports| crate::folder::find::shown(&reports))?;
    Ok(snapshot_from_solved(entry_label, library, &design, &bodies))
}

fn snapshot_from_solved(
    entry_label: String,
    library: &Library,
    design: &Design,
    bodies: &[Body],
) -> Snapshot {
    let mut bom = BTreeMap::new();
    collect_bom(&design.root, &mut bom);

    let mut checks_passed = Vec::new();
    let mut checks_failed = Vec::new();
    for check in &design.checks {
        let key = format!("{}: {}", check.path, check.test);
        if check.pass {
            checks_passed.push(key);
        } else {
            checks_failed.push(key);
        }
    }
    checks_passed.sort();
    checks_failed.sort();

    let mut kinds: BTreeMap<String, String> = BTreeMap::new();
    for node in design.root.walk() {
        kinds.insert(node.path.clone(), node.of.clone());
    }

    let mut part_map: BTreeMap<String, (f64, f64, Option<f64>, bool, usize)> = BTreeMap::new();
    for body in bodies {
        let owner = node_owner_path(design, &body.path);
        let (vol, area, mass) = match skin_of(body) {
            Ok(skin) => {
                let w = skin.weight();
                let m =
                    density_kg_m3(&design.root, &body.path, w.volume).map(|d| w.volume * 1e-9 * d);
                (w.volume, w.area, m)
            }
            Err(_) => (0.0, 0.0, None),
        };
        let slot = part_map.entry(owner).or_insert((0.0, 0.0, None, false, 0));
        slot.0 += vol;
        slot.1 += area;
        match mass {
            Some(m) => {
                slot.2 = Some(slot.2.unwrap_or(0.0) + m);
            }
            None => {
                slot.3 = true;
            }
        }
        slot.4 += 1;
    }

    let mut parts = Vec::with_capacity(part_map.len());
    for (path, (volume_mm3, surface_area_mm2, mass_sum, missing_mass, body_count)) in part_map {
        let kind = kinds.get(&path).cloned().unwrap_or_default();
        parts.push(PartSnapshot {
            path,
            kind,
            volume_mm3,
            surface_area_mm2,
            mass_kg: if missing_mass { None } else { mass_sum },
            bodies: body_count,
        });
    }

    Snapshot {
        schema: SCHEMA.to_owned(),
        file: entry_label,
        semantic_sha256: library_semantic_sha256(library),
        bom,
        checks_passed,
        checks_failed,
        parts,
    }
}

fn within_tol(expected: f64, actual: f64, tol: f64) -> bool {
    let diff = (expected - actual).abs();
    let denom = expected.abs().max(actual.abs());
    if denom == 0.0 {
        return true;
    }
    if expected == 0.0 || actual == 0.0 {
        return diff <= tol;
    }
    diff / denom <= tol
}

fn compare_snapshots(expected: &Snapshot, actual: &Snapshot, tol: f64) -> Vec<Drift> {
    let mut drifts = Vec::new();
    if expected.semantic_sha256 != actual.semantic_sha256 {
        drifts.push(Drift {
            field: "semantic_sha256".to_owned(),
            expected: expected.semantic_sha256.clone(),
            actual: actual.semantic_sha256.clone(),
        });
    }
    if expected.bom != actual.bom {
        for (kind, count) in &expected.bom {
            let got = actual.bom.get(kind).copied().unwrap_or(0);
            if *count != got {
                drifts.push(Drift {
                    field: format!("bom.{kind}"),
                    expected: count.to_string(),
                    actual: got.to_string(),
                });
            }
        }
        for (kind, count) in &actual.bom {
            if !expected.bom.contains_key(kind) {
                drifts.push(Drift {
                    field: format!("bom.{kind}"),
                    expected: "0".to_owned(),
                    actual: count.to_string(),
                });
            }
        }
    }
    if expected.checks_passed != actual.checks_passed {
        drifts.push(Drift {
            field: "checks_passed".to_owned(),
            expected: format!("{:?}", expected.checks_passed),
            actual: format!("{:?}", actual.checks_passed),
        });
    }
    if expected.checks_failed != actual.checks_failed {
        drifts.push(Drift {
            field: "checks_failed".to_owned(),
            expected: format!("{:?}", expected.checks_failed),
            actual: format!("{:?}", actual.checks_failed),
        });
    }
    let exp_parts: BTreeMap<&str, &PartSnapshot> = expected
        .parts
        .iter()
        .map(|p| (p.path.as_str(), p))
        .collect();
    let act_parts: BTreeMap<&str, &PartSnapshot> =
        actual.parts.iter().map(|p| (p.path.as_str(), p)).collect();
    for (path, exp) in &exp_parts {
        let Some(act) = act_parts.get(path) else {
            drifts.push(Drift {
                field: format!("parts.{path}"),
                expected: "present".to_owned(),
                actual: "missing".to_owned(),
            });
            continue;
        };
        if !within_tol(exp.volume_mm3, act.volume_mm3, tol) {
            drifts.push(Drift {
                field: format!("parts.{path}.volume_mm3"),
                expected: format!("{:.6}", exp.volume_mm3),
                actual: format!("{:.6}", act.volume_mm3),
            });
        }
        if !within_tol(exp.surface_area_mm2, act.surface_area_mm2, tol) {
            drifts.push(Drift {
                field: format!("parts.{path}.surface_area_mm2"),
                expected: format!("{:.6}", exp.surface_area_mm2),
                actual: format!("{:.6}", act.surface_area_mm2),
            });
        }
        match (exp.mass_kg, act.mass_kg) {
            (Some(e), Some(a)) if !within_tol(e, a, tol) => drifts.push(Drift {
                field: format!("parts.{path}.mass_kg"),
                expected: format!("{e:.6}"),
                actual: format!("{a:.6}"),
            }),
            (Some(e), None) => drifts.push(Drift {
                field: format!("parts.{path}.mass_kg"),
                expected: format!("{e:.6}"),
                actual: "none".to_owned(),
            }),
            (None, Some(a)) => drifts.push(Drift {
                field: format!("parts.{path}.mass_kg"),
                expected: "none".to_owned(),
                actual: format!("{a:.6}"),
            }),
            _ => {}
        }
        if exp.bodies != act.bodies {
            drifts.push(Drift {
                field: format!("parts.{path}.bodies"),
                expected: exp.bodies.to_string(),
                actual: act.bodies.to_string(),
            });
        }
    }
    for path in act_parts.keys() {
        if !exp_parts.contains_key(path) {
            drifts.push(Drift {
                field: format!("parts.{path}"),
                expected: "missing".to_owned(),
                actual: "present".to_owned(),
            });
        }
    }
    drifts
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Update,
    Check,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Output {
    Text,
    Json,
}

pub(crate) fn run_snapshot(
    file: &str,
    mode: Mode,
    out_path: Option<&str>,
    tol: f64,
    output: Output,
) -> Outcome {
    if !tol.is_finite() || tol < 0.0 {
        return Err("--tol must be a non-negative finite number\n".to_owned());
    }
    let path = Path::new(file);
    let (project, entry, default_dir) = resolve_entry(path)?;
    let library = project
        .library(&entry)
        .map_err(|reports| crate::folder::find::shown(&reports))?;
    let entry_label = Path::new(&entry)
        .file_name()
        .map_or_else(|| entry.clone(), |name| name.to_string_lossy().into_owned());
    let snap = build_snapshot(entry_label, &library)?;
    let snap_path = out_path.map_or_else(|| default_dir.join(SNAP_FILE), PathBuf::from);
    if mode == Mode::Update {
        let mut bytes = serde_json::to_vec_pretty(&snap).map_err(|err| format!("{err}\n"))?;
        bytes.push(b'\n');
        if let Some(parent) = snap_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)
                .map_err(|err| format!("create dir {}: {err}\n", parent.display()))?;
        }
        keep(&snap_path, &bytes)
            .map_err(|err| format!("write {}: {err}\n", snap_path.display()))?;
        if output == Output::Json {
            let mut text = serde_json::to_string_pretty(&snap).map_err(|err| format!("{err}\n"))?;
            text.push('\n');
            return Ok((text, true));
        }
        let mut out = String::new();
        out.line(format_args!(
            "updated {} ({} parts, {} checks, hash {})",
            snap_path.display(),
            snap.parts.len(),
            snap.checks_passed.len() + snap.checks_failed.len(),
            snap.semantic_sha256
                .get(..12)
                .unwrap_or(&snap.semantic_sha256)
        ));
        return Ok((out, true));
    }
    let raw = fs::read_to_string(&snap_path).map_err(|err| {
        format!(
            "read {}: {err}\n    fix: run `arc snapshot {file} --update` first\n",
            snap_path.display()
        )
    })?;
    let expected: Snapshot = serde_json::from_str(&raw)
        .map_err(|err| format!("parse {}: {err}\n", snap_path.display()))?;
    let drifts = compare_snapshots(&expected, &snap, tol);
    let pass = drifts.is_empty();
    if output == Output::Json {
        let report = CheckReport {
            pass,
            snapshot: snap_path.display().to_string(),
            tolerance: tol,
            drifts,
        };
        let mut text = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        text.push('\n');
        return Ok((text, pass));
    }
    let mut out = String::new();
    for drift in &drifts {
        out.line(format_args!(
            "drift {}: expected {} got {}",
            drift.field, drift.expected, drift.actual
        ));
    }
    if pass {
        out.line(format_args!(
            "snapshot ok: {} ({} parts, tol {tol:.1e})",
            snap_path.display(),
            snap.parts.len()
        ));
    } else {
        out.line(format_args!(
            "snapshot FAILED: {} drift(s) vs {} (tol {tol:.1e})",
            drifts.len(),
            snap_path.display()
        ));
    }
    Ok((out, pass))
}

pub(super) fn run(args: Args) -> Outcome {
    let mode = match (args.update, args.check) {
        (true, false) => Mode::Update,
        (false, true) => Mode::Check,
        _ => {
            return Err(
                "choose `--update` to write arc.snap.json or `--check` to verify against it\n"
                    .to_owned(),
            );
        }
    };
    let output = if args.json {
        Output::Json
    } else {
        Output::Text
    };
    run_snapshot(&args.file, mode, args.out.as_deref(), args.tol, output)
}

#[cfg(test)]
#[path = "snapshot.test.rs"]
mod tests;
