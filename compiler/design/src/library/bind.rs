use std::collections::{HashMap, HashSet};
use std::path::Path as FsPath;

use arc_syntax::{Const, File, Name, Part, Report, Source, Span};

use super::{Loaded, beside};
use crate::manifest::Manifest;

#[must_use]
pub fn part_is_exported(file: &File, part: &Part) -> bool {
    if part.name.text.starts_with('_') {
        return false;
    }
    if file.parts.iter().any(|item| item.exported) {
        part.exported
    } else {
        true
    }
}

#[must_use]
pub fn const_is_exported(file: &File, item: &Const) -> bool {
    if item.field.name.text.starts_with('_') {
        return false;
    }
    if file.consts.iter().any(|other| other.exported) {
        item.exported
    } else {
        true
    }
}

#[derive(Default)]
pub(super) struct Imports<'m> {
    pub(super) open: HashSet<String>,
    pub(super) stack: Vec<String>,
    pub(super) loaded: HashMap<String, usize>,
    pub(super) manifest: Option<(&'m Manifest, &'m FsPath)>,
}

impl Imports<'_> {
    pub(super) fn enter(&mut self, path: &str) {
        self.open.insert(path.to_owned());
        self.stack.push(path.to_owned());
    }

    pub(super) fn leave(&mut self) {
        if let Some(path) = self.stack.pop() {
            self.open.remove(&path);
        }
    }

    pub(super) fn cycle_trace(&self, target: &str) -> String {
        let start = self
            .stack
            .iter()
            .position(|entry| entry == target)
            .unwrap_or(0);
        let mut steps: Vec<&str> = self
            .stack
            .get(start..)
            .unwrap_or_default()
            .iter()
            .map(String::as_str)
            .collect();
        steps.push(target);
        steps.join(" -> ")
    }

    pub(super) fn resolve_target(&self, file: &str, name: &str) -> String {
        if name.starts_with("std/") || name.starts_with("./") || name.starts_with("../") {
            return beside(file, name);
        }
        if let Some((manifest, root)) = self.manifest
            && let Some(resolved) = manifest.resolve_use_key(root, name)
        {
            return resolved;
        }
        beside(file, name)
    }
}

pub(super) struct UsedImport {
    pub(super) index: usize,
    pub(super) span: Span,
    pub(super) items: Option<Vec<Name>>,
    pub(super) alias: Option<Name>,
}

pub(super) fn manifest_report(path: &FsPath, message: String, fix: &str) -> Vec<Report> {
    let source = Source::new(path.to_string_lossy(), "");
    vec![Report::new(&source, Span::default(), message, fix)]
}

pub(super) fn insert_part(
    files: &[Loaded],
    source: &Source,
    sees: &mut HashMap<Box<str>, (usize, usize)>,
    reports: &mut Vec<Report>,
    name: &str,
    target: (usize, usize),
    span: Span,
) {
    if let Some(prev) = sees.get(name).copied() {
        if prev == target {
            return;
        }
        let file_of = |idx: usize| {
            if idx == usize::MAX {
                source.name.as_str()
            } else {
                files
                    .get(idx)
                    .map_or("", |loaded| loaded.source.name.as_str())
            }
        };
        let first_file = file_of(prev.0);
        let second_file = file_of(target.0);
        let (message, fix) = if first_file != second_file {
            (
                format!("part `{name}` is brought in from both `{first_file}` and `{second_file}`"),
                "import selectively with `{ ... }` or alias one with `as`",
            )
        } else {
            (
                format!("part `{name}` is known twice in `{second_file}`"),
                "rename one of them",
            )
        };
        reports.push(Report::new(source, span, message, fix));
        return;
    }
    sees.insert(name.into(), target);
}

pub(super) struct Binder<'a> {
    pub(super) files: &'a [Loaded],
    pub(super) source: &'a Source,
    pub(super) sees: &'a mut HashMap<Box<str>, (usize, usize)>,
    pub(super) sees_types: &'a mut HashMap<Box<str>, (usize, usize)>,
    pub(super) sees_consts: &'a mut HashMap<Box<str>, (usize, usize)>,
    pub(super) reports: &'a mut Vec<Report>,
    pub(super) lost: &'a mut bool,
}

