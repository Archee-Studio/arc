use std::collections::BTreeMap;

use crate::syntax::{
    Contract, FnDecl, Item, ItemKind, LayerBinding, Param, Span as SyntaxSpan, TokenKind,
    TraitField, TypeExpr, lex, parse,
};
use arc_sys::io::{Diagnostic, Fix, Span as DiagSpan};

use crate::lint::rule::{LintConfig, LintReport, LintRuleId};

pub(crate) struct BindingEntry {
    pub(crate) name: String,
    pub(crate) span: SyntaxSpan,
    pub(crate) used: bool,
}

pub(crate) struct SolveEntry {
    pub(crate) name: String,
    pub(crate) span: SyntaxSpan,
    pub(crate) ty_end: u32,
    pub(crate) has_domain: bool,
    pub(crate) constrained: bool,
}

pub(crate) struct LintCtx<'a> {
    pub(crate) file_name: &'a str,
    pub(crate) source: &'a str,
    config: &'a LintConfig,
    report: LintReport,
    pub(crate) seen_editions: BTreeMap<(String, String), (String, String, String)>,
}

impl<'a> LintCtx<'a> {
    pub(crate) fn new(file_name: &'a str, source: &'a str, config: &'a LintConfig) -> Self {
        Self {
            file_name,
            source,
            config,
            report: LintReport::new(),
            seen_editions: BTreeMap::new(),
        }
    }

    pub(crate) fn diag_span(&self, span: SyntaxSpan) -> DiagSpan {
        let (line, col) = span.line_col(self.source);
        let start = usize::try_from(span.start).unwrap_or(self.source.len());
        let end = usize::try_from(span.end).unwrap_or(self.source.len());
        DiagSpan::new(self.file_name, start, end, line, col)
    }

    pub(crate) fn source_slice(&self, span: SyntaxSpan) -> &str {
        span.slice(self.source)
    }

    pub(crate) fn emit(
        &mut self,
        rule: LintRuleId,
        span: SyntaxSpan,
        message: String,
        fix: Option<Fix>,
    ) {
        let Some(severity) = self.config.effective_severity(rule) else {
            return;
        };
        let mut diag = Diagnostic::new(severity, rule.code(), message)
            .with_span(self.diag_span(span));
        if let Some(f) = fix {
            diag = diag.with_fix(f);
        }
        self.report.push(rule, diag);
    }

    pub(crate) fn check_params(&mut self, params: &[Param]) {
        for param in params {
            if let Some(default) = &param.default {
                self.visit_expr(default);
            }
            if let Some(origin) = &param.origin {
                self.check_origin(origin);
            }
        }
    }

    pub(crate) fn check_contracts(&mut self, contracts: &[Contract]) {
        for contract in contracts {
            self.visit_expr(&contract.expr);
            if let Some(origin) = &contract.origin {
                self.check_origin(origin);
            }
        }
    }

    fn visit_item(&mut self, item: &Item) {
        let _ = item.is_pub();
        for attr in &item.attrs {
            for arg in &attr.args {
                self.visit_expr(&arg.value);
            }
        }
        match &item.kind {
            ItemKind::Part(part) => self.visit_part(part),
            ItemKind::Fn(decl) => self.visit_fn(decl),
            ItemKind::Test(test) => self.visit_test_decl(test),
            ItemKind::Layer(layer) => {
                if let Some(origin) = &layer.origin {
                    self.check_origin(origin);
                }
                for binding in &layer.bindings {
                    match binding {
                        LayerBinding::Value { value, .. } => self.visit_expr(value),
                        LayerBinding::Method { decl, .. } => self.visit_fn(decl),
                    }
                }
            }
            ItemKind::Trait(tr) => {
                if let Some(origin) = &tr.origin {
                    self.check_origin(origin);
                }
                for field in &tr.fields {
                    match field {
                        TraitField::Method {
                            params,
                            default_body,
                            ..
                        } => {
                            self.check_params(params);
                            if let Some(body) = default_body {
                                self.visit_expr(body);
                            }
                        }
                        TraitField::AssocType { .. } | TraitField::Field { .. } => {}
                    }
                }
            }
            ItemKind::Type(ty) => {
                if let Some(refinement) = &ty.refinement {
                    self.visit_expr(refinement);
                }
            }
            ItemKind::Port(port) => {
                for field in &port.fields {
                    if let Some(default) = &field.default {
                        self.visit_expr(default);
                    }
                }
            }
            ItemKind::Package(manifest) | ItemKind::Workspace(manifest) => {
                for field in &manifest.fields {
                    self.visit_expr(&field.value);
                }
                for pin in &manifest.standards {
                    self.visit_expr(&pin.edition);
                }
                for view in &manifest.views {
                    for field in &view.fields {
                        self.visit_expr(&field.value);
                    }
                }
            }
            ItemKind::Use(_) | ItemKind::Enum(_) => {}
        }
    }

    fn visit_fn(&mut self, decl: &FnDecl) {
        self.check_params(&decl.params);
        self.check_contracts(&decl.contracts);
        if let Some(origin) = &decl.origin {
            self.check_origin(origin);
        }
        if decl.ret_ty.as_ref().is_some_and(gives_bool) {
            self.check_empty_rule(&decl.body, decl.span);
        }
        self.visit_expr(&decl.body);
    }

