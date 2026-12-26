use std::collections::BTreeMap;
use std::sync::LazyLock;

use arc_syntax::{Expr, ExprKind, File, Member, RecordItem, Source};

use super::{LintCode, LintFinding, Severity, line_at};
use crate::value::Value;

const CATALOG_TSV: &str = include_str!("../../../../std/standards/catalog.tsv");
const EQUIVALENCE_TSV: &str = include_str!("../../../../std/standards/equivalence.tsv");

const PROFILE_NAMES: [&str; 15] = [
    "ISO",
    "DIN",
    "TCVN",
    "TCVN_LEGACY",
    "TCVN-LEGACY",
    "GOST",
    "ASME",
    "ANSI",
    "JIS",
    "GB",
    "GB/T",
    "BS",
    "KS",
    "IS",
    "NF",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StandardMeta {
    pub raw_ref: String,
    pub body: String,
    pub ics: String,
    pub domain: String,
    pub status: String,
    pub title_en: String,
    pub title_vi: String,
    pub superseded_by: Option<String>,
}

struct CatalogIndex {
    entries: Vec<StandardMeta>,
    by_norm: BTreeMap<String, usize>,
    by_base: BTreeMap<String, usize>,
}

fn norm(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

fn base_norm(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_uppercase();
    let without_clause = trimmed.split('\u{00a7}').next().unwrap_or(&trimmed).trim();
    let without_colon_year = match without_clause.rsplit_once(':') {
        Some((head, tail))
            if (tail.len() == 4 || tail.len() == 2) && tail.bytes().all(|b| b.is_ascii_digit()) =>
        {
            head.trim()
        }
        _ => without_clause,
    };
    let without_dash_year = match without_colon_year.rsplit_once('-') {
        Some((head, tail))
            if tail.len() == 4
                && tail.bytes().all(|b| b.is_ascii_digit())
                && tail
                    .parse::<u16>()
                    .is_ok_and(|y| (1900..=2099).contains(&y)) =>
        {
            head.trim()
        }
        Some((head, tail))
            if tail.len() == 2
                && tail.bytes().all(|b| b.is_ascii_digit())
                && (head.starts_with("TCVN") || head.starts_with("GOST")) =>
        {
            head.trim()
        }
        _ => without_colon_year,
    };
    without_dash_year
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_general_tol_class(raw: &str) -> String {
    let upper = raw.trim().to_ascii_uppercase();
    for suffix in [
        "-FK", "-MK", "-CK", "-VK", "-FH", "-MH", "-CH", "-VH", "-FL", "-ML", "-CL", "-VL", "-F",
        "-M", "-C", "-V",
    ] {
        if let Some(stem) = upper.strip_suffix(suffix) {
            return stem.trim().to_owned();
        }
    }
    upper
}

fn build_index() -> CatalogIndex {
    let mut entries = Vec::new();
    let mut by_norm = BTreeMap::new();
    let mut by_base = BTreeMap::new();
    let mut superseded: BTreeMap<String, String> = BTreeMap::new();

    for (idx, line) in EQUIVALENCE_TSV.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || (idx == 0 && trimmed.starts_with("from_ref\t")) {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if let [from_ref, rel, to_ref, _, _] = cols.as_slice()
            && rel.trim().eq_ignore_ascii_case("SUPERSEDED_BY")
        {
            superseded.insert(norm(from_ref), to_ref.trim().to_owned());
        }
    }

    for (idx, line) in CATALOG_TSV.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || (idx == 0 && trimmed.starts_with("ref\t")) {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let [
            raw_col,
            body_col,
            ics_col,
            domain_col,
            status_col,
            en_col,
            vi_col,
        ] = cols.as_slice()
        else {
            continue;
        };
        let raw_ref = raw_col.trim().to_owned();
        let key = norm(&raw_ref);
        let bkey = base_norm(&raw_ref);
        let pos = entries.len();
        by_norm.insert(key.clone(), pos);
        by_base.entry(bkey).or_insert(pos);
        entries.push(StandardMeta {
            superseded_by: superseded.get(&key).cloned(),
            raw_ref,
            body: body_col.trim().to_owned(),
            ics: ics_col.trim().to_owned(),
            domain: domain_col.trim().to_owned(),
            status: status_col.trim().to_owned(),
            title_en: en_col.trim().to_owned(),
            title_vi: vi_col.trim().to_owned(),
        });
    }

    CatalogIndex {
        entries,
        by_norm,
        by_base,
    }
}

fn index() -> &'static CatalogIndex {
    static INDEX: LazyLock<CatalogIndex> = LazyLock::new(build_index);
    &INDEX
}

fn extract_year(raw: &str) -> Option<u16> {
    let trimmed = raw.trim().to_ascii_uppercase();
    let tail = trimmed
        .rsplit_once(':')
        .map(|(_, t)| t)
        .or_else(|| trimmed.rsplit_once('-').map(|(_, t)| t))?;
    let digits = tail.trim();
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y = digits.parse::<u16>().ok()?;
    match digits.len() {
        4 if (1900..=2099).contains(&y) => Some(y),
        2 if trimmed.starts_with("TCVN") || trimmed.starts_with("GOST") => {
            Some(if y >= 30 { 1900 + y } else { 2000 + y })
        }
        _ => None,
    }
}

#[must_use]
pub(crate) fn lookup_standard(raw: &str) -> Option<&'static StandardMeta> {
    let idx = index();
    let key = norm(raw);
    if let Some(&pos) = idx.by_norm.get(&key) {
        return idx.entries.get(pos);
    }
    let bkey = base_norm(raw);
    if let Some(year) = extract_year(raw)
        && let Some(meta) = idx
            .entries
            .iter()
            .find(|e| base_norm(&e.raw_ref) == bkey && extract_year(&e.raw_ref) == Some(year))
    {
        return Some(meta);
    }
    if let Some(&pos) = idx.by_base.get(&bkey) {
        return idx.entries.get(pos);
    }
    let stripped = strip_general_tol_class(raw);
    let sbkey = base_norm(&stripped);
    if let Some(&pos) = idx.by_base.get(&sbkey) {
        return idx.entries.get(pos);
    }
    if !stripped.contains('-') {
        let with_part1 = format!("{stripped}-1");
        if let Some(&pos) = idx.by_base.get(&base_norm(&with_part1)) {
            return idx.entries.get(pos);
        }
    }
    None
}

#[must_use]
pub(crate) fn standard_record(raw: &str) -> Option<Value> {
    let meta = lookup_standard(raw)?;
    Some(Value::Record(vec![
        ("ref".to_owned(), Value::Text(meta.raw_ref.clone())),
        ("body".to_owned(), Value::Text(meta.body.clone())),
        ("ics".to_owned(), Value::Text(meta.ics.clone())),
        ("domain".to_owned(), Value::Text(meta.domain.clone())),
        ("status".to_owned(), Value::Text(meta.status.clone())),
        ("title_en".to_owned(), Value::Text(meta.title_en.clone())),
        ("title_vi".to_owned(), Value::Text(meta.title_vi.clone())),
    ]))
}

#[must_use]
pub(crate) fn standard_value_or_record(raw: &str) -> Value {
    standard_record(raw).unwrap_or_else(|| {
        Value::Record(vec![
            ("ref".to_owned(), Value::Text(raw.trim().to_owned())),
            ("body".to_owned(), Value::Text(String::new())),
            ("ics".to_owned(), Value::Text(String::new())),
            ("domain".to_owned(), Value::Text(String::new())),
            ("status".to_owned(), Value::Text("unknown".to_owned())),
        ])
    })
}

fn is_profile_or_file(raw: &str) -> bool {
    let trimmed = raw.trim();
    let upper = trimmed.to_ascii_uppercase();
    if PROFILE_NAMES.contains(&upper.as_str()) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.ends_with(".dwg") || lower.ends_with(".dxf") || lower.contains('/')
}

fn is_tolerance_notation(raw: &str) -> bool {
    let upper = raw.trim().to_ascii_uppercase();
    upper.contains("IT14") || upper.contains("IT12") || upper.contains("IT16")
}

#[derive(Clone, Copy)]
enum CitationMode {
    AllowProfileOrTol,
    StrictRef,
}

struct CitationSpec<'a> {
    field: &'a str,
    domains: &'a [&'a str],
    mode: CitationMode,
}

