use std::fmt::Write as _;

use arc_compiler::syntax::{Expr, ItemKind, PartMember, Stmt, parse};
use arc_sys::fs::Fs;

use crate::args::{FindArgs, GlobalOpts};
use crate::error::DriveError;
use crate::files::{collect_arcl_files, read_bytes, read_utf8};
use crate::render::{
    CliOutput, OutputFormat, envelope_json, json_escape, paginate, parse_field_list, revision_of,
    toon_kv, toon_table,
};

const DEFAULT_FIND_LIMIT: usize = 50;

#[derive(Clone, Debug)]
struct FoundItem {
    file: String,
    line: u32,
    kind: String,
    name: String,
    owner: String,
    layer: String,
    detail: String,
}

impl FoundItem {
    fn field(&self, key: &str) -> String {
        match key {
            "file" => self.file.clone(),
            "line" => self.line.to_string(),
            "kind" => self.kind.clone(),
            "name" => self.name.clone(),
            "owner" => self.owner.clone(),
            "layer" => self.layer.clone(),
            "detail" => self.detail.clone(),
            _ => String::new(),
        }
    }

    fn matches_kind(&self, wanted: &str) -> bool {
        let k = self.kind.as_str();
        let w = wanted.trim().to_ascii_lowercase();
        if w == "entity" || w == "all" {
            return true;
        }
        if w == "constraint" || w == "rule" {
            return k == "require" || k == "constraint";
        }
        if w == "param" || w == "parameter" {
            return k == "param";
        }
        if w == "feature" {
            return matches!(k, "part" | "let" | "join" | "port" | "param");
        }
        k.eq_ignore_ascii_case(&w)
    }

    fn matches_layer(&self, wanted: &str) -> bool {
        let w = wanted.trim().to_ascii_lowercase();
        self.layer.to_ascii_lowercase().contains(&w)
    }

    fn matches_filter(&self, needle: &str) -> bool {
        let n = needle.trim().to_ascii_lowercase();
        [&self.file, &self.kind, &self.name, &self.owner, &self.layer, &self.detail]
            .iter()
            .any(|s| s.to_ascii_lowercase().contains(&n))
    }

    fn matches_where(&self, pred: &str) -> bool {
        let trimmed = pred.trim();
        for op in ["!=", "==", ">=", "<=", "=", ">", "<"] {
            if let Some((lhs, rhs)) = trimmed.split_once(op) {
                let key = lhs.trim();
                let target = rhs.trim().trim_matches('"').trim_matches('\'');
                let actual = self.field(key);
                return match op {
                    "=" | "==" => actual.eq_ignore_ascii_case(target),
                    "!=" => !actual.eq_ignore_ascii_case(target),
                    ">" | ">=" | "<" | "<=" => compare_numeric(&actual, target, op),
                    _ => false,
                };
            }
        }
        self.matches_filter(trimmed)
    }

    fn to_json(&self, fields: &[String]) -> String {
        let pairs: Vec<String> = fields
            .iter()
            .map(|k| {
                if k == "line" {
                    format!("{}:{}", json_escape(k), self.line)
                } else {
                    format!("{}:{}", json_escape(k), json_escape(&self.field(k)))
                }
            })
            .collect();
        format!("{{{}}}", pairs.join(","))
    }
}

fn compare_numeric(actual: &str, target: &str, op: &str) -> bool {
    let first_num = |s: &str| {
        s.split_whitespace()
            .find_map(|tok| tok.parse::<f64>().ok())
    };
    let (Some(a), Some(b)) = (first_num(actual), first_num(target)) else {
        return false;
    };
    match op {
        ">" => a > b,
        ">=" => a >= b,
        "<" => a < b,
        "<=" => a <= b,
        _ => false,
    }
}