    pub(crate) fn finish_solves(
        &mut self,
        mut solves: Vec<SolveEntry>,
        constraint_refs: &[String],
    ) {
        for solve in &mut solves {
            solve.constrained = constraint_refs.iter().any(|r| r == &solve.name);
        }
        for solve in solves {
            match (solve.has_domain, solve.constrained) {
                (true, true) => {}
                (false, false) => {
                    let ty_end = solve.ty_end.clamp(solve.span.start, solve.span.end);
                    let before_ty = self.source_slice(SyntaxSpan::new(solve.span.start, ty_end));
                    let after_ty = self.source_slice(SyntaxSpan::new(ty_end, solve.span.end));
                    let fix = Fix::new(
                        self.diag_span(solve.span),
                        format!("{before_ty} in 0..1{after_ty}\nrequire {} == 0", solve.name),
                        "add a domain bound (`in lo..hi`) and a `require` that names it",
                    );
                    self.emit(
                        LintRuleId::UnconstrainedSolveVar,
                        solve.span,
                        format!(
                            "unknown `{}` has no domain bound and no `require` that names it",
                            solve.name
                        ),
                        Some(fix),
                    );
                }
                (false, true) => {
                    let ty_end = solve.ty_end.clamp(solve.span.start, solve.span.end);
                    let insert_span = SyntaxSpan::new(ty_end, ty_end);
                    let fix = Fix::new(
                        self.diag_span(insert_span),
                        " in 0..1",
                        "add an explicit domain bound (`in lo..hi`) to the unknown",
                    );
                    self.emit(
                        LintRuleId::UnconstrainedSolveVar,
                        solve.span,
                        format!(
                            "unknown `{}` has no domain bound (`in lo..hi`)",
                            solve.name
                        ),
                        Some(fix),
                    );
                }
                (true, false) => {
                    let fix = Fix::new(
                        self.diag_span(solve.span),
                        format!("{}\nrequire {} == 0", self.source_slice(solve.span), solve.name),
                        "constrain the unknown with a `require`",
                    );
                    self.emit(
                        LintRuleId::UnconstrainedSolveVar,
                        solve.span,
                        format!(
                            "unknown `{}` is not named by any `require`",
                            solve.name
                        ),
                        Some(fix),
                    );
                }
            }
        }
    }

    pub(crate) fn finish_unused_bindings(&mut self, bindings: Vec<BindingEntry>) {
        for entry in bindings {
            if entry.used
                || entry.name.starts_with('_')
                || matches!(
                    entry.name.as_str(),
                    "name"
                        | "material"
                        | "paper"
                        | "about"
                        | "cad"
                        | "density"
                        | "source"
                        | "title"
                        | "notes"
                        | "table"
                        | "tables"
                )
            {
                continue;
            }
            let ident_span = find_binding_ident_span(self.source, entry.span, &entry.name);
            let fix = Fix::new(
                self.diag_span(ident_span),
                format!("_{}", entry.name),
                "prefix intentionally unused binding with `_` or remove it",
            );
            self.emit(
                LintRuleId::UnusedPrivateBinding,
                ident_span,
                format!("private binding `{}` is never referenced", entry.name),
                Some(fix),
            );
        }
    }
}

fn find_binding_ident_span(source: &str, decl_span: SyntaxSpan, name: &str) -> SyntaxSpan {
    let slice = decl_span.slice(source);
    let tokens: Vec<_> = lex(slice)
        .into_iter()
        .filter(|tok| !tok.kind.is_trivia() && tok.kind != TokenKind::Eof)
        .collect();
    let mut start_idx = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        if tok.kind == TokenKind::Assign {
            break;
        }
        if tok.kind == TokenKind::Let {
            start_idx = idx.saturating_add(1);
            break;
        }
    }
    let mut brace_depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate().skip(start_idx) {
        match tok.kind {
            TokenKind::LBrace => brace_depth = brace_depth.saturating_add(1),
            TokenKind::RBrace => brace_depth = brace_depth.saturating_sub(1),
            TokenKind::Assign if brace_depth == 0 => break,
            TokenKind::Ident if tok.span.slice(slice) == name => {
                let is_field_label = brace_depth > 0
                    && tokens
                        .get(idx.saturating_add(1))
                        .is_some_and(|next| next.kind == TokenKind::Colon);
                if !is_field_label {
                    return SyntaxSpan::new(
                        decl_span.start.saturating_add(tok.span.start),
                        decl_span.start.saturating_add(tok.span.end),
                    );
                }
            }
            _ => {}
        }
    }
    decl_span
}

pub(crate) fn mark_used(scopes: &mut [Vec<BindingEntry>], refs: &[&str]) {
    for name in refs {
        for scope in scopes.iter_mut().rev() {
            if let Some(entry) = scope.iter_mut().rev().find(|b| b.name == *name) {
                entry.used = true;
                break;
            }
        }
    }
}

pub fn lint_file(source: &str, config: &LintConfig) -> LintReport {
    lint_named_file("<memory>.arcl", source, config)
}

pub fn lint_named_file(file_name: &str, source: &str, config: &LintConfig) -> LintReport {
    let parsed = parse(source);
    let mut ctx = LintCtx::new(file_name, source, config);
    ctx.report.parse_error_count = parsed.errors.len();

    for item in &parsed.file.items {
        ctx.visit_item(item);
    }

    ctx.report
}

fn gives_bool(ty: &TypeExpr) -> bool {
    matches!(ty, TypeExpr::Path { path, .. } if path.segments.last().is_some_and(|name| name == "Bool"))
}
