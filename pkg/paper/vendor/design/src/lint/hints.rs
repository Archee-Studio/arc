use arc_syntax::{Expr, ExprKind, Field, File, Member, RecordItem, Source};

use super::{LintCode, LintFinding, Severity, line_at};

const RESERVED_META: [&str; 7] = ["name", "code", "material", "bends", "about", "role", "cad"];

const CAD_KEYS: &[&str] = &[
    "views",
    "sections",
    "section_path",
    "open",
    "medium",
    "oil",
    "short",
    "roughness",
    "edges",
    "general",
    "scale",
    "shaded",
    "sheet",
    "thru",
    "turn",
    "aux",
    "details",
    "projection",
    "limits",
    "tolerances",
    "thread",
    "lines",
    "marks",
    "half",
    "slant",
    "hidden",
    "phantom",
    "margins",
    "dims",
    "auto",
    "centres",
    "style",
    "standard",
    "defaults",
    "layer",
    "layers",
    "font",
    "hatch",
    "at",
    "whole",
    "ring",
    "carries",
    "circles",
    "throat",
    "frame",
    "notes",
    "numbers",
    "together",
    "tables",
    "shafts",
    "kind",
    "heat",
    "accuracy",
    "cast",
    "teeth",
    "sheets",
    "requirements",
    "title",
    "language",
    "corner",
    "heading",
    "zones",
    "tolerance_table",
    "picture",
    "mend",
    "iso2768",
    "finish",
    "hex",
    "hex_both",
    "split",
    "knurl",
    "rolling",
    "slope",
    "opens",
    "parts",
];

const CAD_KNURL_KEYS: &[&str] = &["kind", "pitch"];
const CAD_AUX_KEYS: &[&str] = &["of", "whole", "moved"];
const CAD_NUMBERS_KEYS: &[&str] = &["form", "order", "from", "last"];
const CAD_OPEN_KEYS: &[&str] = &[
    "of", "r", "at", "view", "margin", "outline", "exclude", "slice", "mode", "half", "span", "pad",
];
const CAD_MEDIUM_KEYS: &[&str] = &[
    "of", "kind", "mode", "high", "low", "label", "highest", "lowest", "up", "vented", "views",
];
const CAD_OIL_KEYS: &[&str] = &["of", "high", "low", "highest", "lowest", "views"];
const CAD_DETAILS_KEYS: &[&str] = &["of", "scale", "r", "view", "boundary"];

const CAE_KEYS: &[&str] = &[
    "frame",
    "load_case",
    "safety_factor",
    "deflection_limit",
    "elements",
];

const CAM_KEYS: &[&str] = &["stock", "form", "operations"];

const CFD_KEYS: &[&str] = &[
    "fluid",
    "roughness_m",
    "runs",
    "marks",
    "nodes",
    "branches",
    "flow_cases",
    "heat_sinks",
];

const DFM_KEYS: &[&str] = &["shop", "process", "diameter", "depth", "radius", "tap"];

const DOSSIER_KEYS: &[&str] = &[
    "layout",
    "organisation",
    "department",
    "document_id",
    "author",
    "reviewer",
    "look",
    "revision",
    "date",
    "chapter",
    "rank",
    "why",
    "shows",
    "gaps",
];

const MESH_KEYS: &[&str] = &["section", "count", "twist", "at", "apex"];

fn hint_schema(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "cad" => Some(CAD_KEYS),
        "cae" => Some(CAE_KEYS),
        "cam" => Some(CAM_KEYS),
        "cfd" => Some(CFD_KEYS),
        "dfm" => Some(DFM_KEYS),
        "dossier" => Some(DOSSIER_KEYS),
        "mesh" => Some(MESH_KEYS),
        _ => None,
    }
}

fn cad_nested_schema(key: &str) -> Option<&'static [&'static str]> {
    match key {
        "knurl" => Some(CAD_KNURL_KEYS),
        "aux" => Some(CAD_AUX_KEYS),
        "numbers" => Some(CAD_NUMBERS_KEYS),
        "open" => Some(CAD_OPEN_KEYS),
        "medium" => Some(CAD_MEDIUM_KEYS),
        "oil" => Some(CAD_OIL_KEYS),
        "details" => Some(CAD_DETAILS_KEYS),
        _ => None,
    }
}

