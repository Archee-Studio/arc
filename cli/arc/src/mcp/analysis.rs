use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, check_unit};
use arc_compiler::lint::{LintConfig, lint_named_file};
use arc_compiler::syntax::{File, ItemKind, PartMember, parse};

use crate::mcp::error::{McpError, RpcError};
use crate::mcp::json::JsonVal;
use crate::mcp::playground_fs::WorkspaceFs;
use crate::mcp::protocol::{McpServer, ToolDef, ToolOutput};
use crate::mcp::sig::extract_signature;
use crate::mcp::verify::tool_arc_verify;

const MEMORY_FILE: &str = "<memory>.arcl";

pub(crate) fn register_analysis_tools(server: &mut McpServer) -> Result<(), McpError> {
    server.register_workspace_tool(
        ToolDef {
            name: "arc_check".to_owned(),
            description: "Parse, type-check, and lint .arcl source or workspace file".to_owned(),
            input_schema: schema_source_or_path(false),
        },
        tool_arc_check,
    )?;
    server.register_workspace_tool(
        ToolDef {
            name: "arc_sig".to_owned(),
            description:
                "Extract compact public API signature and norm refs from .arcl source or file"
                    .to_owned(),
            input_schema: schema_source_or_path(false),
        },
        tool_arc_sig,
    )?;
    server.register_workspace_tool(
        ToolDef {
            name: "arc_verify".to_owned(),
            description:
                "Evaluate root part invariants in memory with optional numeric param overrides"
                    .to_owned(),
            input_schema: schema_source_or_path(true),
        },
        tool_arc_verify,
    )?;
    Ok(())
}

fn schema_source_or_path(include_params: bool) -> JsonVal {
    let str_schema = JsonVal::obj_from([("type", JsonVal::from("string"))]);
    let mut props = BTreeMap::new();
    props.insert("path".to_owned(), str_schema.clone());
    props.insert("source".to_owned(), str_schema);
    if include_params {
        let params_schema = JsonVal::obj_from([
            (
                "additionalProperties",
                JsonVal::obj_from([("type", JsonVal::from("number"))]),
            ),
            ("type", JsonVal::from("object")),
        ]);
        props.insert("params".to_owned(), params_schema);
    }
    JsonVal::obj_from([
        ("additionalProperties", JsonVal::Bool(false)),
        ("properties", JsonVal::Obj(props)),
        ("type", JsonVal::from("object")),
    ])
}

pub(crate) fn reject_unknown_in(
    args: &BTreeMap<String, JsonVal>,
    allowed: &[&str],
    ctx: Option<&str>,
) -> Result<(), RpcError> {
    for key in args.keys() {
        if !allowed.contains(&key.as_str()) {
            let msg = match ctx {
                Some(label) => format!("unexpected field '{key}' in {label}"),
                None => format!("unexpected argument '{key}'"),
            };
            return Err(RpcError::invalid_params(msg));
        }
    }
    Ok(())
}

pub(crate) fn reject_unknown(
    args: &BTreeMap<String, JsonVal>,
    allowed: &[&str],
) -> Result<(), RpcError> {
    reject_unknown_in(args, allowed, None)
}

