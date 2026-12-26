mod rules;
mod store;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arc_cad::{StandardSignals, infer};
use arc_design::{Ask, Design, Library, LintFinding, Spot, attempt, lint_file};
use arc_rules::CompiledRules;
use arc_solid::Body;
use arc_syntax::{File, Report, Source};
use thiserror::Error;

use crate::ask::needs::{NeedStatus, SpecScope, check_needs_scoped};
use crate::folder::cache;
use crate::folder::find;
use crate::folder::lock::{LOCK_FILE, LockDrift, LockError, Lockfile};
use crate::folder::manifest::{
    MANIFEST_FILE, Manifest, ManifestError, StandardChoice, is_safe_relative,
};
use crate::folder::pack::{enrich_missing_pack_reports, load_project_packs, resolve_pack_part};
use crate::folder::record::{
    Cause, Checked, Problem, Record, SeenIndex, hash_problem, hash_unchecked,
};
use crate::gap::unchecked::{Skip, Unchecked, skip};

pub use rules::RuleFile;
pub(crate) use rules::{collect_rules, collect_rules_with_packs};
pub use store::{FsStore, MemoryStore, OverlayStore, SourceStore, is_std};
use store::{bundled_rule, normalize_path, read_bundled, rel_key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SolveMode {
    Light,
    Full,
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("{0}")]
    Manifest(#[from] ManifestError),
    #[error("{0}")]
    Lock(#[from] LockError),
    #[error("{path}: spec file `{spec}` not found")]
    MissingSpec { path: String, spec: String },
    #[error("{0}")]
    Plain(String),
    #[error("project contains source errors")]
    Reports(Vec<Report>),
}

impl ProjectError {
    #[must_use]
    pub fn shown(self) -> String {
        match self {
            Self::Reports(reports) => find::shown(&reports),
            other => format!("{other}\n"),
        }
    }
}

impl From<ProjectError> for find::Broken {
    fn from(err: ProjectError) -> Self {
        match err {
            ProjectError::Reports(reports) => Self::Text(reports),
            other => Self::Plain(format!("{other}\n")),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LoadedProject {
    pub root: PathBuf,
    pub manifest: Option<Manifest>,
    pub lock: Option<Lockfile>,
    pub files: Vec<String>,
    pub rules: Vec<RuleFile>,
    pub standard: Option<String>,
    texts: BTreeMap<String, String>,
    pack_parts: BTreeMap<String, String>,
    active_pack_names: BTreeSet<String>,
    lock_drift: Vec<LockDrift>,
    cached_library: Option<(String, Library)>,
}

impl LoadedProject {
    pub fn load(
        path: &Path,
        extra_rules: &[String],
        store: &dyn SourceStore,
    ) -> Result<Self, ProjectError> {
        let display = path.to_string_lossy().into_owned();
        if is_std(&display) {
            let mut texts = BTreeMap::new();
            let library = Library::load(&display, &|name| store.read_source(name))
                .map_err(ProjectError::Reports)?;
            for loaded in &library.files {
                if !is_std(&loaded.source.name) {
                    texts.insert(loaded.source.name.clone(), loaded.source.text.clone());
                }
            }
            let rules =
                collect_rules_with_packs(Path::new("."), None, extra_rules, &[], &[], store)?;
            return Ok(Self {
                root: PathBuf::from("std"),
                manifest: None,
                lock: None,
                files: vec![display.clone()],
                rules,
                standard: None,
                texts,
                pack_parts: BTreeMap::new(),
                active_pack_names: BTreeSet::new(),
                lock_drift: Vec::new(),
                cached_library: Some((display, library)),
            });
        }
        if store.is_dir(path) {
            return load_folder(path, extra_rules, store);
        }
        load_single(path, extra_rules, store)
    }

    #[must_use]
    pub fn lock_drift(&self) -> &[LockDrift] {
        &self.lock_drift
    }

    #[must_use]
    pub fn lock_problems(&self) -> Vec<Problem> {
        self.lock_drift
            .iter()
            .map(|drift| Problem {
                cause: Cause::Text,
                file: LOCK_FILE.to_owned(),
                line: 1,
                at: "lock".to_owned(),
                message: drift.to_string(),
                fix: "update Arc.lock to match Arc.toml and pack contents".to_owned(),
            })
            .collect()
    }

    #[must_use]
    pub fn rule_sources(&self) -> Vec<Arc<Source>> {
        self.rules.iter().map(RuleFile::source).collect()
    }

    #[must_use]
    pub(crate) fn compiled_rules(&self) -> Vec<CompiledRules> {
        self.rules.iter().map(RuleFile::compiled).collect()
    }

    #[must_use]
    pub fn read_text(&self, name: &str) -> Option<String> {
        if let Some(text) = read_bundled(name) {
            return Some(text.to_owned());
        }
        if let Some(text) = self.texts.get(name) {
            return Some(text.clone());
        }
        let norm = normalize_path(Path::new(name))
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(text) = self.texts.get(&norm) {
            return Some(text.clone());
        }
        if let Ok(stripped) = Path::new(name).strip_prefix(&self.root) {
            let rel = normalize_path(stripped)
                .to_string_lossy()
                .replace('\\', "/");
            if let Some(text) = self.texts.get(&rel) {
                return Some(text.clone());
            }
        }
        resolve_pack_part(&self.pack_parts, &self.root, name)
    }

    pub fn library(&self, file: &str) -> Result<Library, Vec<Report>> {
        if let Some((cached_file, library)) = &self.cached_library
            && cached_file == file
        {
            return Ok(library.clone());
        }
        Library::load(file, &|name| self.read_text(name))
            .map_err(|reports| enrich_missing_pack_reports(reports, &self.active_pack_names))
    }

    #[must_use]
    pub fn record(&self) -> Record {
        let rules = self
            .rules
            .iter()
            .filter(|rule| !is_std(&rule.path))
            .map(|rule| (rule.path.clone(), rule.text.clone()))
            .collect();
        Record {
            files: self.texts.clone(),
            rules,
        }
    }

    #[must_use]
    pub(crate) fn judge(&self, given: &[Arc<Source>]) -> Checked {
        self.record()
            .judge_with(given, &|name| self.read_text(name), &self.active_pack_names)
    }

    pub fn solve(
        &self,
        file: &str,
        part: Option<&str>,
        swaps: &[(Spot, f64)],
        mode: SolveMode,
    ) -> Result<(Design, Vec<Body>), Vec<Report>> {
        let library = self.library(file)?;
        solve_library(&library, part, swaps, mode)
    }

    #[must_use]
    pub fn has_needs(&self) -> bool {
        self.rules.iter().any(|rule| rule.has_needs)
    }

    #[must_use]
    pub fn check_specs_on(&self, design: &Design) -> (Vec<Problem>, Vec<Unchecked>) {
        if !self.has_needs() {
            return (Vec::new(), Vec::new());
        }
        let sources = self.rule_sources();
        let refs: Vec<&Source> = sources.iter().map(Arc::as_ref).collect();
        eval_specs(design, &refs, SpecScope::SingleFile)
    }

    #[must_use]
    pub fn check_specs(
        &self,
        designs: &BTreeMap<String, Design>,
    ) -> (Vec<Problem>, Vec<Unchecked>) {
        if !self.has_needs() || designs.is_empty() {
            return (Vec::new(), Vec::new());
        }
        let sources = self.rule_sources();
        let refs: Vec<&Source> = sources.iter().map(Arc::as_ref).collect();
        if let Some(manifest) = &self.manifest
            && let Some(entry) = designs.get(&manifest.project.entry)
        {
            return eval_specs(entry, &refs, SpecScope::Folder);
        }
        if let Some(only) = (designs.len() == 1)
            .then(|| designs.values().next())
            .flatten()
        {
            return eval_specs(only, &refs, SpecScope::Folder);
        }
        let (mut problems, mut unchecked) = (Vec::new(), Vec::new());
        let (mut sp, mut su) = (
            SeenIndex::with_capacity(designs.len()),
            SeenIndex::with_capacity(designs.len()),
        );
        for design in designs.values() {
            let (fp, fu) = eval_specs(design, &refs, SpecScope::Folder);
            for p in fp {
                sp.push_unique(&mut problems, p, hash_problem);
            }
            for u in fu {
                su.push_unique(&mut unchecked, u, hash_unchecked);
            }
        }
        (problems, unchecked)
    }
}

pub(crate) fn solve_library(
    library: &Library,
    part: Option<&str>,
    swaps: &[(Spot, f64)],
    mode: SolveMode,
) -> Result<(Design, Vec<Body>), Vec<Report>> {
    let ask = Ask {
        swaps: swaps.to_vec(),
        light: mode == SolveMode::Light,
        ..crate::engine::ask()
    };
    if swaps.is_empty() {
        cache::attempted(library, part, &ask)
    } else {
        attempt(library, part, &ask)
    }
}

pub(crate) fn resolve_standard(manifest: &Manifest) -> String {
    match &manifest.standard.profile {
        StandardChoice::Named(name) => name.clone(),
        StandardChoice::Auto => {
            let signals = StandardSignals {
                shop_tooling: manifest.shop.as_ref().and_then(|shop| shop.units),
                ..StandardSignals::default()
            };
            infer(&signals).id.code().to_owned()
        }
    }
}

pub(crate) fn read_pack_bytes(
    source: &str,
    root: &Path,
    store: &dyn SourceStore,
) -> Result<Vec<u8>, LockError> {
    if !is_safe_relative(source) {
        return Err(LockError::InvalidPackPath {
            pack: source.to_owned(),
        });
    }
    if is_std(source) {
        let resolved = bundled_rule(source)
            .or_else(|| read_bundled(source).map(|_| source.to_owned()))
            .ok_or_else(|| LockError::MissingPack {
                pack: source.to_owned(),
            })?;
        let text = store
            .read_source(&resolved)
            .ok_or_else(|| LockError::MissingPack {
                pack: source.to_owned(),
            })?;
        return Ok(text.into_bytes());
    }
    let path = root.join(source);
    let text = store.read_file(&path).ok_or_else(|| LockError::ReadPack {
        pack: source.to_owned(),
        path,
        message: "file not found or unreadable".to_owned(),
    })?;
    Ok(text.into_bytes())
}

fn eval_specs(
    design: &Design,
    refs: &[&Source],
    scope: SpecScope,
) -> (Vec<Problem>, Vec<Unchecked>) {
    match check_needs_scoped(design, refs, scope) {
        Ok(report) => {
            let mut problems = Vec::new();
            let mut unchecked = Vec::new();
            for need in report.needs {
                match need.status {
                    NeedStatus::Satisfied => {}
                    NeedStatus::Failed(reason) => problems.push(Problem {
                        cause: Cause::Rule,
                        file: need.file,
                        line: need.line,
                        at: need.id.clone(),
                        message: format!("need `{}` ({}) failed: {reason}", need.id, need.must),
                        fix: "adjust the design or rule/check until the need holds".to_owned(),
                    }),
                    NeedStatus::Open(reason) => unchecked.push(skip(
                        Skip::Never,
                        need.id,
                        format!("need `{}` is {reason}", need.must),
                    )),
                    NeedStatus::PendingPhysicalTest => unchecked.push(skip(
                        Skip::Never,
                        need.id,
                        format!("need `{}` is pending physical test", need.must),
                    )),
                }
            }
            (problems, unchecked)
        }
        Err(reports) => (reports.into_iter().map(Problem::from).collect(), Vec::new()),
    }
}

struct LoadedMeta {
    manifest: Option<Manifest>,
    lock: Option<Lockfile>,
    lock_drift: Vec<LockDrift>,
    standard: Option<String>,
}

fn load_manifest_and_lock(
    root: &Path,
    store: &dyn SourceStore,
) -> Result<LoadedMeta, ProjectError> {
    let manifest_path = root.join(MANIFEST_FILE);
    if !store.is_file(&manifest_path) {
        return Ok(LoadedMeta {
            manifest: None,
            lock: None,
            lock_drift: Vec::new(),
            standard: None,
        });
    }
    let manifest = Manifest::load_with(root, store)?;
    let standard = Some(resolve_standard(&manifest));
    let lock_path = root.join(LOCK_FILE);
    if !store.is_file(&lock_path) {
        return Ok(LoadedMeta {
            manifest: Some(manifest),
            lock: None,
            lock_drift: Vec::new(),
            standard,
        });
    }
    let lock_display = lock_path.display().to_string();
    let lock_text = store.read_file(&lock_path).ok_or_else(|| LockError::Io {
        file: lock_display.clone(),
        message: "file not found or unreadable".to_owned(),
    })?;
    let locked = Lockfile::parse_named(&lock_display, &lock_text)?;
    let lock_drift = crate::folder::deps::verify_offline_lock(&manifest, root, store, &locked)?;
    Ok(LoadedMeta {
        manifest: Some(manifest),
        lock: Some(locked),
        lock_drift,
        standard,
    })
}

fn load_folder(
    root: &Path,
    extra_rules: &[String],
    store: &dyn SourceStore,
) -> Result<LoadedProject, ProjectError> {
    let meta = load_manifest_and_lock(root, store)?;
    let mut files = Vec::new();
    let mut texts = BTreeMap::new();
    let mut folder_rules = Vec::new();
    let norm_root = normalize_path(root);
    for path in store.list_files(root) {
        let key = rel_key(&norm_root, &path);
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if ext == "arcl" {
            if let Some(text) = store.read_file(&path) {
                files.push(key.clone());
                texts.insert(key, text);
            }
        } else if ext == "arql" {
            folder_rules.push((key, path));
        }
    }
    let active_packs = load_project_packs(root, meta.manifest.as_ref(), store)?;
    let rules = collect_rules_with_packs(
        root,
        meta.manifest.as_ref(),
        extra_rules,
        &folder_rules,
        &active_packs.rules,
        store,
    )?;
    if let Some(overlay) = meta
        .manifest
        .as_ref()
        .and_then(|m| m.standard.overlay.as_deref())
        && let Some(text) = store.read_file(&root.join(overlay))
    {
        texts.entry(overlay.to_owned()).or_insert(text);
    }
    Ok(LoadedProject {
        root: root.to_path_buf(),
        manifest: meta.manifest,
        lock: meta.lock,
        files,
        rules,
        standard: meta.standard,
        texts,
        pack_parts: active_packs.parts,
        active_pack_names: active_packs.names,
        lock_drift: meta.lock_drift,
        cached_library: None,
    })
}

fn find_single_root(path: &Path, store: &dyn SourceStore) -> PathBuf {
    let parent = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => return PathBuf::from("."),
    };
    if store.is_file(&parent.join(MANIFEST_FILE)) {
        return parent;
    }
    let mut cursor = parent.as_path();
    while let Some(up) = cursor.parent() {
        if up.as_os_str().is_empty() {
            break;
        }
        if store.is_file(&up.join(MANIFEST_FILE))
            && let Ok(manifest) = Manifest::load_with(up, store)
            && rel_key(&normalize_path(up), path) == manifest.project.entry
        {
            return up.to_path_buf();
        }
        cursor = up;
    }
    parent
}

pub(crate) fn lint(source: &Arc<Source>, file: &File) -> Vec<LintFinding> {
    let root = find_single_root(Path::new(&source.name), &FsStore);
    let manifest = Manifest::load_with(&root, &FsStore).ok();
    let packs = load_project_packs(&root, manifest.as_ref(), &FsStore).ok();
    lint_file(source, file, &|name| {
        FsStore.read_source(name).or_else(|| {
            let packs = packs.as_ref()?;
            resolve_pack_part(&packs.parts, &root, name)
        })
    })
}

fn load_single(
    path: &Path,
    extra_rules: &[String],
    store: &dyn SourceStore,
) -> Result<LoadedProject, ProjectError> {
    let root = find_single_root(path, store);
    let meta = load_manifest_and_lock(&root, store)?;
    let active_packs = load_project_packs(&root, meta.manifest.as_ref(), store)?;
    let display = path.to_string_lossy().into_owned();
    let library = Library::load(&display, &|name| {
        store
            .read_source(name)
            .or_else(|| resolve_pack_part(&active_packs.parts, &root, name))
    })
    .map_err(|reports| {
        ProjectError::Reports(enrich_missing_pack_reports(reports, &active_packs.names))
    })?;
    let mut texts = BTreeMap::new();
    for loaded in &library.files {
        if !is_std(&loaded.source.name) {
            texts.insert(loaded.source.name.clone(), loaded.source.text.clone());
        }
    }
    let rules = collect_rules_with_packs(
        &root,
        meta.manifest.as_ref(),
        extra_rules,
        &[],
        &active_packs.rules,
        store,
    )?;
    Ok(LoadedProject {
        root,
        manifest: meta.manifest,
        lock: meta.lock,
        files: vec![display.clone()],
        rules,
        standard: meta.standard,
        texts,
        pack_parts: active_packs.parts,
        active_pack_names: active_packs.names,
        lock_drift: meta.lock_drift,
        cached_library: Some((display, library)),
    })
}
