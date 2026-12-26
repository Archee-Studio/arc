use std::collections::{BTreeSet, HashSet};
use std::sync::OnceLock;

use arc_syntax::{Expr, ExprKind, Field, File, Member, RecordItem, Source};

use super::{LintCode, LintFinding, Severity, line_at};
use crate::library::bundled;

const ALIASES: &[&str] = &[
    "steel",
    "mild steel",
    "carbon steel",
    "alloy steel",
    "spring steel",
    "tool steel",
    "stainless steel",
    "cast iron",
    "grey cast iron",
    "gray cast iron",
    "ductile iron",
    "iron",
    "aluminium",
    "aluminum",
    "cast aluminum",
    "cast aluminium",
    "copper",
    "copper alloy",
    "brass",
    "bronze",
    "titanium",
    "carbide",
    "metal",
    "uncoated metal",
    "plastic",
    "rubber",
    "felt",
    "gasket",
    "cork",
    "paper",
    "graphite packing",
    "concrete",
    "glass",
    "plywood",
    "oak",
    "pine",
    "pvc",
    "pom",
    "acetal",
    "delrin",
    "pa",
    "pa6",
    "pa66",
    "nylon",
    "abs",
    "pla",
    "petg",
    "pc",
    "polycarbonate",
    "ptfe",
    "peek",
    "pp",
    "pe",
    "hdpe",
    "pu",
    "polyurethane",
    "nbr",
    "hnbr",
    "epdm",
    "fkm",
    "viton",
    "silicone",
    "c35",
    "c40",
    "c45",
    "c45e",
    "c50",
    "c70",
    "ct3",
    "40",
    "45",
    "40cr",
    "40x",
    "41cr4",
    "42crmo4",
    "35crmo",
    "40crni",
    "16mncr5",
    "20crmnti",
    "65mn",
    "100cr6",
    "s185",
    "s235",
    "s235jr",
    "s275",
    "s275jr",
    "s355",
    "s355jr",
    "s355j2",
    "s420",
    "s460",
    "s690",
    "st37-2",
    "st52-3",
    "p235",
    "p265",
    "dc01",
    "q235",
    "q235a",
    "q235b",
    "q345",
    "q355",
    "ss400",
    "a36",
    "cs",
    "ss",
    "304",
    "304l",
    "316",
    "316l",
    "316ti",
    "ss304",
    "ss316",
    "sus304",
    "sus316",
    "a2",
    "a2-70",
    "a4",
    "a4-70",
    "gx15",
    "gx15-32",
    "gx18",
    "gx18-36",
    "gx21",
    "gx21-40",
    "gg15",
    "gg20",
    "gg25",
    "gg30",
    "ggg40",
    "ggg50",
    "fc200",
    "fc250",
    "fcd400",
    "fcd450",
    "fcd500",
    "en-gjl-200",
    "en-gjl-250",
    "en-gjs-400-15",
    "al",
    "al 6061",
    "al 6061 t6",
    "al 7075",
    "5052",
    "5083",
    "5754",
    "6060",
    "6061",
    "6061-t6",
    "6063",
    "6082",
    "6082-t6",
    "2024",
    "7075",
    "7075-t6",
    "cu",
    "ti",
    "fe",
    "c360",
    "cuzn39pb3",
    "cusn8",
    "cusn10p",
    "cusn12",
    "ti-6al-4v",
    "ggb du dry",
    "thep",
    "thép",
    "thep c45",
    "thép c45",
    "thep ct3",
    "thép ct3",
    "thep 40cr",
    "thép 40cr",
    "thep 40x",
    "thép 40x",
    "thep khong gi",
    "thép không gỉ",
    "inox",
    "inox 304",
    "inox 316",
    "gang",
    "gang xam",
    "gang xám",
    "gang cau",
    "gang cầu",
    "gang deo",
    "gang dẻo",
    "cao su",
    "cao su nbr",
    "nhom",
    "nhôm",
    "dong",
    "đồng",
    "dong thau",
    "đồng thau",
    "dong thanh",
    "đồng thanh",
    "nhua",
    "nhựa",
    "go",
    "gỗ",
    "be tong",
    "bê tông",
    "thuy tinh",
    "thủy tinh",
    "phot",
    "phớt",
];

const PREFIXES: &[&str] = &[
    "thép ", "thep ", "gang ", "nhôm ", "nhom ", "inox ", "cao su ", "đồng ", "dong ", "nhựa ",
    "nhua ", "en aw-", "en aw ", "din ", "aisi ", "sae ", "astm ", "jis ", "tcvn ",
];

const GDT_MODIFIERS: &[&str] = &["most", "least", "rfs", "mmc", "lmc", "m", "l"];

fn normalize(raw: &str) -> String {
    raw.trim().to_lowercase().replace('_', " ")
}

struct MaterialCatalog {
    exact: HashSet<String>,
    compact: HashSet<String>,
    sorted: Vec<String>,
}