fn opt_str<'a>(
    args: &'a BTreeMap<String, JsonVal>,
    field: &str,
) -> Result<Option<&'a str>, RpcError> {
    match args.get(field) {
        None | Some(JsonVal::Null) => Ok(None),
        Some(JsonVal::Str(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(RpcError::invalid_params(format!(
            "argument '{field}' must be a string"
        ))),
    }
}

pub(crate) fn resolve_input(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<(String, String), RpcError> {
    let source_opt = opt_str(args, "source")?;
    let path_opt = opt_str(args, "path")?;
    match (source_opt, path_opt) {
        (Some(src), None) => Ok((MEMORY_FILE.to_owned(), src.to_owned())),
        (None, Some(raw_path)) => {
            let fs_handle = WorkspaceFs::open(root)?;
            let (full_path, norm_path) = fs_handle.resolve_file(raw_path, "path")?;
            if !full_path.exists() {
                return Err(RpcError::invalid_params(format!(
                    "file not found: '{norm_path}'"
                )));
            }
            if !full_path.is_file() {
                return Err(RpcError::invalid_params(format!(
                    "path is not a file: '{norm_path}'"
                )));
            }
            let content = fs::read_to_string(&full_path).map_err(|err| {
                RpcError::internal_error(format!("failed to read '{norm_path}': {err}"))
            })?;
            Ok((norm_path, content))
        }
        (Some(_), Some(_)) => Err(RpcError::invalid_params(
            "provide either 'source' or 'path', not both",
        )),
        (None, None) => Err(RpcError::invalid_params(
            "missing required argument: provide 'source' or 'path'",
        )),
    }
}

fn diag_entry(code: &str, severity: &str, line: u32, col: u32, message: String) -> JsonVal {
    JsonVal::obj_from([
        ("code", JsonVal::from(code)),
        ("col", JsonVal::Int(i64::from(col))),
        ("line", JsonVal::Int(i64::from(line))),
        ("message", JsonVal::Str(message)),
        ("severity", JsonVal::from(severity)),
    ])
}

fn check_error_code(err: &CheckError) -> &'static str {
    match err {
        CheckError::Parse { .. } => "E_PARSE",
        CheckError::DuplicateSymbol { .. } => "E_CHECK_DUP",
        CheckError::UnresolvedSymbol { .. } => "E_CHECK_UNRESOLVED",
        CheckError::UnguardedRecursion { .. } | CheckError::NonDecreasingRecursion { .. } => {
            "E_CHECK_RECURSION"
        }
        CheckError::UnknownType { .. } | CheckError::TypeMismatch { .. } => "E_CHECK_TYPE",
        CheckError::UnknownUnit { .. } => "E_CHECK_UNIT",
        CheckError::DimensionMismatch { .. } => "E_CHECK_DIM",
        CheckError::InvalidPortDomain { .. }
        | CheckError::InvalidPortDirection { .. }
        | CheckError::InvalidPortConnection { .. } => "E_CHECK_PORT",
        CheckError::InvalidNormRef { .. } => "E_CHECK_NORM",
        CheckError::Provenance { .. } => "E_CHECK_PROV",
        CheckError::Air { .. } => "E_CHECK_AIR",
    }
}

fn collect_ast_parts_ports(file: &File) -> (Vec<String>, Vec<String>) {
    let mut parts = BTreeSet::new();
    let mut ports = BTreeSet::new();
    for item in &file.items {
        match &item.kind {
            ItemKind::Part(part) => {
                parts.insert(part.name.clone());
                collect_member_ports(&part.name, &part.members, &mut ports);
            }
            ItemKind::Port(port) => {
                ports.insert(port.name.clone());
            }
            ItemKind::Use(_)
            | ItemKind::Package(_)
            | ItemKind::Workspace(_)
            | ItemKind::Unit(_)
            | ItemKind::Fn(_)
            | ItemKind::Type(_)
            | ItemKind::Enum(_)
            | ItemKind::Trait(_)
            | ItemKind::Layer(_)
            | ItemKind::Invariant(_)
            | ItemKind::Prop(_)
            | ItemKind::Spec(_)
            | ItemKind::Test(_) => {}
        }
    }
    (parts.into_iter().collect(), ports.into_iter().collect())
}

fn collect_member_ports(owner: &str, members: &[PartMember], out: &mut BTreeSet<String>) {
    for member in members {
        match member {
            PartMember::Attributed { member: inner, .. } => {
                collect_member_ports(owner, std::slice::from_ref(inner), out);
            }
            PartMember::Port { name, .. } => {
                out.insert(format!("{owner}.{name}"));
            }
            PartMember::Case { members: inner, .. }
            | PartMember::Sweep { members: inner, .. } => {
                collect_member_ports(owner, inner, out);
            }
            PartMember::If {
                then_members,
                else_members,
                ..
            } => {
                collect_member_ports(owner, then_members, out);
                collect_member_ports(owner, else_members, out);
            }
            PartMember::Let { .. }
            | PartMember::Assign { .. }
            | PartMember::Invariant { .. }
            | PartMember::Solve { .. }
            | PartMember::Eq { .. }
            | PartMember::Rel { .. }
            | PartMember::Minimize { .. }
            | PartMember::Maximize { .. }
            | PartMember::Connect { .. }
            | PartMember::Join { .. }
            | PartMember::Expr { .. } => {}
        }
    }
}

fn tool_arc_check(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["source", "path"])?;
    let (file_label, source) = resolve_input(root, args)?;
    let parsed = parse(&source);
    let mut diagnostics = Vec::new();
    let mut error_count = 0usize;
    let mut warning_count = 0usize;

    for err in &parsed.errors {
        let (line, col) = err.span.line_col(&source);
        error_count = error_count.saturating_add(1);
        diagnostics.push(diag_entry("E_PARSE", "error", line, col, err.message.clone()));
    }

    let (parts, ports) = if parsed.errors.is_empty() {
        let pkg_name = file_label
            .rsplit('/')
            .next()
            .unwrap_or("module")
            .trim_end_matches(".arcl");
        let unit_name = if pkg_name.is_empty() {
            "module"
        } else {
            pkg_name
        };
        match check_unit(
            unit_name,
            SemVer::new(0, 1, 0),
            &[(file_label.as_str(), source.as_str())],
        ) {
            Ok(checked) => {
                let mut part_set = BTreeSet::new();
                let mut port_set = BTreeSet::new();
                for name in checked.ports.keys() {
                    port_set.insert(name.clone());
                }
                for (part_name, part) in &checked.parts {
                    part_set.insert(part_name.clone());
                    for port_name in part.ports.keys() {
                        port_set.insert(format!("{part_name}.{port_name}"));
                    }
                }
                (
                    part_set.into_iter().collect::<Vec<String>>(),
                    port_set.into_iter().collect::<Vec<String>>(),
                )
            }
            Err(err) => {
                let (line, col) = err.span().map_or((0, 0), |sp| sp.line_col(&source));
                error_count = error_count.saturating_add(1);
                diagnostics.push(diag_entry(
                    check_error_code(&err),
                    "error",
                    line,
                    col,
                    err.to_string(),
                ));
                collect_ast_parts_ports(&parsed.file)
            }
        }
    } else {
        collect_ast_parts_ports(&parsed.file)
    };

    if parsed.errors.is_empty() {
        let report = lint_named_file(&file_label, &source, &LintConfig::new());
        for finding in report.findings {
            let (line, col) = finding
                .diagnostic
                .span
                .as_ref()
                .map_or((0, 0), |sp| (sp.line, sp.col));
            let severity = finding.diagnostic.severity.as_str();
            if severity == "error" {
                error_count = error_count.saturating_add(1);
            } else if severity == "warning" {
                warning_count = warning_count.saturating_add(1);
            }
            diagnostics.push(diag_entry(
                finding.rule.code(),
                severity,
                line,
                col,
                finding.diagnostic.message,
            ));
        }
    }

    let ok = error_count == 0;
    let body = JsonVal::obj_from([
        ("diagnostics", JsonVal::Arr(diagnostics)),
        (
            "error_count",
            JsonVal::Int(i64::try_from(error_count).unwrap_or(i64::MAX)),
        ),
        ("ok", JsonVal::Bool(ok)),
        (
            "parts",
            JsonVal::Arr(parts.into_iter().map(JsonVal::Str).collect()),
        ),
        (
            "ports",
            JsonVal::Arr(ports.into_iter().map(JsonVal::Str).collect()),
        ),
        (
            "warning_count",
            JsonVal::Int(i64::try_from(warning_count).unwrap_or(i64::MAX)),
        ),
    ]);
    if ok {
        ToolOutput::ok(body)
    } else {
        ToolOutput::err(body)
    }
}