fn is_iso_fit_class(word: &str) -> bool {
    let bytes = word.as_bytes();
    let split = bytes
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(bytes.len());
    if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
        return false;
    }
    let Some(letters) = word.get(..split) else {
        return false;
    };
    let Some(digits) = bytes.get(split..) else {
        return false;
    };
    let all_upper = letters.bytes().all(|b| b.is_ascii_uppercase());
    let all_lower = letters.bytes().all(|b| b.is_ascii_lowercase());
    if !(all_upper || all_lower) {
        return false;
    }
    let known = matches!(
        letters.to_ascii_lowercase().as_str(),
        "a" | "b"
            | "c"
            | "cd"
            | "d"
            | "e"
            | "ef"
            | "f"
            | "fg"
            | "g"
            | "h"
            | "j"
            | "js"
            | "k"
            | "m"
            | "n"
            | "p"
            | "r"
            | "s"
            | "t"
            | "u"
            | "v"
            | "x"
            | "y"
            | "z"
            | "za"
            | "zb"
            | "zc"
    );
    if !known {
        return false;
    }
    let mut grade = 0_u16;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            return false;
        }
        grade = grade * 10 + u16::from(byte - b'0');
    }
    grade <= 18
}

fn is_iso_fit_spec(spec: &str) -> bool {
    if let Some((first, second)) = spec.split_once('/') {
        !second.contains('/') && is_iso_fit_class(first) && is_iso_fit_class(second)
    } else {
        is_iso_fit_class(spec)
    }
}

fn check_hint_dict(
    source: &Source,
    at: &str,
    hint: &str,
    allowed: &[&str],
    expr: &Expr,
    out: &mut Vec<LintFinding>,
) {
    let fields: Vec<&Field> = match &expr.kind {
        ExprKind::Record { of: None, fields } => fields.iter().collect(),
        ExprKind::Spread { of: None, items } => items
            .iter()
            .filter_map(|item| match item {
                RecordItem::Field(field) => Some(field),
                RecordItem::Spread(_) => None,
            })
            .collect(),
        ExprKind::List(items) => {
            for item in items {
                check_hint_dict(source, at, hint, allowed, item, out);
            }
            return;
        }
        _ => return,
    };
    for field in fields {
        let key = field.name.text.as_str();
        if !allowed.contains(&key) {
            let fix = arc_syntax::nearest(key, allowed.iter().copied()).map_or_else(
                || format!("known `{hint}` keys: {}", allowed.join(", ")),
                |near| format!("did you mean `{near}`?"),
            );
            out.push(LintFinding {
                code: LintCode::UnknownHintKey,
                severity: Severity::Warning,
                file: source.name.clone(),
                line: line_at(&source.text, field.name.span.start),
                at: at.to_owned(),
                message: format!("unknown key `{key}` in `{hint}` hint dict"),
                fix,
            });
            continue;
        }
        if hint == "cad"
            && let Some(nested) = cad_nested_schema(key)
        {
            let nested_label = format!("cad.{key}");
            check_hint_dict(source, at, &nested_label, nested, &field.value, out);
        }
    }
}

fn check_cut_field(
    source: &Source,
    at: &str,
    owner: &str,
    field: &Field,
    out: &mut Vec<LintFinding>,
) {
    if field.name.text == "cut"
        && matches!(field.value.kind, ExprKind::Flag(true))
        && field.name.span != field.value.span
        && source
            .text
            .get(field.value.span.start..field.value.span.end)
            == Some("true")
    {
        out.push(LintFinding {
            code: LintCode::DeprecatedSyntax,
            severity: Severity::Warning,
            file: source.name.clone(),
            line: line_at(&source.text, field.name.span.start),
            at: at.to_owned(),
            message: format!("deprecated `cut = true` inside `{owner} {{ ... }}`"),
            fix: "use prefix syntax `cut name = ...` (run `arc fmt --fix`)".to_owned(),
        });
    }
}

