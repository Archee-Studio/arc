pub(crate) mod builtins;
pub(crate) mod call;
pub(crate) mod decls;
pub(crate) mod expr;
pub(crate) mod factored;
pub(crate) mod foreign;
pub(crate) mod inputs;
pub(crate) mod join;
pub(crate) mod ops;
pub(crate) mod part;
pub(crate) mod ports;
pub(crate) mod types;
pub(crate) mod units;
mod words;

use std::collections::{BTreeMap, BTreeSet};

use crate::air::SemVer;
use crate::eval::Program;
use crate::provenance::{Origin as ProvOrigin, ProvenanceGraph, parse_norm_ref};
use crate::syntax::{
    ContractKind, Expr, FnDecl, Origin, OriginKind, OriginTarget, PartDecl, TypeExpr, TypeParam,
};

use crate::check::error::CheckError;
use crate::check::hir::{CheckedUnit, ProvenanceEntry, ResolvedPart, SpanRecord, Ty};
use crate::check::resolve::SymbolTable;
use crate::check::teach::Lives;
use crate::check::typeck::decls::collect_symbols;
use crate::check::typeck::foreign::type_in;
use crate::check::typeck::inputs::member_names;
use crate::check::typeck::ops::{check_bool_cond, check_dim_pair, check_dim_pair_exprs};
use crate::check::typeck::ports::{check_port_decl, validate_part_connections};
use crate::check::typeck::types::resolve_type_expr_with_params;

pub(crate) struct Checker<'a> {
    pub(crate) table: &'a SymbolTable,
    pub(crate) provenance: ProvenanceGraph,
    pub(crate) prov_entries: Vec<ProvenanceEntry>,
    pub(crate) spans: Vec<SpanRecord>,
    pub(crate) type_params: BTreeSet<String>,
    pub(crate) program: Option<&'a Program>,
    pub(crate) lives: Lives<'a>,
    pub(crate) later: BTreeSet<String>,
    pub(crate) found: Vec<CheckError>,
}

impl<'a> Checker<'a> {
    fn new(table: &'a SymbolTable) -> Self {
        Self {
            table,
            provenance: ProvenanceGraph::new(),
            prov_entries: Vec::new(),
            spans: Vec::new(),
            type_params: BTreeSet::new(),
            program: None,
            lives: &|_| None,
            later: BTreeSet::new(),
            found: Vec::new(),
        }
    }

    pub(crate) fn resolve_type(&self, ty: &TypeExpr) -> Result<Ty, CheckError> {
        let own = resolve_type_expr_with_params(ty, self.table, &self.type_params);
        let Some(program) = self.program else {
            return own;
        };
        match own {
            Ok(known) if known.is_whole() => Ok(known),
            Ok(_) => Ok(type_in(program, 0, ty, &self.type_params, 0)),
            Err(CheckError::UnknownUnit { unit, span, .. } | CheckError::UnknownType { name: unit, span }) => {
                Err(self.no_such("type", &unit, &BTreeMap::new(), span))
            }
            Err(other) => Err(other),
        }
    }

    pub(crate) fn push_type_params(&mut self, params: &[TypeParam]) -> BTreeSet<String> {
        let prev = self.type_params.clone();
        for tp in params {
            self.type_params.insert(tp.name.clone());
        }
        prev
    }

    fn push_prov(
        &mut self,
        file: &str,
        label: &str,
        prov_origin: ProvOrigin,
        span: crate::syntax::Span,
    ) -> Result<(), CheckError> {
        let prov_id = self
            .provenance
            .add_node(prov_origin.clone())
            .map_err(|err| CheckError::Provenance {
                detail: err.to_string(),
                span,
            })?;
        self.prov_entries.push(ProvenanceEntry {
            file: file.to_owned(),
            label: label.to_owned(),
            origin: prov_origin,
            prov_id,
            span,
        });
        Ok(())
    }

