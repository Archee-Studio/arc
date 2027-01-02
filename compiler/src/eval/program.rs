use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use crate::syntax::{
    EnumDecl, PortDecl, Expr, File, FnDecl, ItemKind, NeedsClause, PartDecl, TypeDecl, UseDecl, UseTarget, parse,
};

use crate::eval::env::{Declared, LayerRef, ProgramEnv, Scope};
use crate::eval::error::EvalError;
use crate::eval::value::Value;
use crate::eval::engine::expr::Evaluator;

pub type Reader<'a> = &'a dyn Fn(&str) -> Option<String>;

const ROOTS: [&str; 2] = ["std", "pkg"];
const MAX_HOPS: usize = 16;

#[derive(Debug, Clone, Default)]
pub struct Program {
    pub modules: Vec<ProgramEnv>,
    pub paths: Vec<String>,
}

struct Module {
    source: String,
    own: Arc<Declared>,
    uses: Vec<UseDecl>,
}

thread_local! {
    static READ: RefCell<BTreeMap<String, Rc<Module>>> = const { RefCell::new(BTreeMap::new()) };
}

impl Module {
    fn read(path: &str, source: &str) -> Result<Rc<Self>, EvalError> {
        let known = READ.with_borrow(|all| all.get(path).filter(|one| one.source == source).cloned());
        if let Some(known) = known {
            return Ok(known);
        }
        let parsed = parse(source);
        if let Some(err) = parsed.errors.first() {
            return Err(EvalError::Parse {
                message: format!("{path}: {}", err.message),
            });
        }
        let uses = parsed.file.items.iter().filter_map(|item| match &item.kind {
            ItemKind::Use(decl) => Some(decl.clone()),
            _ => None,
        });
        let module = Rc::new(Self {
            source: source.to_owned(),
            own: Arc::new(Declared::from_file(&parsed.file)),
            uses: uses.collect(),
        });
        READ.with_borrow_mut(|all| all.insert(path.to_owned(), Rc::clone(&module)));
        Ok(module)
    }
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
        UseTarget::Group(items) => items
            .iter()
            .map(|item| {
                (
                    module_path(from, segments),
                    rooted_path(root, segments),
                    item.name.clone(),
                    item.name.clone(),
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
        let local = path.replace('\\', "/");
        program.add(&local, root_folder(&local), &source, read, &mut known)?;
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
        let module = Module::read(path, source)?;
        let at = self.modules.len();
        let _ = known.insert(path.to_owned(), at);
        self.modules.push(ProgramEnv::new(Arc::clone(&module.own)));
        self.paths.push(path.to_owned());
        for decl in &module.uses {
            for (from, fallback, name, seen) in wanted(path, root, decl) {
                let tail = fallback.strip_prefix(root).unwrap_or(&fallback).trim_start_matches('/');
                let above = Path::new(path).ancestors().skip(2).filter_map(Path::to_str);
                let above = above.map(|folder| match folder {
                    "" => tail.to_owned(),
                    folder => format!("{folder}/{tail}"),
                });
                let mut found = None;
                for place in [from.clone(), fallback.clone()].into_iter().chain(above) {
                    if let Some(index) = known.get(&place) {
                        found = Some(*index);
                    } else if let Some(text) = read(&place) {
                        found = Some(self.add(&place, root, &text, read, known)?);
                    }
                    if found.is_some() {
                        break;
                    }
                }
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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Home {
    pub module: usize,
    pub name: String,
}

impl Program {
    fn find<T>(
        &self,
        home: usize,
        name: &str,
        pick: impl Fn(&ProgramEnv, &str) -> Option<T>,
    ) -> Option<(usize, T)> {
        let mut at = home;
        let mut name = name.to_owned();
        for _ in 0..MAX_HOPS {
            let module = self.modules.get(at)?;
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
    pub fn find_type(&self, home: usize, name: &str) -> Option<(usize, TypeDecl)> {
        self.find(home, name, |module, name| module.types.get(name).cloned())
    }

    #[must_use]
    pub fn find_enum(&self, home: usize, name: &str) -> Option<(usize, EnumDecl)> {
        self.find(home, name, |module, name| module.enums.get(name).cloned())
    }

    #[must_use]
    pub fn find_port(&self, home: usize, name: &str) -> Option<(usize, PortDecl)> {
        self.find(home, name, |module, name| module.ports.get(name).cloned())
    }

    #[must_use]
    pub fn find_trait(&self, home: usize, name: &str) -> Option<Home> {
        let (module, name) = self.find(home, name, |module, name| {
            module.traits.contains_key(name).then(|| name.to_owned())
        })?;
        Some(Home { module, name })
    }

    #[must_use]
    pub fn layer_trait(&self, home: usize, name: &str) -> Option<Home> {
        let (at, offered) = self.find(home, name, |module, name| {
            Some(module.layers.get(name)?.offers.clone())
        })?;
        self.find_trait(at, &offered)
    }

    #[must_use]
    pub fn layers_for(&self, wanted: &Home) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (at, module) in self.modules.iter().enumerate() {
            for (name, layer) in &module.layers {
                if self.find_trait(at, &layer.offers).as_ref() == Some(wanted) {
                    out.push(name.clone());
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }
}

impl Evaluator {
    fn find<T>(
        &self,
        home: usize,
        name: &str,
        pick: impl Fn(&ProgramEnv, &str) -> Option<T>,
    ) -> Option<(usize, T)> {
        self.program.find(home, name, pick)
    }

    pub(crate) fn variants_of(&self, name: &str) -> Option<Vec<Value>> {
        let (_, known) = self.find(0, name, |module, name| module.enums.get(name).cloned())?;
        Some(known.variants.into_iter().map(Value::Variant).collect())
    }

    pub(crate) fn layer_offering(&self, scope: &Scope, name: &str) -> Option<LayerRef> {
        let wanted = self.program.find_trait(scope.home, name)?;
        scope
            .active_layers
            .iter()
            .rev()
            .find(|layer| self.program.layer_trait(layer.home, &layer.name).as_ref() == Some(&wanted))
            .cloned()
    }

    pub(crate) fn meet_needs(
        &self,
        scope: &Scope,
        home: usize,
        target: &str,
        needs: Option<&NeedsClause>,
    ) -> Result<(), EvalError> {
        for path in needs.into_iter().flat_map(|clause| &clause.items) {
            let Some(name) = path.segments.last() else {
                continue;
            };
            let Some(wanted) = self.program.find_trait(home, name) else {
                continue;
            };
            let met = scope.active_layers.iter().any(|layer| {
                self.program.layer_trait(layer.home, &layer.name).as_ref() == Some(&wanted)
            });
            if !met {
                return Err(EvalError::MissingLayer {
                    target: target.to_owned(),
                    wanted: wanted.name.clone(),
                    layers: self.program.layers_for(&wanted).join(", "),
                });
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn find_part(&self, home: usize, name: &str) -> Option<(usize, PartDecl)> {
        self.find(home, name, |module, name| module.parts.get(name).cloned())
    }

    #[must_use]
    pub fn find_fn(&self, home: usize, name: &str) -> Option<(usize, FnDecl)> {
        self.find(home, name, |module, name| module.fns.get(name).cloned())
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
