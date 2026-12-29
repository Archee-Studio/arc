mod bind;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::Path as FsPath;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use arc_syntax::{ExprKind, Field, File, Member, Name, Part, Refinement, Report, Source, parse};

use self::bind::{Binder, Imports, UsedImport, insert_part, manifest_report};
pub use self::bind::{const_is_exported, part_is_exported};
use crate::kind::{Kind, kind};
use crate::manifest::{LOCK_FILE, Lockfile, MANIFEST_FILE, Manifest};
use crate::share::share;

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;
pub type Shelf<'a> = &'a dyn Fn(&str) -> Option<Arc<Parsed>>;

#[derive(Debug)]
pub struct Parsed {
    pub source: Arc<Source>,
    pub file: Arc<File>,
    pub reports: Vec<Report>,
}

impl Parsed {
    #[must_use]
    pub fn new(path: &str, text: impl Into<String>) -> Arc<Self> {
        let source = Source::new(path, text);
        let (file, reports) = parse(&source);
        Arc::new(Self {
            source,
            file: Arc::new(file),
            reports,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Of {
    Part(usize, usize),
    Solid(&'static Kind),
}

#[must_use]
pub fn bundled(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix("std/")?;
    let share = share();
    share
        .parts
        .iter()
        .chain(&share.rules)
        .chain(&share.words)
        .find(|(known, _)| *known == name || known.strip_suffix(".arcl") == Some(name))
        .map(|(_, text)| *text)
}

#[must_use]
pub fn bundled_parsed(path: &str) -> Option<Arc<Parsed>> {
    static CACHE: OnceLock<RwLock<HashMap<String, Arc<Parsed>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some(hit) = cache
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(path)
    {
        return Some(Arc::clone(hit));
    }
    let text = bundled(path)?;
    let parsed = Parsed::new(path, text);
    let mut guard = cache.write().unwrap_or_else(PoisonError::into_inner);
    let entry = guard
        .entry(path.to_owned())
        .or_insert_with(|| Arc::clone(&parsed));
    Some(Arc::clone(entry))
}

#[derive(Clone, Debug)]
pub struct Loaded {
    pub source: Arc<Source>,
    pub file: Arc<File>,
    pub lost: bool,
    sees: HashMap<Box<str>, (usize, usize)>,
    sees_types: HashMap<Box<str>, (usize, usize)>,
    sees_consts: HashMap<Box<str>, (usize, usize)>,
}

impl Loaded {
    #[must_use]
    pub fn main(&self) -> Option<usize> {
        let name = self.source.name.rsplit('/').next().unwrap_or("");
        let stem = name.trim_end_matches(".arcl");
        let parts = &self.file.parts;
        parts
            .iter()
            .position(|part| part.name.text == stem)
            .or_else(|| parts.len().checked_sub(1))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub files: Vec<Loaded>,
}

pub(crate) fn shelved(part: &str) -> Vec<&'static str> {
    static INDEX: std::sync::OnceLock<HashMap<&'static str, Vec<&'static str>>> =
        std::sync::OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let mut map: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
        for (file, text) in &share().parts {
            let Some(stem) = file.strip_suffix(".arcl") else {
                continue;
            };
            let mut rest = *text;
            while let Some(pos) = rest.find("\npart ") {
                let after = &rest[pos + 6..];
                if let Some((name, tail)) = after.split_once(" {") {
                    if !name.is_empty()
                        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    {
                        let entry = map.entry(name).or_default();
                        if !entry.contains(&stem) {
                            entry.push(stem);
                        }
                    }
                    rest = tail;
                } else {
                    rest = after;
                }
            }
        }
        map
    });
    index.get(part).cloned().unwrap_or_default()
}

fn wanted(file: &File, sees: &HashMap<Box<str>, (usize, usize)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut considered = HashSet::new();
    for part in &file.parts {
        let locals = OnceCell::new();
        let local = |word: &str| {
            locals
                .get_or_init(|| {
                    part.members
                        .iter()
                        .filter_map(Member::name)
                        .map(|name| name.text.as_str())
                        .collect::<HashSet<_>>()
                })
                .contains(word)
        };

        for member in &part.members {
            let Member::Set(field) = member else { continue };
            let name = match &field.value.kind {
                ExprKind::Record { of: Some(of), .. } | ExprKind::Spread { of: Some(of), .. } => {
                    &of.text
                }
                ExprKind::Path(path) => match path.names.as_slice() {
                    [only] if only.text == field.name.text || !local(&only.text) => &only.text,
                    _ => continue,
                },
                _ => continue,
            };
            let met = sees.contains_key(name.as_str()) || !considered.insert(name.as_str());
            if met || kind(name).is_some() {
                continue;
            }
            if let [only] = shelved(name).as_slice() {
                out.push((name.clone(), format!("std/{only}.arcl")));
            }
        }
    }
    out
}

pub fn beside(file: &str, name: &str) -> String {
    if name.starts_with("std/") {
        return format!("{name}.arcl");
    }
    let folder = file.rfind('/').and_then(|at| file.get(..=at)).unwrap_or("");
    let mut steps: Vec<&str> = Vec::new();
    let joined = format!("{folder}{name}.arcl");
    for step in joined.split('/') {
        match step {
            "." => {}
            ".." if steps.last().is_some_and(|last| !["", ".."].contains(last)) => {
                steps.pop();
            }
            step => steps.push(step),
        }
    }
    steps.join("/")
}

fn moved_to(file: &str, asked: &str, shelf: Shelf<'_>) -> Option<String> {
    if !asked.starts_with('.') {
        return None;
    }
    let name = asked.rsplit('/').next()?;
    ["./", "../"]
        .iter()
        .flat_map(|up| ["", "calc/", "parts/"].map(|folder| format!("{up}{folder}{name}")))
        .find(|near| {
            near != asked && beside(file, near) != file && shelf(&beside(file, near)).is_some()
        })
}

impl Library {
    pub fn load(path: &str, reader: Reader<'_>) -> Result<Self, Vec<Report>> {
        let (library, reports) = Self::open(path, &|path| {
            bundled_parsed(path).or_else(|| reader(path).map(|text| Parsed::new(path, text)))
        });
        if reports.is_empty() {
            Ok(library)
        } else {
            Err(reports)
        }
    }

    pub fn load_with_manifest(
        path: &str,
        root: &FsPath,
        reader: Reader<'_>,
    ) -> Result<Self, Vec<Report>> {
        let manifest_path = root.join(MANIFEST_FILE);
        if !manifest_path.is_file() {
            return Self::load(path, reader);
        }
        let manifest = Manifest::load_from_dir(root)
            .map_err(|err| manifest_report(&manifest_path, err.to_string(), "fix Arc.toml"))?;
        let lock_path = root.join(LOCK_FILE);
        if lock_path.is_file() {
            let lock = Lockfile::load_from_dir(root).map_err(|err| {
                manifest_report(&lock_path, err.to_string(), "regenerate Arc.lock")
            })?;
            lock.verify_strict(&manifest, root).map_err(|err| {
                manifest_report(
                    &lock_path,
                    err.to_string(),
                    "update Arc.lock to match dependency contents",
                )
            })?;
        }
        let (library, reports) = Self::open_with_manifest(path, &manifest, root, &|target| {
            bundled_parsed(target).or_else(|| reader(target).map(|text| Parsed::new(target, text)))
        });
        if reports.is_empty() {
            Ok(library)
        } else {
            Err(reports)
        }
    }

    #[must_use]
    pub fn open(path: &str, shelf: Shelf<'_>) -> (Self, Vec<Report>) {
        Self::open_inner(path, None, shelf)
    }

    #[must_use]
    pub fn open_with_manifest(
        path: &str,
        manifest: &Manifest,
        root: &FsPath,
        shelf: Shelf<'_>,
    ) -> (Self, Vec<Report>) {
        Self::open_inner(path, Some((manifest, root)), shelf)
    }

    fn open_inner(
        path: &str,
        manifest: Option<(&Manifest, &FsPath)>,
        shelf: Shelf<'_>,
    ) -> (Self, Vec<Report>) {
        let mut library = Self::default();
        let mut reports = Vec::new();
        let mut imports = Imports {
            manifest,
            ..Imports::default()
        };
        if let Some(parsed) = shelf(path) {
            library.add(path, &parsed, shelf, &mut imports, &mut reports);
        } else {
            let source = Source::new(path, "");
            let span = arc_syntax::Span::default();
            reports.push(Report::new(
                &source,
                span,
                "this file cannot be read",
                "check the path",
            ));
        }
        (library, reports)
    }

    fn add(
        &mut self,
        path: &str,
        parsed: &Parsed,
        shelf: Shelf<'_>,
        imports: &mut Imports<'_>,
        reports: &mut Vec<Report>,
    ) -> usize {
        let source = Arc::clone(&parsed.source);
        let file = Arc::clone(&parsed.file);
        reports.extend(parsed.reports.iter().cloned());
        let mut lost = false;
        imports.enter(path);
        let mut used = Vec::with_capacity(file.uses.len());
        for import in &file.uses {
            let target = imports.resolve_target(path, &import.text);
            if let Some(index) = imports.loaded.get(&target).copied() {
                used.push(UsedImport {
                    index,
                    span: import.span,
                    items: import.items.clone(),
                    alias: import.alias.clone(),
                });
                continue;
            }
            if imports.open.contains(&target) {
                let trace = imports.cycle_trace(&target);
                reports.push(Report::new(
                    &source,
                    import.span,
                    format!("`{target}` uses this file too: {trace}"),
                    "move what both need into a third file",
                ));
                lost = true;
                continue;
            }
            if let Some(parsed) = shelf(&target) {
                let index = self.add(&target, &parsed, shelf, imports, reports);
                used.push(UsedImport {
                    index,
                    span: import.span,
                    items: import.items.clone(),
                    alias: import.alias.clone(),
                });
                continue;
            }
            lost = true;
            let moved = moved_to(path, &import.text, shelf);
            let shelf = share();
            let names = shelf
                .parts
                .iter()
                .filter_map(|(name, _)| name.strip_suffix(".arcl"));
            let word = import
                .text
                .rsplit('/')
                .next()
                .unwrap_or("")
                .trim_end_matches(".arcl");
            let renamed = shelf.moved(&target);
            let fix = match arc_syntax::nearest_within(word, names, 2) {
                _ if renamed.as_ref().is_some_and(|new| new.ends_with(".arql")) => format!(
                    "a rule file is not used here; its rules are in `{0}` now: `arc verify FILE {0}`",
                    renamed.unwrap_or_default()
                ),
                _ if renamed.is_some() => format!(
                    "its content is in `{0}` now: write `use {0}`",
                    renamed.unwrap_or_default()
                ),
                _ if moved.is_some() => format!("it is at `use {}`", moved.unwrap_or_default()),
                Some(near) => format!("did you mean `use std/{near}`?"),
                None => "check the path; `std/name` is the built-in library".to_owned(),
            };
            reports.push(Report::new(
                &source,
                import.span,
                format!("there is no file `{target}`"),
                fix,
            ));
        }
        imports.leave();
        let mut sees: HashMap<Box<str>, (usize, usize)> =
            HashMap::with_capacity(used.len() + file.parts.len());
        let mut sees_types: HashMap<Box<str>, (usize, usize)> =
            HashMap::with_capacity(file.types.len());
        let mut sees_consts: HashMap<Box<str>, (usize, usize)> =
            HashMap::with_capacity(file.consts.len());
        Binder {
            files: &self.files,
            source: &source,
            sees: &mut sees,
            sees_types: &mut sees_types,
            sees_consts: &mut sees_consts,
            reports,
            lost: &mut lost,
        }
        .bind_all(used);
        for (at, part) in file.parts.iter().enumerate() {
            insert_part(
                &self.files,
                &source,
                &mut sees,
                reports,
                &part.name.text,
                (usize::MAX, at),
                part.name.span,
            );
        }
        for (at, ty) in file.types.iter().enumerate() {
            if sees_types
                .insert(ty.name.text.clone().into(), (usize::MAX, at))
                .is_some()
            {
                reports.push(Report::new(
                    &source,
                    ty.name.span,
                    format!("type `{}` is known twice here", ty.name.text),
                    "rename one of them",
                ));
            }
        }
        for (at, item) in file.consts.iter().enumerate() {
            if sees_consts
                .insert(item.field.name.text.clone().into(), (usize::MAX, at))
                .is_some()
            {
                reports.push(Report::new(
                    &source,
                    item.field.name.span,
                    format!("constant `{}` is given twice here", item.field.name.text),
                    "rename one of them",
                ));
            }
        }
        for (name, target) in wanted(&file, &sees) {
            let known = imports.loaded.get(&target).copied();
            let other = match known {
                Some(other) => Some(other),
                None if imports.open.contains(&target) || target == path => None,
                None => shelf(&target).map(|parsed| {
                    imports.enter(path);
                    let other = self.add(&target, &parsed, shelf, imports, reports);
                    imports.leave();
                    other
                }),
            };
            let Some(other) = other else { continue };
            let at = self.files.get(other).and_then(|own| {
                own.file
                    .parts
                    .iter()
                    .position(|part| part.name.text == name && part_is_exported(&own.file, part))
            });
            if let Some(at) = at {
                sees.insert(name.into_boxed_str(), (other, at));
            }
        }
        let index = self.files.len();
        for seen in sees.values_mut().filter(|seen| seen.0 == usize::MAX) {
            seen.0 = index;
        }
        for seen in sees_types.values_mut().filter(|seen| seen.0 == usize::MAX) {
            seen.0 = index;
        }
        for seen in sees_consts.values_mut().filter(|seen| seen.0 == usize::MAX) {
            seen.0 = index;
        }
        imports.loaded.entry(source.name.clone()).or_insert(index);
        self.files.push(Loaded {
            source,
            file,
            lost,
            sees,
            sees_types,
            sees_consts,
        });
        index
    }

    #[must_use]
    pub fn find(&self, file: usize, name: &str) -> Option<(usize, usize)> {
        self.files.get(file)?.sees.get(name).copied()
    }

    #[must_use]
    pub fn find_type(&self, file: usize, name: &str) -> Option<(usize, usize)> {
        self.files.get(file)?.sees_types.get(name).copied()
    }

    #[must_use]
    pub fn find_const(&self, file: usize, name: &str) -> Option<(usize, usize)> {
        self.files.get(file)?.sees_consts.get(name).copied()
    }

    #[must_use]
    pub fn file_const(&self, (file, idx): (usize, usize)) -> Option<&arc_syntax::Const> {
        self.files.get(file)?.file.consts.get(idx)
    }

    pub fn visible_consts(&self, file: usize) -> impl Iterator<Item = &str> {
        self.files
            .get(file)
            .into_iter()
            .flat_map(|loaded| loaded.sees_consts.keys().map(AsRef::as_ref))
    }

    #[must_use]
    pub fn refinement(&self, (file, idx): (usize, usize)) -> Option<&Refinement> {
        self.files.get(file)?.file.types.get(idx)
    }

    #[must_use]
    pub fn of(&self, file: usize, name: &str) -> Option<Of> {
        self.find(file, name)
            .map(|(file, part)| Of::Part(file, part))
            .or_else(|| kind(name).map(Of::Solid))
    }

    #[must_use]
    pub fn made<'f>(
        &self,
        file: usize,
        field: &'f Field,
        has: &dyn Fn(&str) -> bool,
    ) -> Option<(&'f Name, &'f [Field])> {
        match &field.value.kind {
            ExprKind::Record {
                of: Some(of),
                fields,
            } => Some((of, fields.as_slice())),
            ExprKind::Path(path) => match path.names.as_slice() {
                [only]
                    if (only.text == field.name.text || !has(&only.text))
                        && self.of(file, &only.text).is_some() =>
                {
                    Some((only, [].as_slice()))
                }
                _ => None,
            },
            _ => None,
        }
    }

    #[must_use]
    pub fn blurred(&self, file: usize, name: &str) -> bool {
        self.files
            .get(file)
            .is_some_and(|own| own.lost || own.file.holes.iter().any(|hole| hole.has(name)))
    }

    #[must_use]
    pub fn part(&self, (file, part): (usize, usize)) -> Option<&Part> {
        self.files.get(file)?.file.parts.get(part)
    }

    pub fn visible(&self, file: usize) -> impl Iterator<Item = &str> {
        self.files
            .get(file)
            .into_iter()
            .flat_map(|loaded| loaded.sees.keys().map(AsRef::as_ref))
    }

    #[must_use]
    pub fn root(&self) -> usize {
        self.files.len().saturating_sub(1)
    }
}
