pub mod dead;
pub mod enums;
pub mod hints;
pub mod materials;
pub mod names;
pub mod refine;

use arc_syntax::{Expr, ExprKind, File, Member, Pattern, RecordItem, Source};
use serde::{Deserialize, Serialize};

use crate::library::{Library, bundled_parsed};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LintCode {
    UndefinedName,
    InvalidEnum,
    UnknownMaterial,
    NonExhaustiveMatch,
    RefinementViolation,
    ShadowedBinding,
    ShadowedImport,
    UnusedImport,
    UnusedLet,
    UnusedKnob,
    DeadWhen,
    DeprecatedSyntax,
    UnknownHintKey,
    ReservedShadow,
}

impl LintCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UndefinedName => "undefined_name",
            Self::InvalidEnum => "invalid_enum",
            Self::UnknownMaterial => "unknown_material",
            Self::NonExhaustiveMatch => "non_exhaustive_match",
            Self::RefinementViolation => "refinement_violation",
            Self::ShadowedBinding => "shadowed_binding",
            Self::ShadowedImport => "shadowed_import",
            Self::UnusedImport => "unused_import",
            Self::UnusedLet => "unused_let",
            Self::UnusedKnob => "unused_knob",
            Self::DeadWhen => "dead_when",
            Self::DeprecatedSyntax => "deprecated_syntax",
            Self::UnknownHintKey => "unknown_hint_key",
            Self::ReservedShadow => "reserved_shadow",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintFinding {
    pub code: LintCode,
    pub severity: Severity,
    pub file: String,
    pub line: usize,
    pub at: String,
    pub message: String,
    pub fix: String,
}

pub(crate) fn line_at(text: &str, offset: usize) -> usize {
    text.get(..offset)
        .map_or(1, |prefix| prefix.matches('\n').count() + 1)
}

pub(crate) fn has_free_path(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Path(_) | ExprKind::Anchor(_) | ExprKind::Hole => true,
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            items.iter().any(has_free_path)
        }
        ExprKind::Record { fields, .. } => fields.iter().any(|f| has_free_path(&f.value)),
        ExprKind::Spread { items, .. } => items.iter().any(|item| match item {
            RecordItem::Spread(e) => has_free_path(e),
            RecordItem::Field(f) => has_free_path(&f.value),
        }),
        ExprKind::Negate(e)
        | ExprKind::Not(e)
        | ExprKind::Convert { value: e, .. }
        | ExprKind::HolePick { domain: e } => has_free_path(e),
        ExprKind::Binary(_, a, b)
        | ExprKind::Coalesce(a, b)
        | ExprKind::In {
            value: a,
            target: b,
        }
        | ExprKind::With { scope: a, body: b } => has_free_path(a) || has_free_path(b),
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => has_free_path(nominal) || has_free_path(upper) || (!symmetric && has_free_path(lower)),
        ExprKind::Comp { body, clauses } => {
            has_free_path(body)
                || clauses
                    .iter()
                    .any(|c| has_free_path(&c.iter) || c.guards.iter().any(has_free_path))
        }
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(has_free_path) || end.as_deref().is_some_and(has_free_path)
        }
        ExprKind::Match { value, arms } => {
            has_free_path(value)
                || arms.iter().any(|arm| {
                    arm.patterns.iter().any(|p| match p {
                        Pattern::Wild => false,
                        Pattern::Value(e) => has_free_path(e),
                        Pattern::Range { start, end, .. } => {
                            start.as_ref().is_some_and(has_free_path)
                                || end.as_ref().is_some_and(has_free_path)
                        }
                    }) || has_free_path(&arm.body)
                })
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => has_free_path(left) || has_free_path(right) || has_free_path(tol),
        ExprKind::Where { body, bindings } => {
            has_free_path(body) || bindings.iter().any(|f| has_free_path(&f.value))
        }
        ExprKind::Number { .. } | ExprKind::Text(_) | ExprKind::Flag(_) | ExprKind::None => false,
    }
}

pub(crate) fn collect_members_flat<'a>(members: &'a [Member], out: &mut Vec<&'a Member>) {
    for member in members {
        out.push(member);
        if let Member::When { members: inner, .. } = member {
            collect_members_flat(inner, out);
        }
    }
}

#[must_use]
pub fn lint_file(source: &Source, file: &File) -> Vec<LintFinding> {
    let mut out = Vec::new();
    let mut extra_parts = Vec::new();
    for import in &file.uses {
        if let Some(parsed) = bundled_parsed(&format!("{}.arcl", import.text)) {
            extra_parts.extend(parsed.file.parts.iter().map(|p| p.name.text.clone()));
        }
    }
    names::check_file(source, file, &extra_parts, &mut out);
    enums::check_file(source, file, &mut out);
    hints::check_file(source, file, &mut out);
    materials::check_file(source, file, &mut out);
    refine::check_file(source, file, &mut out);
    dead::check_file(source, file, &mut out);
    out
}

#[must_use]
pub fn lint_library(library: &Library) -> Vec<LintFinding> {
    let mut out = Vec::new();
    let root_idx = library.root();
    let Some(root) = library.files.get(root_idx) else {
        return out;
    };
    let visible_parts: Vec<String> = library.visible(root_idx).map(str::to_owned).collect();
    let visible_consts: Vec<String> = library
        .visible_consts(root_idx)
        .map(str::to_owned)
        .collect();
    let mut visible_all = visible_parts;
    visible_all.extend(visible_consts);
    names::check_file(&root.source, &root.file, &visible_all, &mut out);
    enums::check_file(&root.source, &root.file, &mut out);
    hints::check_file(&root.source, &root.file, &mut out);
    materials::check_file(&root.source, &root.file, &mut out);
    refine::check_library(library, root_idx, &mut out);
    dead::check_library(library, root_idx, &mut out);
    out
}