fn tool_arc_sig(
    root: &Path,
    args: &BTreeMap<String, JsonVal>,
) -> Result<ToolOutput, RpcError> {
    reject_unknown(args, &["source", "path"])?;
    let (file_label, source) = resolve_input(root, args)?;
    let parsed = parse(&source);
    if !parsed.errors.is_empty() {
        let errors: Vec<JsonVal> = parsed
            .errors
            .iter()
            .map(|err| {
                let (line, col) = err.span.line_col(&source);
                diag_entry("E_PARSE", "error", line, col, err.message.clone())
            })
            .collect();
        let body = JsonVal::obj_from([
            ("errors", JsonVal::Arr(errors)),
            ("file", JsonVal::Str(file_label)),
            ("ok", JsonVal::Bool(false)),
        ]);
        return ToolOutput::err(body);
    }
    let report = extract_signature(&parsed.file, source.len());
    let body = JsonVal::obj_from([
        ("file", JsonVal::Str(file_label)),
        (
            "norm_refs",
            JsonVal::Arr(report.norm_refs.into_iter().map(JsonVal::Str).collect()),
        ),
        ("ok", JsonVal::Bool(true)),
        (
            "pub_count",
            JsonVal::Int(i64::try_from(report.pub_count).unwrap_or(i64::MAX)),
        ),
        (
            "raw_bytes",
            JsonVal::Int(i64::try_from(report.raw_bytes).unwrap_or(i64::MAX)),
        ),
        (
            "sig_bytes",
            JsonVal::Int(i64::try_from(report.sig_bytes).unwrap_or(i64::MAX)),
        ),
        ("signature", JsonVal::Str(report.signature)),
    ]);
    ToolOutput::ok(body)
}
