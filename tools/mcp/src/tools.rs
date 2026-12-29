use std::collections::BTreeMap;

use arc_provenance::parse_norm_ref;
use arc_syntax::{Item, ItemKind, ParseError, Span as SyntaxSpan, format_file, parse};
use arc_sys_io::{Diagnostic, Severity, Span as IoSpan};

use crate::error::{McpError, RpcError};
use crate::json::JsonVal;
use crate::protocol::{McpServer, ToolDef, ToolOutput};

pub fn register_builtin_tools(server: &mut McpServer) -> Result<(), McpError> {
    server.register_tool(
        ToolDef {
            name: "arc_fmt".to_owned(),
            description: "Format .arcl 0.1.0 source canonically via arc-syntax".to_owned(),
            input_schema: schema_source_only(),
        },
        tool_arc_fmt,
    )?;
    server.register_tool(
        ToolDef {
            name: "arc_norm_ref".to_owned(),
            description: "Parse and canonicalize engineering standard citations".to_owned(),
            input_schema: schema_norm_ref(),
        },
        tool_arc_norm_ref,
    )?;
    server.register_tool(
        ToolDef {
            name: "arc_parse".to_owned(),
            description: "Parse .arcl 0.1.0 source and return green hash, outline, and errors"
                .to_owned(),
            input_schema: schema_parse(),
        },
        tool_arc_parse,
    )?;
    crate::analysis::register_analysis_tools(server)?;
    crate::playground::register_playground_tools(server)?;
    crate::skill::register_skill_tools(server)?;
    crate::workload::register_workload_tools(server)?;
    Ok(())
}

fn schema_parse() -> JsonVal {
    let props = JsonVal::obj_from([
        ("file", JsonVal::obj_from([("type", JsonVal::from("string"))])),
        (
            "source",
            JsonVal::obj_from([("type", JsonVal::from("string"))]),
        ),
    ]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", props),
        ("required", JsonVal::Arr(vec![JsonVal::from("source")])),
        ("type", JsonVal::from("object")),
    ])
}

fn schema_source_only() -> JsonVal {
    let props = JsonVal::obj_from([(
        "source",
        JsonVal::obj_from([("type", JsonVal::from("string"))]),
    )]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", props),
        ("required", JsonVal::Arr(vec![JsonVal::from("source")])),
        ("type", JsonVal::from("object")),
    ])
}

fn schema_norm_ref() -> JsonVal {
    let props = JsonVal::obj_from([(
        "ref",
        JsonVal::obj_from([("type", JsonVal::from("string"))]),
    )]);
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", props),
        ("required", JsonVal::Arr(vec![JsonVal::from("ref")])),
        ("type", JsonVal::from("object")),
    ])
}

fn reject_unknown_args(
    args: &BTreeMap<String, JsonVal>,
    allowed: &[&str],
) -> Result<(), RpcError> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(RpcError::invalid_params(format!(
                "unexpected argument '{key}'"
            )));
        }
    }
    Ok(())
}

fn optional_str<'a>(
    args: &'a BTreeMap<String, JsonVal>,
    field: &str,
) -> Result<Option<&'a str>, RpcError> {
    match args.get(field) {
        None => Ok(None),
        Some(JsonVal::Str(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(RpcError::invalid_params(format!(
            "argument '{field}' must be a string"
        ))),
    }
}

fn require_str<'a>(
    args: &'a BTreeMap<String, JsonVal>,
    field: &str,
) -> Result<&'a str, RpcError> {
    args.get(field)
        .and_then(JsonVal::as_str)
        .ok_or_else(|| RpcError::invalid_params(format!("missing string argument '{field}'")))
}