fn check_citation(
    source: &Source,
    at: &str,
    spec: &CitationSpec<'_>,
    raw: &str,
    offset: usize,
    out: &mut Vec<LintFinding>,
) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if matches!(spec.mode, CitationMode::AllowProfileOrTol)
        && (is_profile_or_file(trimmed) || is_tolerance_notation(trimmed))
    {
        return;
    }
    let Some(meta) = lookup_standard(trimmed) else {
        let query = norm(trimmed);
        let candidates = index().entries.iter().map(|e| e.raw_ref.as_str());
        let fix = arc_syntax::nearest(&query, candidates).map_or_else(
            || {
                "use a cataloged standard reference such as `ISO 286-1:2010` or `TCVN 2244:1999`"
                    .to_owned()
            },
            |near| format!("did you mean \"{near}\"?"),
        );
        out.push(LintFinding {
            code: LintCode::UnknownStandard,
            severity: Severity::Warning,
            file: source.name.clone(),
            line: line_at(&source.text, offset),
            at: format!("{at}.{}", spec.field),
            message: format!(
                "unknown standard reference \"{trimmed}\" in `{at}.{}`",
                spec.field
            ),
            fix,
        });
        return;
    };
    if !spec.domains.is_empty() && !spec.domains.contains(&meta.domain.as_str()) {
        let first_domain = spec.domains.first().copied().unwrap_or("fits");
        out.push(LintFinding {
            code: LintCode::StandardDomainMismatch,
            severity: Severity::Warning,
            file: source.name.clone(),
            line: line_at(&source.text, offset),
            at: format!("{at}.{}", spec.field),
            message: format!(
                "standard `{}` has domain `{}`, expected {}",
                meta.raw_ref,
                meta.domain,
                spec.domains.join(" or ")
            ),
            fix: format!("cite a standard in domain `{first_domain}`"),
        });
    }
    if meta.status == "superseded" || meta.status == "withdrawn" {
        let fix = meta.superseded_by.as_deref().map_or_else(
            || {
                format!(
                    "replace `{}` with its active harmonized edition",
                    meta.raw_ref
                )
            },
            |repl| format!("replace `{}` with `{repl}`", meta.raw_ref),
        );
        out.push(LintFinding {
            code: LintCode::SupersededStandard,
            severity: Severity::Warning,
            file: source.name.clone(),
            line: line_at(&source.text, offset),
            at: format!("{at}.{}", spec.field),
            message: format!("standard `{}` is {}", meta.raw_ref, meta.status),
            fix,
        });
    }
}