fn collect_members(
    file: &str,
    source: &str,
    owner: &str,
    layer: &str,
    members: &[PartMember],
    out: &mut Vec<FoundItem>,
) {
    for member in members {
        match member {
            PartMember::Attributed { member, .. } => {
                collect_members(file, source, owner, layer, std::slice::from_ref(member.as_ref()), out);
            }
            PartMember::Port { name, path, span, .. } => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line: span.line_col(source).0,
                    kind: "port".to_owned(),
                    name: name.clone(),
                    owner: owner.to_owned(),
                    layer: layer.to_owned(),
                    detail: path.segments.join("."),
                });
            }
            PartMember::Let { name, value, span, .. } => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line: span.line_col(source).0,
                    kind: "let".to_owned(),
                    name: name.clone(),
                    owner: owner.to_owned(),
                    layer: layer.to_owned(),
                    detail: expr_preview(value),
                });
            }
            PartMember::Assign { name, value, span, .. } => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line: span.line_col(source).0,
                    kind: "feature".to_owned(),
                    name: name.clone(),
                    owner: owner.to_owned(),
                    layer: layer.to_owned(),
                    detail: expr_preview(value),
                });
            }
            PartMember::Require { expr, message, span, .. } => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line: span.line_col(source).0,
                    kind: "require".to_owned(),
                    name: message.clone().unwrap_or_else(|| "require".to_owned()),
                    owner: owner.to_owned(),
                    layer: layer.to_owned(),
                    detail: expr_preview(expr),
                });
            }
            PartMember::Join { span, .. } => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line: span.line_col(source).0,
                    kind: "join".to_owned(),
                    name: "join".to_owned(),
                    owner: owner.to_owned(),
                    layer: layer.to_owned(),
                    detail: String::new(),
                });
            }
            PartMember::If { then_members, else_members, .. } => {
                collect_members(file, source, owner, layer, then_members, out);
                collect_members(file, source, owner, layer, else_members, out);
            }
            _ => {}
        }
    }
}

fn expr_preview(expr: &Expr) -> String {
    match expr {
        Expr::Int { raw, .. } | Expr::Float { raw, .. } => raw.clone(),
        Expr::Quantity { raw, unit, .. } => {
            let syms: Vec<&str> = unit.factors.iter().map(|f| f.symbol.as_str()).collect();
            format!("{raw} {}", syms.join("*"))
        }
        Expr::Str { value, .. } => value.clone(),
        Expr::Ident { name, .. } => name.clone(),
        Expr::Bool { value, .. } => value.to_string(),
        Expr::Call { callee, .. } => format!("{}()", expr_preview(callee)),
        Expr::Binary { lhs, rhs, .. } => format!("{} .. {}", expr_preview(lhs), expr_preview(rhs)),
        _ => "expr".to_owned(),
    }
}

fn collect_items(file: &str, source: &str, out: &mut Vec<FoundItem>) {
    let parsed = parse(source);
    for item in &parsed.file.items {
        let line = item.span.line_col(source).0;
        match &item.kind {
            ItemKind::Part(p) => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line,
                    kind: "part".to_owned(),
                    name: p.name.clone(),
                    owner: String::new(),
                    layer: String::new(),
                    detail: format!("{} param(s)", p.params.len()),
                });
                for prm in &p.params {
                    let detail = prm.default.as_ref().map_or_else(String::new, expr_preview);
                    out.push(FoundItem {
                        file: file.to_owned(),
                        line: prm.span.line_col(source).0,
                        kind: "param".to_owned(),
                        name: prm.name.clone(),
                        owner: p.name.clone(),
                        layer: String::new(),
                        detail,
                    });
                }
                collect_members(file, source, &p.name, "", &p.members, out);
            }
            ItemKind::Port(pd) => out.push(FoundItem {
                file: file.to_owned(),
                line,
                kind: "port".to_owned(),
                name: pd.name.clone(),
                owner: String::new(),
                layer: String::new(),
                detail: format!("{} field(s)", pd.fields.len()),
            }),
            ItemKind::Fn(f) => out.push(FoundItem {
                file: file.to_owned(),
                line,
                kind: "fn".to_owned(),
                name: f.name.clone(),
                owner: String::new(),
                layer: String::new(),
                detail: format!("{} param(s)", f.params.len()),
            }),
            ItemKind::Type(t) => out.push(FoundItem {
                file: file.to_owned(),
                line,
                kind: "type".to_owned(),
                name: t.name.clone(),
                owner: String::new(),
                layer: String::new(),
                detail: if t.refinement.is_some() { "refined" } else { "alias" }.to_owned(),
            }),
            ItemKind::Enum(e) => out.push(FoundItem {
                file: file.to_owned(),
                line,
                kind: "enum".to_owned(),
                name: e.name.clone(),
                owner: String::new(),
                layer: String::new(),
                detail: e.variants.join(", "),
            }),
            ItemKind::Trait(t) => out.push(FoundItem {
                file: file.to_owned(),
                line,
                kind: "trait".to_owned(),
                name: t.name.clone(),
                owner: String::new(),
                layer: String::new(),
                detail: format!("{} field(s)", t.fields.len()),
            }),
            ItemKind::Layer(l) => out.push(FoundItem {
                file: file.to_owned(),
                line,
                kind: "layer".to_owned(),
                name: l.name.clone(),
                owner: String::new(),
                layer: l.name.clone(),
                detail: l.trait_path.segments.join("."),
            }),
            ItemKind::Test(t) => {
                out.push(FoundItem {
                    file: file.to_owned(),
                    line,
                    kind: "test".to_owned(),
                    name: t.name.clone(),
                    owner: String::new(),
                    layer: String::new(),
                    detail: format!("{} stmt(s)", t.body.len()),
                });
                for stmt in &t.body {
                    if let Stmt::Require { expr, message, span, .. } = stmt {
                        out.push(FoundItem {
                            file: file.to_owned(),
                            line: span.line_col(source).0,
                            kind: "require".to_owned(),
                            name: message.clone().unwrap_or_else(|| "require".to_owned()),
                            owner: t.name.clone(),
                            layer: String::new(),
                            detail: expr_preview(expr),
                        });
                    }
                }
            }
            ItemKind::Use(_) | ItemKind::Package(_) | ItemKind::Workspace(_) => {}
        }
    }
}