fn check_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    match &expr.kind {
        ExprKind::Call { name, args } => {
            if name.text == "fit"
                && args.len() == 2
                && source.text.get(name.span.start..name.span.end) == Some("fit")
                && let Some(ExprKind::Text(spec)) = args.get(1).map(|a| &a.kind)
                && is_iso_fit_spec(spec)
            {
                out.push(LintFinding {
                    code: LintCode::DeprecatedSyntax,
                    severity: Severity::Warning,
                    file: source.name.clone(),
                    line: line_at(&source.text, name.span.start),
                    at: at.to_owned(),
                    message: format!("deprecated `fit(d, \"{spec}\")` call"),
                    fix: format!("prefer `d @ {spec}` (run `arc fmt --fix`)"),
                });
            }
            for arg in args {
                check_expr(source, at, arg, out);
            }
        }
        ExprKind::Record { of, fields } => {
            for field in fields {
                if let Some(owner) = of {
                    check_cut_field(source, at, &owner.text, field, out);
                }
                if let Some(allowed) = hint_schema(&field.name.text) {
                    check_hint_dict(source, at, &field.name.text, allowed, &field.value, out);
                }
                check_expr(source, at, &field.value, out);
            }
        }
        ExprKind::Spread { of, items } => {
            for item in items {
                match item {
                    RecordItem::Spread(inner) => check_expr(source, at, inner, out),
                    RecordItem::Field(field) => {
                        if let Some(owner) = of {
                            check_cut_field(source, at, &owner.text, field, out);
                        }
                        if let Some(allowed) = hint_schema(&field.name.text) {
                            check_hint_dict(
                                source,
                                at,
                                &field.name.text,
                                allowed,
                                &field.value,
                                out,
                            );
                        }
                        check_expr(source, at, &field.value, out);
                    }
                }
            }
        }
        ExprKind::List(items) => {
            for item in items {
                check_expr(source, at, item, out);
            }
        }
        ExprKind::Negate(inner)
        | ExprKind::Not(inner)
        | ExprKind::Convert { value: inner, .. }
        | ExprKind::HolePick { domain: inner } => check_expr(source, at, inner, out),
        ExprKind::Binary(_, a, b)
        | ExprKind::Coalesce(a, b)
        | ExprKind::In {
            value: a,
            target: b,
        }
        | ExprKind::With { scope: a, body: b } => {
            check_expr(source, at, a, out);
            check_expr(source, at, b, out);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            check_expr(source, at, nominal, out);
            check_expr(source, at, upper, out);
            if !symmetric {
                check_expr(source, at, lower, out);
            }
        }
        ExprKind::Comp { body, clauses } => {
            check_expr(source, at, body, out);
            for clause in clauses {
                check_expr(source, at, &clause.iter, out);
                for g in &clause.guards {
                    check_expr(source, at, g, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                check_expr(source, at, s, out);
            }
            if let Some(e) = end {
                check_expr(source, at, e, out);
            }
        }
        ExprKind::Match { value, arms } => {
            check_expr(source, at, value, out);
            for arm in arms {
                check_expr(source, at, &arm.body, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            check_expr(source, at, left, out);
            check_expr(source, at, right, out);
            check_expr(source, at, tol, out);
        }
        ExprKind::Where { body, bindings } => {
            check_expr(source, at, body, out);
            for b in bindings {
                check_expr(source, at, &b.value, out);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Anchor(_)
        | ExprKind::Hole => {}
    }
}

fn check_reserved_shadow(source: &Source, at: &str, member: &Member, out: &mut Vec<LintFinding>) {
    match member {
        Member::Let(field) => {
            let name = field.name.text.as_str();
            if RESERVED_META.contains(&name) {
                out.push(LintFinding {
                    code: LintCode::ReservedShadow,
                    severity: Severity::Warning,
                    file: source.name.clone(),
                    line: line_at(&source.text, field.name.span.start),
                    at: at.to_owned(),
                    message: format!("`let {name}` shadows reserved metadata key `{name}`"),
                    fix: format!("rename `{name}` to avoid hiding part metadata"),
                });
            }
        }
        Member::Set(field) => {
            let name = field.name.text.as_str();
            let is_instance = matches!(
                field.value.kind,
                ExprKind::Record { of: Some(_), .. } | ExprKind::Spread { of: Some(_), .. }
            );
            if RESERVED_META.contains(&name) && is_instance {
                out.push(LintFinding {
                    code: LintCode::ReservedShadow,
                    severity: Severity::Warning,
                    file: source.name.clone(),
                    line: line_at(&source.text, field.name.span.start),
                    at: at.to_owned(),
                    message: format!(
                        "solid/part member `{name}` shadows reserved metadata key `{name}`"
                    ),
                    fix: format!("rename `{name}` to avoid hiding part metadata"),
                });
            }
        }
        _ => {}
    }
}

fn check_member(source: &Source, at: &str, member: &Member, out: &mut Vec<LintFinding>) {
    check_reserved_shadow(source, at, member, out);
    match member {
        Member::In(input) => {
            if let Some(value) = &input.value {
                check_expr(source, at, value, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            if let Some(allowed) = hint_schema(&field.name.text) {
                check_hint_dict(source, at, &field.name.text, allowed, &field.value, out);
            }
            check_expr(source, at, &field.value, out);
        }
        Member::Join(join) => {
            for field in &join.fields {
                if let Some(allowed) = hint_schema(&field.name.text) {
                    check_hint_dict(source, at, &field.name.text, allowed, &field.value, out);
                }
                check_expr(source, at, &field.value, out);
            }
        }
        Member::Check { test, .. } => check_expr(source, at, test, out),
        Member::When { cond, members, .. } => {
            check_expr(source, at, cond, out);
            for inner in members {
                check_member(source, at, inner, out);
            }
        }
    }
}

pub fn check_file(source: &Source, file: &File, out: &mut Vec<LintFinding>) {
    for part in &file.parts {
        for member in &part.members {
            check_member(source, &part.name.text, member, out);
        }
    }
}
