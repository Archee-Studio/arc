pub(crate) mod refs;

use std::collections::{BTreeMap, BTreeSet};

use crate::front::syntax::{
    EnumDecl, File, FnDecl, InvariantDecl, ItemKind, LayerDecl, ManifestDecl, PartDecl, Path,
    PortDecl, PropDecl, Span, SpecDecl, TestDecl, TraitDecl, TypeDecl, UnitDecl, UseTarget,
};

use crate::front::check::error::CheckError;
use crate::front::check::resolve::refs::validate_references;
use crate::front::check::termination::{check_mutual_recursion, check_part_termination};

#[derive(Debug, Clone)]
pub struct DeclRef<T> {
    pub file: String,
    pub is_pub: bool,
    pub decl: T,
}

#[derive(Debug, Default)]
pub struct SymbolTable {
    pub units: BTreeMap<String, DeclRef<UnitDecl>>,
    pub parts: BTreeMap<String, DeclRef<PartDecl>>,
    pub ports: BTreeMap<String, DeclRef<PortDecl>>,
    pub fns: BTreeMap<String, DeclRef<FnDecl>>,
    pub types: BTreeMap<String, DeclRef<TypeDecl>>,
    pub enums: BTreeMap<String, DeclRef<EnumDecl>>,
    pub traits: BTreeMap<String, DeclRef<TraitDecl>>,
    pub layers: BTreeMap<String, DeclRef<LayerDecl>>,
    pub invariants: BTreeMap<String, DeclRef<InvariantDecl>>,
    pub props: BTreeMap<String, DeclRef<PropDecl>>,
    pub specs: BTreeMap<String, DeclRef<SpecDecl>>,
    pub tests: Vec<(String, TestDecl)>,
    pub packages: Vec<(String, ManifestDecl)>,
    pub imported: BTreeMap<String, Span>,
    pub import_aliases: BTreeMap<String, String>,
    pub decl_spans: BTreeMap<String, Span>,
    pub recursive_parts: BTreeSet<String>,
}

impl SymbolTable {
    fn register_name(&mut self, name: &str, span: Span) -> Result<(), CheckError> {
        if let Some(&first) = self.decl_spans.get(name) {
            return Err(CheckError::DuplicateSymbol {
                name: name.to_owned(),
                first,
                second: span,
            });
        }
        self.decl_spans.insert(name.to_owned(), span);
        Ok(())
    }

    fn contains_path(&self, path: &Path, map_has: impl Fn(&str) -> bool) -> bool {
        let Some(head) = path.segments.first() else {
            return false;
        };
        let last = path.segments.last().unwrap_or(head);
        map_has(last) || self.imported.contains_key(head) || self.imported.contains_key(last)
    }

    #[must_use]
    pub fn has_trait_or_import(&self, path: &Path) -> bool {
        self.contains_path(path, |n| self.traits.contains_key(n))
    }

    #[must_use]
    pub fn has_layer_or_import(&self, path: &Path) -> bool {
        self.contains_path(path, |n| self.layers.contains_key(n))
    }

    #[must_use]
    pub fn has_port_or_import(&self, path: &Path) -> bool {
        self.contains_path(path, |n| self.ports.contains_key(n))
    }

    #[must_use]
    pub fn lookup_invariant(&self, name: &str) -> Option<&DeclRef<InvariantDecl>> {
        let mut cur = name;
        for _ in 0..16 {
            if let Some(found) = self.invariants.get(cur) {
                return Some(found);
            }
            cur = self.import_aliases.get(cur)?.as_str();
        }
        None
    }

    #[must_use]
    pub fn is_known_constructible(&self, path: &Path) -> bool {
        self.contains_path(path, |n| {
            self.parts.contains_key(n)
                || self.ports.contains_key(n)
                || self.types.contains_key(n)
                || self.layers.contains_key(n)
                || self.enums.contains_key(n)
        })
    }
}

pub fn resolve_files(files: &[(String, File)]) -> Result<SymbolTable, CheckError> {
    let mut table = SymbolTable::default();
    for (file_name, file) in files {
        for item in &file.items {
            let f = file_name.clone();
            let p = item.is_pub();
            match &item.kind {
                ItemKind::Use(u) => match &u.target {
                    UseTarget::Plain => {
                        if let Some(last) = u.path.segments.last() {
                            table.imported.insert(last.clone(), u.span);
                        }
                    }
                    UseTarget::Alias(alias) => {
                        table.imported.insert(alias.clone(), u.span);
                        if let Some(last) = u.path.segments.last()
                            && alias != last
                        {
                            table.import_aliases.insert(alias.clone(), last.clone());
                        }
                    }
                    UseTarget::Group(items) => {
                        for it in items {
                            let key = it.alias.as_ref().unwrap_or(&it.name);
                            table.imported.insert(key.clone(), it.span);
                            if let Some(alias) = &it.alias
                                && alias != &it.name
                            {
                                table
                                    .import_aliases
                                    .insert(alias.clone(), it.name.clone());
                            }
                        }
                    }
                },
                ItemKind::Package(m) => table.packages.push((f, m.clone())),
                ItemKind::Workspace(_) => {}
                ItemKind::Unit(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.units.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Part(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.parts.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Port(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.ports.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Fn(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.fns.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Type(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.types.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Enum(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.enums.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Trait(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.traits.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Layer(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.layers.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Invariant(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.invariants.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Prop(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.props.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Spec(d) => {
                    table.register_name(&d.name, d.span)?;
                    table.specs.insert(
                        d.name.clone(),
                        DeclRef {
                            file: f,
                            is_pub: p,
                            decl: d.clone(),
                        },
                    );
                }
                ItemKind::Test(d) => table.tests.push((f, d.clone())),
            }
        }
    }

    validate_references(&table)?;
    let part_names: Vec<String> = table.parts.keys().cloned().collect();
    let mut call_edges = Vec::new();
    for part_name in part_names {
        let Some(entry) = table.parts.get(&part_name).cloned() else {
            continue;
        };
        if check_part_termination(&entry.decl, &table, &mut call_edges)? {
            table.recursive_parts.insert(part_name);
        }
    }
    check_mutual_recursion(&call_edges)?;
    Ok(table)
}