pub fn cmd_find(
    fs: &dyn Fs,
    args: &FindArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    let files = collect_arcl_files(fs, &args.paths)?;
    let revision = match files.as_slice() {
        [only] => read_bytes(fs, only).ok().map(|b| revision_of(&b)),
        _ => None,
    };
    let mut items = Vec::new();
    for file in &files {
        let source = read_utf8(fs, file)?;
        collect_items(file, &source, &mut items);
    }
    let filtered: Vec<FoundItem> = items
        .into_iter()
        .filter(|it| args.kind.as_deref().is_none_or(|k| it.matches_kind(k)))
        .filter(|it| args.layer.as_deref().is_none_or(|l| it.matches_layer(l)))
        .filter(|it| args.filter.as_deref().is_none_or(|f| it.matches_filter(f)))
        .filter(|it| args.r#where.as_deref().is_none_or(|w| it.matches_where(w)))
        .collect();
    let total = filtered.len();
    let limit = if args.count_only {
        Some(0)
    } else {
        args.limit.or(Some(DEFAULT_FIND_LIMIT))
    };
    let (page, truncated) = paginate(&filtered, args.offset, limit);
    let default_fields = vec![
        "file".to_owned(),
        "line".to_owned(),
        "kind".to_owned(),
        "name".to_owned(),
        "owner".to_owned(),
        "detail".to_owned(),
    ];
    let fields = parse_field_list(args.fields.as_deref()).unwrap_or(default_fields);
    let target = match files.as_slice() {
        [only] => only.clone(),
        _ => args.paths.first().cloned().unwrap_or_else(|| ".".to_owned()),
    };

    match global.format {
        OutputFormat::Json => {
            let items_json: Vec<String> = page.iter().map(|it| it.to_json(&fields)).collect();
            let count = page.len();
            let data = format!(
                "{{\"target\":{},\"count\":{count},\"total\":{total},\"truncated\":{truncated},\"items\":[{}]}}",
                json_escape(&target),
                items_json.join(","),
            );
            let extra = format!(
                "\"target\":{},\"count\":{count},\"total\":{total},\"truncated\":{truncated},\"items\":[{}]",
                json_escape(&target),
                items_json.join(","),
            );
            Ok(CliOutput::ok(envelope_json(
                true,
                "find",
                revision.as_deref(),
                &data,
                &[],
                &[],
                &extra,
            )))
        }
        OutputFormat::Toon => {
            let mut out = toon_kv(&[
                ("verb", "find".to_owned()),
                ("target", target),
                ("count", page.len().to_string()),
                ("total", total.to_string()),
                ("truncated", truncated.to_string()),
            ]);
            if !args.count_only && !page.is_empty() {
                let headers: Vec<&str> = fields.iter().map(String::as_str).collect();
                let rows: Vec<Vec<String>> = page
                    .iter()
                    .map(|it| fields.iter().map(|k| it.field(k)).collect())
                    .collect();
                out.push_str(&toon_table(&headers, &rows));
            }
            Ok(CliOutput::ok(out))
        }
        OutputFormat::Text | OutputFormat::Compact => {
            if args.count_only {
                return Ok(CliOutput::ok(format!("{total}\n")));
            }
            let mut out = String::new();
            for it in page {
                let owner = if it.owner.is_empty() {
                    String::new()
                } else {
                    format!("{}.", it.owner)
                };
                if it.detail.is_empty() {
                    let _w = writeln!(
                        &mut out,
                        "{}:{} [{}] {owner}{}",
                        it.file, it.line, it.kind, it.name
                    );
                } else {
                    let _w = writeln!(
                        &mut out,
                        "{}:{} [{}] {owner}{} = {}",
                        it.file, it.line, it.kind, it.name, it.detail
                    );
                }
            }
            if !global.quiet && truncated {
                let _w = writeln!(&mut out, "... showing {} of {total} (use --limit/--offset)", page.len());
            }
            Ok(CliOutput::ok(out))
        }
    }
}
