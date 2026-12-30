use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::sync::Arc;

use crate::syntax::{
    EnumDecl, Expr, File, FnDecl, ItemKind, LayerBinding, LayerDecl, PartDecl, PartMember, PortDecl, TraitDecl, TypeDecl,
    TypeExpr,
};

use crate::eval::error::EvalError;
use crate::eval::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvalConfig {
    pub max_depth: usize,
    pub max_steps: usize,
    pub fail_on_invariant: bool,
}

impl Default for EvalConfig {
    fn default() -> Self {
        Self {
            max_depth: 64,
            max_steps: 2_000_000,
            fail_on_invariant: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LayerEntry {
    pub offers: String,
    pub values: BTreeMap<String, Expr>,
    pub methods: BTreeMap<String, FnDecl>,
}

#[derive(Debug, Clone)]
pub struct ProgramEnv {
    pub uses: BTreeMap<String, (usize, String)>,
    pub absent: BTreeMap<String, String>,
    own: Arc<Declared>,
}

impl Deref for ProgramEnv {
    type Target = Declared;

    fn deref(&self) -> &Declared {
        &self.own
    }
}

impl ProgramEnv {
    pub fn new(own: Arc<Declared>) -> Self {
        Self {
            uses: BTreeMap::new(),
            absent: BTreeMap::new(),
            own,
        }
    }

    pub fn from_file(file: &File) -> Self {
        Self::new(Arc::new(Declared::from_file(file)))
    }
}

#[derive(Debug, Clone)]
pub struct Declared {
    pub parts: BTreeMap<String, PartDecl>,
    pub fns: BTreeMap<String, FnDecl>,
    pub layers: BTreeMap<String, LayerEntry>,
    pub enums: BTreeMap<String, EnumDecl>,
    pub traits: BTreeMap<String, TraitDecl>,
    pub types: BTreeMap<String, TypeDecl>,
    pub ports: BTreeMap<String, PortDecl>,
    pub hidden: BTreeSet<String>,
}

impl Declared {
    pub fn from_file(file: &File) -> Self {
        let mut parts = BTreeMap::new();
        let mut fns = BTreeMap::new();
        let mut layers = BTreeMap::new();
        let mut enums = BTreeMap::new();
        let mut traits = BTreeMap::new();
        let mut types = BTreeMap::new();
        let mut ports = BTreeMap::new();
        let mut hidden = BTreeSet::new();

        for item in &file.items {
            if !item.is_pub() {
                hidden.extend(item.kind.name().map(str::to_owned));
            }
            match &item.kind {
                ItemKind::Part(decl) => {
                    let _ = parts.insert(decl.name.clone(), with_header_rules(decl));
                }
                ItemKind::Fn(decl) => {
                    let _ = fns.insert(decl.name.clone(), decl.clone());
                }
                ItemKind::Layer(decl) => {
                    let entry = build_layer_entry(decl);
                    let _ = layers.insert(decl.name.clone(), entry);
                }
                ItemKind::Trait(decl) => {
                    let _ = traits.insert(decl.name.clone(), decl.clone());
                }
                ItemKind::Enum(decl) => {
                    let _ = enums.insert(decl.name.clone(), decl.clone());
                }
                ItemKind::Type(decl) => {
                    let _ = types.insert(decl.name.clone(), decl.clone());
                }
                ItemKind::Port(decl) => {
                    let _ = ports.insert(decl.name.clone(), decl.clone());
                }
                ItemKind::Use(_)
                | ItemKind::Package(_)
                | ItemKind::Workspace(_)
                | ItemKind::Test(_) => {}
            }
        }

        Self {
            parts,
            fns,
            layers,
            enums,
            traits,
            types,
            ports,
            hidden,
        }
    }
}

fn with_header_rules(decl: &PartDecl) -> PartDecl {
    let mut whole = decl.clone();
    let header = decl.contracts.iter().map(|rule| PartMember::Require {
        expr: rule.expr.clone(),
        origin: rule.origin.clone(),
        message: rule.message.clone(),
        span: rule.span,
    });
    whole.members.splice(0..0, header).for_each(drop);
    whole
}

fn build_layer_entry(decl: &LayerDecl) -> LayerEntry {
    let mut values = BTreeMap::new();
    let mut methods = BTreeMap::new();
    for binding in &decl.bindings {
        match binding {
            LayerBinding::Value { name, value, .. } => {
                let _ = values.insert(name.clone(), value.clone());
            }
            LayerBinding::Method { decl: fn_decl, .. } => {
                let _ = methods.insert(fn_decl.name.clone(), fn_decl.as_ref().clone());
            }
        }
    }
    LayerEntry {
        offers: decl.trait_path.segments.last().cloned().unwrap_or_default(),
        values,
        methods,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerRef {
    pub home: usize,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Unknown {
    pub ty: TypeExpr,
    pub domain: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct Scope {
    pub home: usize,
    pub locals: BTreeMap<String, Value>,
    pub lazy: BTreeMap<String, Expr>,
    pub origins: BTreeMap<String, String>,
    pub memo: BTreeMap<String, Value>,
    pub visiting: BTreeSet<String>,
    pub active_layers: Vec<LayerRef>,
    pub given_layers: usize,
    pub unknowns: BTreeMap<String, Unknown>,
    pub path: String,
    pub depth: usize,
    pub next_child_hint: Option<String>,
}

impl Scope {
    #[must_use]
    pub fn root(path: String) -> Self {
        Self {
            home: 0,
            locals: BTreeMap::new(),
            lazy: BTreeMap::new(),
            origins: BTreeMap::new(),
            memo: BTreeMap::new(),
            visiting: BTreeSet::new(),
            active_layers: Vec::new(),
            given_layers: 0,
            unknowns: BTreeMap::new(),
            path,
            depth: 0,
            next_child_hint: None,
        }
    }

    #[must_use]
    pub fn child_call(&self, home: usize, path: String, depth: usize) -> Self {
        Self {
            home,
            locals: BTreeMap::new(),
            lazy: BTreeMap::new(),
            origins: BTreeMap::new(),
            memo: BTreeMap::new(),
            visiting: BTreeSet::new(),
            active_layers: self.active_layers.clone(),
            given_layers: self.active_layers.len(),
            unknowns: BTreeMap::new(),
            path,
            depth,
            next_child_hint: None,
        }
    }

    pub fn insert_lazy(&mut self, name: String, expr: Expr) -> Result<(), EvalError> {
        if self.lazy.contains_key(&name) || self.locals.contains_key(&name) {
            return Err(EvalError::DuplicateBinding { name });
        }
        let _ = self.lazy.insert(name, expr);
        Ok(())
    }

    pub(crate) fn pin_layer(&mut self, target: &LayerRef) {
        if let Some(pos) = self.active_layers.iter().rposition(|layer| layer == target) {
            let layer = self.active_layers.remove(pos);
            self.active_layers.push(layer);
        } else {
            self.active_layers.push(target.clone());
        }
    }
}