fn catalog() -> &'static MaterialCatalog {
    static CAT: OnceLock<MaterialCatalog> = OnceLock::new();
    CAT.get_or_init(|| {
        let mut set = BTreeSet::new();
        for alias in ALIASES {
            set.insert(normalize(alias));
        }
        if let Some(src) = bundled("std/material.arcl") {
            let marker = "name = \"";
            let mut rest = src;
            while let Some(pos) = rest.find(marker) {
                let Some(after) = rest.get(pos.saturating_add(marker.len())..) else {
                    break;
                };
                if let Some(end) = after.find('"') {
                    if let Some(raw_entry) = after.get(..end) {
                        let entry = normalize(raw_entry);
                        if !entry.is_empty() {
                            set.insert(entry);
                        }
                    }
                    let Some(next) = after.get(end.saturating_add(1)..) else {
                        break;
                    };
                    rest = next;
                } else {
                    break;
                }
            }
        }
        let sorted: Vec<String> = set.into_iter().collect();
        let exact: HashSet<String> = sorted.iter().cloned().collect();
        let compact: HashSet<String> = sorted.iter().map(|k| k.replace([' ', '-'], "")).collect();
        MaterialCatalog {
            exact,
            compact,
            sorted,
        }
    })
}

#[must_use]
pub(super) fn is_known_material(raw: &str) -> bool {
    let norm = normalize(raw);
    if norm.is_empty() {
        return false;
    }
    let known = catalog();
    if known.exact.contains(&norm) {
        return true;
    }
    for prefix in PREFIXES {
        if let Some(rest) = norm.strip_prefix(prefix) {
            let trimmed = rest.trim();
            if known.exact.contains(trimmed) {
                return true;
            }
            if let Some(base) = trimmed.split_whitespace().next()
                && known.exact.contains(base)
            {
                return true;
            }
        }
    }
    if let Some(base) = norm.split([',', ' ']).next()
        && known.exact.contains(base)
    {
        return true;
    }
    let compact = norm.replace([' ', '-'], "");
    known.compact.contains(&compact)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MaterialContext {
    General,
    Gdt,
}

fn check_material_text(
    source: &Source,
    at: &str,
    raw: &str,
    offset: usize,
    ctx: MaterialContext,
    out: &mut Vec<LintFinding>,
) {
    let norm = normalize(raw);
    if ctx == MaterialContext::Gdt && GDT_MODIFIERS.contains(&norm.as_str()) {
        return;
    }
    if is_known_material(raw) {
        return;
    }
    let known = catalog();
    let fix = arc_syntax::nearest(&norm, known.sorted.iter().map(String::as_str)).map_or_else(
        || "use a standard material from `std/material.arcl` (e.g. \"C45\", \"GX15-32\", \"NBR\", \"steel\")".to_owned(),
        |near| format!("did you mean \"{near}\"?"),
    );
    out.push(LintFinding {
        code: LintCode::UnknownMaterial,
        severity: Severity::Warning,
        file: source.name.clone(),
        line: line_at(&source.text, offset),
        at: at.to_owned(),
        message: format!("unknown material \"{raw}\" in `{at}`"),
        fix,
    });
}

fn is_gdt_fields(fields: &[Field]) -> bool {
    fields.iter().any(|f| f.name.text == "tolerance")
}

fn check_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    match &expr.kind {
        ExprKind::Record { fields, .. } => {
            let ctx = if is_gdt_fields(fields) {
                MaterialContext::Gdt
            } else {
                MaterialContext::General
            };
            for field in fields {
                if field.name.text == "material"
                    && let ExprKind::Text(text) = &field.value.kind
                {
                    check_material_text(source, at, text, field.value.span.start, ctx, out);
                }
                check_expr(source, at, &field.value, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            let ctx = if items
                .iter()
                .any(|item| matches!(item, RecordItem::Field(f) if f.name.text == "tolerance"))
            {
                MaterialContext::Gdt
            } else {
                MaterialContext::General
            };
            for item in items {
                match item {
                    RecordItem::Spread(e) => check_expr(source, at, e, out),
                    RecordItem::Field(field) => {
                        if field.name.text == "material"
                            && let ExprKind::Text(text) = &field.value.kind
                        {
                            check_material_text(source, at, text, field.value.span.start, ctx, out);
                        }
                        check_expr(source, at, &field.value, out);
                    }
                }
            }
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                check_expr(source, at, item, out);
            }
        }
        ExprKind::Negate(e)
        | ExprKind::Not(e)
        | ExprKind::Convert { value: e, .. }
        | ExprKind::HolePick { domain: e } => check_expr(source, at, e, out),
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
            for c in clauses {
                check_expr(source, at, &c.iter, out);
                for g in &c.guards {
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

fn check_member(source: &Source, at: &str, member: &Member, out: &mut Vec<LintFinding>) {
    match member {
        Member::In(input) => {
            if let Some(value) = &input.value {
                if input.name.text == "material"
                    && let ExprKind::Text(text) = &value.kind
                {
                    check_material_text(
                        source,
                        at,
                        text,
                        value.span.start,
                        MaterialContext::General,
                        out,
                    );
                }
                check_expr(source, at, value, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            if field.name.text == "material"
                && let ExprKind::Text(text) = &field.value.kind
            {
                check_material_text(
                    source,
                    at,
                    text,
                    field.value.span.start,
                    MaterialContext::General,
                    out,
                );
            }
            check_expr(source, at, &field.value, out);
        }
        Member::Join(join) => {
            for field in &join.fields {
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

pub(super) fn check_file(source: &Source, file: &File, out: &mut Vec<LintFinding>) {
    for part in &file.parts {
        for member in &part.members {
            check_member(source, &part.name.text, member, out);
        }
    }
}