fn check_dossier_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    let check_field = |field: &arc_syntax::Field, out: &mut Vec<LintFinding>| {
        if matches!(
            field.name.text.as_str(),
            "standard" | "standards" | "citation" | "citations"
        ) {
            let spec = CitationSpec {
                field: &field.name.text,
                domains: &[],
                mode: CitationMode::AllowProfileOrTol,
            };
            check_citation_value(source, at, &spec, &field.value, out);
        }
    };
    match &expr.kind {
        ExprKind::Record { fields, .. } => {
            for field in fields {
                check_field(field, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                if let RecordItem::Field(field) = item {
                    check_field(field, out);
                }
            }
        }
        _ => {}
    }
}

fn check_citation_value(
    source: &Source,
    at: &str,
    spec: &CitationSpec<'_>,
    expr: &Expr,
    out: &mut Vec<LintFinding>,
) {
    match &expr.kind {
        ExprKind::Text(text) => check_citation(source, at, spec, text, expr.span.start, out),
        ExprKind::List(items) => {
            for item in items {
                if let ExprKind::Text(text) = &item.kind {
                    check_citation(source, at, spec, text, item.span.start, out);
                }
            }
        }
        ExprKind::Record { fields, .. } => {
            if let Some(of) = fields.iter().find(|f| f.name.text == "of")
                && let ExprKind::Text(text) = &of.value.kind
            {
                check_citation(source, at, spec, text, of.value.span.start, out);
            }
        }
        _ => {}
    }
}

fn check_cad_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    let fields: Vec<&arc_syntax::Field> = match &expr.kind {
        ExprKind::Record { fields, .. } => fields.iter().collect(),
        ExprKind::Spread { items, .. } => items
            .iter()
            .filter_map(|item| match item {
                RecordItem::Field(f) => Some(f),
                RecordItem::Spread(_) => None,
            })
            .collect(),
        _ => return,
    };
    for field in fields {
        match field.name.text.as_str() {
            "standard" => {
                let spec = CitationSpec {
                    field: "cad.standard",
                    domains: &[],
                    mode: CitationMode::AllowProfileOrTol,
                };
                check_citation_value(source, at, &spec, &field.value, out);
            }
            "defaults" => {
                if let ExprKind::Record { fields: defs, .. } = &field.value.kind {
                    for def in defs {
                        match def.name.text.as_str() {
                            "general" => {
                                let spec = CitationSpec {
                                    field: "cad.defaults.general",
                                    domains: &["gen_tol", "gdt", "fits"],
                                    mode: CitationMode::AllowProfileOrTol,
                                };
                                check_citation_value(source, at, &spec, &def.value, out);
                            }
                            "basic_rack" => {
                                let spec = CitationSpec {
                                    field: "cad.defaults.basic_rack",
                                    domains: &["gears"],
                                    mode: CitationMode::StrictRef,
                                };
                                check_citation_value(source, at, &spec, &def.value, out);
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn check_member(source: &Source, at: &str, member: &Member, out: &mut Vec<LintFinding>) {
    match member {
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            match field.name.text.as_str() {
                "cad" => check_cad_expr(source, at, &field.value, out),
                "dossier" => check_dossier_expr(source, at, &field.value, out),
                _ => {}
            }
        }
        Member::When { members, .. } => {
            for inner in members {
                check_member(source, at, inner, out);
            }
        }
        Member::In(_) | Member::Join(_) | Member::Check { .. } => {}
    }
}

pub(crate) fn check_file(source: &Source, file: &File, out: &mut Vec<LintFinding>) {
    for part in &file.parts {
        for member in &part.members {
            check_member(source, &part.name.text, member, out);
        }
    }
}
