use std::collections::BTreeMap;

use crate::front::syntax::{Expr, File, FnDecl, InvariantDecl, ItemKind, PartDecl, UseDecl, UseTarget, parse};

use crate::mid::eval::env::{LayerRef, ProgramEnv, Scope};
use crate::mid::eval::error::EvalError;
use crate::mid::eval::engine::expr::Evaluator;

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;

const ROOTS: [&str; 2] = ["std", "pkg"];
const MAX_HOPS: usize = 16;

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub modules: Vec<ProgramEnv>,
    pub paths: Vec<String>,
}

fn module_path(from: &str, segments: &[String]) -> String {
    let joined = format!("{}.arcl", segments.join("/"));
    let rooted = segments
        .first()
        .is_some_and(|first| ROOTS.contains(&first.as_str()));
    match from.rsplit_once('/') {
        Some((folder, _)) if !rooted => format!("{folder}/{joined}"),
        _ => joined,
    }
}

fn root_folder(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((folder, _)) => folder,
        None => "",
    }
}

fn rooted_path(root: &str, segments: &[String]) -> String {
    let joined = format!("{}.arcl", segments.join("/"));
    let builtin = segments
        .first()
        .is_some_and(|first| ROOTS.contains(&first.as_str()));
    if root.is_empty() || builtin {
        joined
    } else {
        format!("{root}/{joined}")
    }
}

fn wanted(from: &str, root: &str, decl: &UseDecl) -> Vec<(String, String, String, String)> {
    let segments = decl.path.segments.as_slice();
    let single = |alias: Option<&String>| {
        let Some((name, folder)) = segments.split_last() else {
            return Vec::new();
        };
        let seen = alias.unwrap_or(name).clone();
        vec![(
            module_path(from, folder),
            rooted_path(root, folder),
            name.clone(),
            seen,
        )]
    };
    match &decl.target {
        UseTarget::Plain => single(None),
        UseTarget::Alias(alias) => single(Some(alias)),
        UseTarget::Group(items) => items
            .iter()
            .map(|item| {
                let seen = item.alias.as_ref().unwrap_or(&item.name).clone();
                (
                    module_path(from, segments),
                    rooted_path(root, segments),
                    item.name.clone(),
                    seen,
                )
            })
            .collect(),
    }
}

impl Program {
    #[must_use]
    pub fn single(file: &File) -> Self {
        Self {
            modules: vec![ProgramEnv::from_file(file)],
            paths: vec![String::new()],
        }
    }

    pub fn load(path: &str, read: Reader<'_>) -> Result<Self, EvalError> {
        let mut program = Self::default();
        let mut known: BTreeMap<String, usize> = BTreeMap::new();
        let source = read(path).ok_or_else(|| EvalError::MissingFile {
            path: path.to_owned(),
        })?;
        let root = root_folder(path).to_owned();
        program.add(path, &root, &source, read, &mut known)?;
        Ok(program)
    }

    fn add(
        &mut self,
        path: &str,
        root: &str,
        source: &str,
        read: Reader<'_>,
        known: &mut BTreeMap<String, usize>,
    ) -> Result<usize, EvalError> {
        let parsed = parse(source);
        if let Some(err) = parsed.errors.first() {
            return Err(EvalError::Parse {
                message: format!("{path}: {}", err.message),
            });
        }
        let at = self.modules.len();
        let _ = known.insert(path.to_owned(), at);
        self.modules.push(ProgramEnv::from_file(&parsed.file));
        self.paths.push(path.to_owned());
        for item in &parsed.file.items {
            let ItemKind::Use(decl) = &item.kind else {
                continue;
            };
            for (from, fallback, name, seen) in wanted(path, root, decl) {
                let found = if let Some(index) = known.get(&from) {
                    Some(*index)
                } else if let Some(text) = read(&from) {
                    Some(self.add(&from, root, &text, read, known)?)
                } else if fallback != from {
                    if let Some(index) = known.get(&fallback) {
                        Some(*index)
                    } else if let Some(text) = read(&fallback) {
                        Some(self.add(&fallback, root, &text, read, known)?)
                    } else {
                        None
                    }
                } else {
                    None
                };
                let Some(module) = self.modules.get_mut(at) else {
                    continue;
                };
                match found {
                    Some(index) => {
                        let _ = module.uses.insert(seen, (index, name));
                    }
                    None => {
                        let _ = module.absent.insert(seen, from);
                    }
                }
            }
        }
        Ok(at)
    }
}