impl Binder<'_> {
    pub(super) fn bind_all(&mut self, used: Vec<UsedImport>) {
        for item in used {
            let Some(loaded) = self.files.get(item.index) else {
                continue;
            };
            if let Some(names) = item.items {
                self.bind_selective(loaded, item.index, names);
            } else if let Some(alias) = item.alias {
                for (at, part) in loaded.file.parts.iter().enumerate() {
                    if part_is_exported(&loaded.file, part) {
                        let qualified = format!("{}.{}", alias.text, part.name.text);
                        insert_part(
                            self.files,
                            self.source,
                            self.sees,
                            self.reports,
                            &qualified,
                            (item.index, at),
                            alias.span,
                        );
                    }
                }
                for (at, c) in loaded.file.consts.iter().enumerate() {
                    if const_is_exported(&loaded.file, c) {
                        let qualified = format!("{}.{}", alias.text, c.field.name.text);
                        self.sees_consts
                            .entry(qualified.into_boxed_str())
                            .or_insert((item.index, at));
                    }
                }
            } else {
                for (at, part) in loaded.file.parts.iter().enumerate() {
                    if part_is_exported(&loaded.file, part) {
                        insert_part(
                            self.files,
                            self.source,
                            self.sees,
                            self.reports,
                            &part.name.text,
                            (item.index, at),
                            item.span,
                        );
                    }
                }
                for (at, ty) in loaded.file.types.iter().enumerate() {
                    self.sees_types
                        .entry(ty.name.text.clone().into())
                        .or_insert((item.index, at));
                }
                for (at, c) in loaded.file.consts.iter().enumerate() {
                    if const_is_exported(&loaded.file, c) {
                        self.sees_consts
                            .entry(c.field.name.text.clone().into())
                            .or_insert((item.index, at));
                    }
                }
            }
        }
    }

    fn bind_selective(&mut self, loaded: &Loaded, index: usize, names: Vec<Name>) {
        for wanted_name in names {
            let found_part = loaded
                .file
                .parts
                .iter()
                .enumerate()
                .find(|(_, part)| part.name.text == wanted_name.text);
            if let Some((at, part)) = found_part {
                if part_is_exported(&loaded.file, part) {
                    insert_part(
                        self.files,
                        self.source,
                        self.sees,
                        self.reports,
                        &part.name.text,
                        (index, at),
                        wanted_name.span,
                    );
                } else {
                    *self.lost = true;
                    self.reports.push(Report::new(
                        self.source,
                        wanted_name.span,
                        format!(
                            "part `{}` in `{}` is private",
                            wanted_name.text, loaded.source.name
                        ),
                        format!(
                            "mark it `export part {}` in `{}`",
                            wanted_name.text, loaded.source.name
                        ),
                    ));
                }
                continue;
            }
            let found_const = loaded
                .file
                .consts
                .iter()
                .enumerate()
                .find(|(_, item)| item.field.name.text == wanted_name.text);
            if let Some((at, item)) = found_const {
                if const_is_exported(&loaded.file, item) {
                    self.sees_consts
                        .entry(item.field.name.text.clone().into())
                        .or_insert((index, at));
                } else {
                    *self.lost = true;
                    self.reports.push(Report::new(
                        self.source,
                        wanted_name.span,
                        format!(
                            "constant `{}` in `{}` is private",
                            wanted_name.text, loaded.source.name
                        ),
                        format!(
                            "mark it `export let {}` in `{}`",
                            wanted_name.text, loaded.source.name
                        ),
                    ));
                }
                continue;
            }
            *self.lost = true;
            let exported = loaded
                .file
                .parts
                .iter()
                .filter(|part| part_is_exported(&loaded.file, part))
                .map(|part| part.name.text.as_str())
                .chain(
                    loaded
                        .file
                        .consts
                        .iter()
                        .filter(|item| const_is_exported(&loaded.file, item))
                        .map(|item| item.field.name.text.as_str()),
                );
            let fix = arc_syntax::nearest_within(&wanted_name.text, exported, 2).map_or_else(
                || "check the imported name".to_owned(),
                |near| format!("did you mean `{near}`?"),
            );
            let noun = if loaded.file.consts.is_empty() {
                "part"
            } else {
                "part or constant"
            };
            self.reports.push(Report::new(
                self.source,
                wanted_name.span,
                format!(
                    "`{}` has no {noun} `{}`",
                    loaded.source.name, wanted_name.text
                ),
                fix,
            ));
        }
    }
}