    pub(crate) fn record_origin(
        &mut self,
        file: &str,
        label: &str,
        origin: &Origin,
        env: &BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        if let Some(ref d) = origin.digest {
            let _ = self.check_expr(file, label, d, env)?;
        }
        for m in &origin.meta {
            let _ = self.check_expr(file, label, &m.value, env)?;
        }
        let prov_origin = match (&origin.kind, &origin.target) {
            (OriginKind::Given, OriginTarget::Text(s)) => ProvOrigin::Given(s.clone()),
            (OriginKind::Given, OriginTarget::MultiText(items)) => {
                ProvOrigin::Given(items.join(", "))
            }
            (OriginKind::Measured, OriginTarget::Text(s)) => ProvOrigin::Measured {
                reading: s.clone(),
                instrument: None,
            },
            (OriginKind::Measured, OriginTarget::MultiText(items)) => ProvOrigin::Measured {
                reading: items.join(", "),
                instrument: None,
            },
            (OriginKind::Assumed, OriginTarget::Text(s)) => ProvOrigin::Assumed(s.clone()),
            (OriginKind::Assumed, OriginTarget::MultiText(items)) => {
                ProvOrigin::Assumed(items.join(", "))
            }
            (OriginKind::Per, OriginTarget::Text(s)) => {
                let norm = parse_norm_ref(s).map_err(|err| CheckError::InvalidNormRef {
                    citation: s.clone(),
                    detail: err.to_string(),
                    span: origin.span,
                })?;
                ProvOrigin::Normative(norm)
            }
            (OriginKind::Per, OriginTarget::MultiText(items)) => {
                if items.is_empty() {
                    return Err(CheckError::InvalidNormRef {
                        citation: String::new(),
                        detail: "empty normative citation list".to_owned(),
                        span: origin.span,
                    });
                }
                for s in items {
                    let norm = parse_norm_ref(s).map_err(|err| CheckError::InvalidNormRef {
                        citation: s.clone(),
                        detail: err.to_string(),
                        span: origin.span,
                    })?;
                    self.push_prov(file, label, ProvOrigin::Normative(norm), origin.span)?;
                }
                return Ok(());
            }
            (OriginKind::Per, OriginTarget::Expr(expr)) => {
                if let Some(root) = origin_root_ident(expr)
                    && !self.table.layers.contains_key(root)
                    && !self.table.imported.contains_key(root)
                    && !self.table.fns.contains_key(root)
                    && !self.table.parts.contains_key(root)
                    && !env.contains_key(root)
                {
                    return Err(CheckError::InvalidNormRef {
                        citation: root.to_owned(),
                        detail: "unknown normative reference source".to_owned(),
                        span: origin.span,
                    });
                }
                let _ = self.check_expr(file, label, expr, env)?;
                ProvOrigin::Derived
            }
            (_, OriginTarget::Expr(expr)) => {
                let _ = self.check_expr(file, label, expr, env)?;
                ProvOrigin::Derived
            }
        };
        self.push_prov(file, label, prov_origin, origin.span)
    }

    fn check_part(
        &mut self,
        file: &str,
        part: &PartDecl,
        is_pub: bool,
    ) -> Result<ResolvedPart, CheckError> {
        self.spans.push(SpanRecord {
            file: file.to_owned(),
            symbol: part.name.clone(),
            span: part.span,
        });
        let prev_tp = self.push_type_params(&part.type_params);
        let result = self.check_part_inner(file, part, is_pub);
        self.type_params = prev_tp;
        result
    }

    fn check_part_inner(
        &mut self,
        file: &str,
        part: &PartDecl,
        is_pub: bool,
    ) -> Result<ResolvedPart, CheckError> {
        let mut env = BTreeMap::new();
        let mut params = Vec::with_capacity(part.params.len());
        for p in &part.params {
            let pty = self.resolve_type(&p.ty)?;
            if let Some(ref o) = p.origin {
                self.record_origin(file, &format!("{}.{}", part.name, p.name), o, &env)?;
            }
            if let Some(ref def) = p.default {
                let dty = self.check_expr(file, &p.name, def, &env)?;
                let fits = check_dim_pair_exprs("=", &pty, &dty, None, Some(def), p.span);
                self.keep(fits)?;
            }
            env.insert(p.name.clone(), pty.clone());
            params.push((p.name.clone(), pty));
        }

        if let Some(ref o) = part.origin {
            self.record_origin(file, &part.name, o, &env)?;
        }

        let mut ports = BTreeMap::new();
        let mut child_parts = BTreeMap::new();
        self.check_layer_names(part.needs.iter().flat_map(|needs| &needs.items))?;
        self.later.clear();
        member_names(&part.members, &mut self.later);
        self.check_part_members(
            file,
            &part.name,
            &part.members,
            &mut env,
            &mut ports,
            &mut child_parts,
        )?;
        for c in &part.contracts {
            if let Some(ref o) = c.origin {
                self.record_origin(file, &part.name, o, &env)?;
            }
            let cty = self.check_expr(file, &part.name, &c.expr, &env)?;
            check_bool_cond(&cty, "require", c.span)?;
        }
        self.later.clear();
        let needs = part
            .needs
            .as_ref()
            .map(|n| n.items.iter().map(|p| p.segments.join(".")).collect())
            .unwrap_or_default();
        Ok(ResolvedPart {
            name: part.name.clone(),
            is_pub,
            params,
            needs,
            ports,
            child_parts,
            recursive: self.table.recursive_parts.contains(&part.name),
            span: part.span,
        })
    }

    pub(crate) fn check_fn(
        &mut self,
        file: &str,
        name: &str,
        decl: &FnDecl,
    ) -> Result<(), CheckError> {
        let empty = BTreeMap::new();
        self.check_fn_with_env(file, name, decl, &empty)
    }

    pub(crate) fn check_fn_with_env(
        &mut self,
        file: &str,
        name: &str,
        decl: &FnDecl,
        base_env: &BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        let prev_tp = self.push_type_params(&decl.type_params);
        let result = self.check_fn_inner(file, name, decl, base_env);
        self.type_params = prev_tp;
        result
    }