impl Evaluator {
    fn find<T: Clone>(
        &self,
        home: usize,
        name: &str,
        pick: impl Fn(&ProgramEnv, &str) -> Option<T>,
    ) -> Option<(usize, T)> {
        let mut at = home;
        let mut name = name.to_owned();
        for _ in 0..MAX_HOPS {
            let module = self.program.modules.get(at)?;
            if let Some(found) = pick(module, &name) {
                return Some((at, found));
            }
            let (next, original) = module.uses.get(&name)?.clone();
            at = next;
            name = original;
        }
        None
    }

    #[must_use]
    pub fn find_part(&self, home: usize, name: &str) -> Option<(usize, PartDecl)> {
        self.find(home, name, |module, name| module.parts.get(name).cloned())
    }

    #[must_use]
    pub fn find_fn(&self, home: usize, name: &str) -> Option<(usize, FnDecl)> {
        self.find(home, name, |module, name| module.fns.get(name).cloned())
    }

    #[must_use]
    pub fn find_invariant(&self, home: usize, name: &str) -> Option<(usize, InvariantDecl)> {
        self.find(home, name, |module, name| {
            module.invariants.get(name).cloned()
        })
    }

    pub(crate) fn has_variant(&self, home: usize, name: &str, variant: &str) -> bool {
        self.find(home, name, |module, name| {
            let found = module.enums.get(name)?;
            Some(found.variants.iter().any(|known| known == variant))
        })
        .is_some_and(|(_, found)| found)
    }

    pub(crate) fn find_layer(&self, home: usize, name: &str) -> Option<LayerRef> {
        let mut at = home;
        let mut name = name.to_owned();
        for _ in 0..MAX_HOPS {
            let module = self.program.modules.get(at)?;
            if module.layers.contains_key(&name) {
                return Some(LayerRef { home: at, name });
            }
            let (next, original) = module.uses.get(&name)?.clone();
            at = next;
            name = original;
        }
        None
    }

    pub(crate) fn active_layer(&self, scope: &Scope, name: &str) -> Option<LayerRef> {
        let layer = self.find_layer(scope.home, name)?;
        scope.active_layers.contains(&layer).then_some(layer)
    }

    pub(crate) fn layer_value(&self, layer: &LayerRef, name: &str) -> Option<Expr> {
        let module = self.program.modules.get(layer.home)?;
        module.layers.get(&layer.name)?.values.get(name).cloned()
    }

    pub(crate) fn layer_method(&self, layer: &LayerRef, name: &str) -> Option<FnDecl> {
        let module = self.program.modules.get(layer.home)?;
        module.layers.get(&layer.name)?.methods.get(name).cloned()
    }

    pub(crate) fn lookup_layer_value(&self, scope: &Scope, name: &str) -> Option<(LayerRef, Expr)> {
        let mut layers = scope.active_layers.iter().rev();
        layers.find_map(|layer| Some((layer.clone(), self.layer_value(layer, name)?)))
    }

    pub(crate) fn lookup_layer_method(&self, scope: &Scope, name: &str) -> Option<(usize, FnDecl)> {
        let mut layers = scope.active_layers.iter().rev();
        layers.find_map(|layer| Some((layer.home, self.layer_method(layer, name)?)))
    }

    pub(crate) fn unknown_call(&self, home: usize, name: &str) -> EvalError {
        let absent = self.find(home, name, |module, name| module.absent.get(name).cloned());
        match absent {
            Some((_, path)) => EvalError::MissingImport {
                name: name.to_owned(),
                path,
            },
            None => EvalError::UnknownFunction {
                name: name.to_owned(),
            },
        }
    }
}