fn tool_arc_parse(args: &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError> {
    reject_unknown_args(args, &["source", "file"])?;
    let source = require_str(args, "source")?;
    let file = optional_str(args, "file")?.unwrap_or("<memory>");
    let parsed = parse(source);
    let green_hash = format!("{:016x}", parsed.green.green_hash());
    let header = parsed.file.header.as_ref().map_or(JsonVal::Null, |h| {
        JsonVal::Str(format!(
            "{}.{}.{}",
            h.version.major, h.version.minor, h.version.patch
        ))
    });
    let items: Vec<JsonVal> = parsed
        .file
        .items
        .iter()
        .map(|item| item_to_json(item, source))
        .collect();
    let item_count = i64::try_from(items.len()).unwrap_or(i64::MAX);
    let errors: Vec<JsonVal> = parsed
        .errors
        .iter()
        .map(|err| diagnostic_to_json(&parse_error_to_diag(err, source, file)))
        .collect();
    let ok = errors.is_empty();
    let body = JsonVal::obj_from([
        ("errors", JsonVal::Arr(errors)),
        ("green_hash", JsonVal::Str(green_hash)),
        ("header", header),
        ("item_count", JsonVal::Int(item_count)),
        ("items", JsonVal::Arr(items)),
        ("ok", JsonVal::Bool(ok)),
        ("width", JsonVal::Int(i64::from(parsed.green.width()))),
    ]);
    if ok {
        ToolOutput::ok(body)
    } else {
        ToolOutput::err(body)
    }
}

fn tool_arc_fmt(args: &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError> {
    reject_unknown_args(args, &["source"])?;
    let source = require_str(args, "source")?;
    let parsed = parse(source);
    if !parsed.is_ok() {
        let errors: Vec<JsonVal> = parsed
            .errors
            .iter()
            .map(|err| diagnostic_to_json(&parse_error_to_diag(err, source, "<memory>")))
            .collect();
        let body = JsonVal::obj_from([
            ("errors", JsonVal::Arr(errors)),
            ("ok", JsonVal::Bool(false)),
        ]);
        return ToolOutput::err(body);
    }
    let formatted = format_file(&parsed.file);
    let green_hash = format!("{:016x}", parsed.green.green_hash());
    let changed = formatted != source;
    let body = JsonVal::obj_from([
        ("changed", JsonVal::Bool(changed)),
        ("formatted", JsonVal::Str(formatted)),
        ("green_hash", JsonVal::Str(green_hash)),
        ("ok", JsonVal::Bool(true)),
    ]);
    ToolOutput::ok(body)
}

fn tool_arc_norm_ref(args: &BTreeMap<String, JsonVal>) -> Result<ToolOutput, RpcError> {
    reject_unknown_args(args, &["ref"])?;
    let raw = require_str(args, "ref")?;
    match parse_norm_ref(raw) {
        Ok(norm) => {
            let (family_body, family_code) = norm.family_key();
            let edition = norm.edition.clone().map_or(JsonVal::Null, JsonVal::Str);
            let clause = norm.clause.clone().map_or(JsonVal::Null, JsonVal::Str);
            let body = JsonVal::obj_from([
                ("body", JsonVal::Str(norm.body.clone())),
                ("canonical", JsonVal::Str(norm.canonical_id())),
                ("clause", clause),
                ("code", JsonVal::Str(norm.code.clone())),
                ("dated", JsonVal::Bool(norm.is_dated())),
                ("edition", edition),
                ("family_body", JsonVal::Str(family_body)),
                ("family_code", JsonVal::Str(family_code)),
                ("ok", JsonVal::Bool(true)),
            ]);
            ToolOutput::ok(body)
        }
        Err(err) => {
            let body = JsonVal::obj_from([
                ("error", JsonVal::Str(err.to_string())),
                ("input", JsonVal::Str(raw.to_owned())),
                ("ok", JsonVal::Bool(false)),
            ]);
            ToolOutput::err(body)
        }
    }
}

fn item_to_json(item: &Item, source: &str) -> JsonVal {
    let (kind, name) = item_kind_and_name(&item.kind);
    let span = span_to_json(item.span, source);
    JsonVal::obj_from([
        ("is_pub", JsonVal::Bool(item.is_pub())),
        ("kind", JsonVal::from(kind)),
        ("name", name.map_or(JsonVal::Null, JsonVal::Str)),
        ("span", span),
    ])
}

fn item_kind_and_name(kind: &ItemKind) -> (&'static str, Option<String>) {
    match kind {
        ItemKind::Use(d) => ("use", Some(d.path.segments.join("."))),
        ItemKind::Package(d) => ("package", d.name.clone()),
        ItemKind::Workspace(d) => ("workspace", d.name.clone()),
        ItemKind::Unit(d) => ("unit", Some(d.name.clone())),
        ItemKind::Part(d) => ("part", Some(d.name.clone())),
        ItemKind::Port(d) => ("port", Some(d.name.clone())),
        ItemKind::Fn(d) => ("fn", Some(d.name.clone())),
        ItemKind::Type(d) => ("type", Some(d.name.clone())),
        ItemKind::Enum(d) => ("enum", Some(d.name.clone())),
        ItemKind::Trait(d) => ("trait", Some(d.name.clone())),
        ItemKind::Layer(d) => ("layer", Some(d.name.clone())),
        ItemKind::Invariant(d) => ("invariant", Some(d.name.clone())),
        ItemKind::Prop(d) => ("prop", Some(d.name.clone())),
        ItemKind::Spec(d) => ("spec", Some(d.name.clone())),
        ItemKind::Test(d) => ("test", Some(d.name.clone())),
    }
}

fn span_to_json(span: SyntaxSpan, source: &str) -> JsonVal {
    let (line, col) = span.line_col(source);
    JsonVal::obj_from([
        ("col", JsonVal::Int(i64::from(col))),
        ("end", JsonVal::Int(i64::from(span.end))),
        ("line", JsonVal::Int(i64::from(line))),
        ("start", JsonVal::Int(i64::from(span.start))),
    ])
}

fn parse_error_to_diag(err: &ParseError, source: &str, file: &str) -> Diagnostic {
    let (line, col) = err.span.line_col(source);
    let start = usize::try_from(err.span.start).unwrap_or(source.len());
    let end = usize::try_from(err.span.end).unwrap_or(source.len());
    let io_span = IoSpan::new(file, start, end, line, col);
    Diagnostic::new(Severity::Error, "E_PARSE", err.message.clone()).with_span(io_span)
}

fn diagnostic_to_json(diag: &Diagnostic) -> JsonVal {
    let span_val = diag.span.as_ref().map_or(JsonVal::Null, |sp| {
        JsonVal::obj_from([
            ("col", JsonVal::Int(i64::from(sp.col))),
            ("end", JsonVal::Int(i64::try_from(sp.end).unwrap_or(i64::MAX))),
            ("file", JsonVal::Str(sp.file.clone())),
            ("line", JsonVal::Int(i64::from(sp.line))),
            (
                "start",
                JsonVal::Int(i64::try_from(sp.start).unwrap_or(i64::MAX)),
            ),
        ])
    });
    JsonVal::obj_from([
        ("code", JsonVal::Str(diag.code.clone())),
        ("message", JsonVal::Str(diag.message.clone())),
        ("severity", JsonVal::from(diag.severity.as_str())),
        ("span", span_val),
    ])
}