    fn check_fn_inner(
        &mut self,
        file: &str,
        name: &str,
        decl: &FnDecl,
        base_env: &BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        let mut env = base_env.clone();
        self.check_layer_names(decl.needs.iter().flat_map(|needs| &needs.items))?;
        for p in &decl.params {
            let pty = self.resolve_type(&p.ty)?;
            if let Some(ref o) = p.origin {
                self.record_origin(file, &format!("{name}.{}", p.name), o, &env)?;
            }
            if let Some(ref def) = p.default {
                let dty = self.check_expr(file, &p.name, def, &env)?;
                check_dim_pair_exprs("=", &pty, &dty, None, Some(def), p.span)?;
            }
            env.insert(p.name.clone(), pty);
        }
        if let Some(ref o) = decl.origin {
            self.record_origin(file, name, o, &env)?;
        }
        let body_ty = self.check_expr(file, name, &decl.body, &env)?;
        let ret_ty = match decl.ret_ty {
            Some(ref ret) => {
                let rty = self.resolve_type(ret)?;
                check_dim_pair("return", &rty, &body_ty, decl.body.span())?;
                rty
            }
            None => body_ty,
        };
        for c in &decl.contracts {
            if let Some(ref o) = c.origin {
                self.record_origin(file, name, o, &env)?;
            }
            match c.kind {
                ContractKind::Requires => {
                    let cty = self.check_expr(file, name, &c.expr, &env)?;
                    check_bool_cond(&cty, "require", c.span)?;
                }
                ContractKind::Ensures => {
                    let mut eenv = env.clone();
                    eenv.insert("result".to_owned(), ret_ty.clone());
                    let cty = self.check_expr(file, name, &c.expr, &eenv)?;
                    check_bool_cond(&cty, "require", c.span)?;
                }
            }
        }
        Ok(())
    }
}

fn origin_root_ident(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Ident { name, .. } => Some(name.as_str()),
        Expr::Field { target, .. } => origin_root_ident(target),
        Expr::Call { callee, .. } => origin_root_ident(callee),
        Expr::Paren { inner, .. } => origin_root_ident(inner),
        _ => None,
    }
}

pub(crate) fn faults_in(table: &SymbolTable, program: &Program, lives: Lives<'_>) -> Vec<CheckError> {
    let mut checker = Checker::new(table);
    checker.program = Some(program);
    checker.lives = lives;
    for entry in table.parts.values() {
        if let Err(fault) = checker.check_part(&entry.file, &entry.decl, entry.is_pub) {
            checker.found.push(fault);
        }
    }
    for (name, entry) in &table.fns {
        let result = checker.check_fn(&entry.file, name, &entry.decl);
        checker.found.extend(result.err());
    }
    let offers = checker.check_types_traits_layers(table);
    checker.found.extend(offers.err());
    let tests = checker.check_verif_and_tests(table);
    checker.found.extend(tests.err());
    checker.found
}

pub fn check_resolved(
    package_name: &str,
    version: SemVer,
    table: &SymbolTable,
) -> Result<CheckedUnit, CheckError> {
    let mut ports = BTreeMap::new();
    for (name, entry) in &table.ports {
        ports.insert(
            name.clone(),
            check_port_decl(package_name, &entry.decl, entry.is_pub, table)?,
        );
    }

    let mut checker = Checker::new(table);
    for (name, entry) in &table.ports {
        checker.spans.push(SpanRecord {
            file: entry.file.clone(),
            symbol: name.clone(),
            span: entry.decl.span,
        });
    }

    let mut resolved_parts = BTreeMap::new();
    for (name, entry) in &table.parts {
        resolved_parts.insert(
            name.clone(),
            checker.check_part(&entry.file, &entry.decl, entry.is_pub)?,
        );
    }
    for (name, entry) in &table.parts {
        validate_part_connections(name, &entry.decl.members, &resolved_parts, &ports, table)?;
    }

    let mut needs_set = BTreeSet::new();
    for rp in resolved_parts.values() {
        for n in &rp.needs {
            needs_set.insert(n.clone());
        }
    }

    for (name, entry) in &table.fns {
        checker.spans.push(SpanRecord {
            file: entry.file.clone(),
            symbol: name.clone(),
            span: entry.decl.span,
        });
        checker.check_fn(&entry.file, name, &entry.decl)?;
        if let Some(ref n) = entry.decl.needs {
            for item in &n.items {
                needs_set.insert(item.segments.join("."));
            }
        }
    }

    let provides = checker.check_types_traits_layers(table)?;
    checker.check_verif_and_tests(table)?;
    let symbols = collect_symbols(table, &resolved_parts, &ports)?;

    Ok(CheckedUnit {
        package: package_name.to_owned(),
        version,
        symbols,
        parts: resolved_parts,
        ports,
        needs: needs_set.into_iter().collect(),
        provides,
        provenance: checker.provenance,
        prov_entries: checker.prov_entries,
        spans: checker.spans,
    })
}
