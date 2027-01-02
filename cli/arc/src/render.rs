use std::fmt::Write as _;

use arc_sys::io::json::quote_json_str;
use arc_sys::io::{Diagnostic, Severity};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputFormat {
    #[default]
    Text,
    Compact,
    Json,
    Toon,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CliOutput {
    #[must_use]
    pub const fn ok(stdout: String) -> Self {
        Self {
            exit_code: crate::error::EXIT_OK,
            stdout,
            stderr: String::new(),
        }
    }

    #[must_use]
    pub const fn fail(exit_code: i32, stdout: String, stderr: String) -> Self {
        Self {
            exit_code,
            stdout,
            stderr,
        }
    }
}

#[must_use]
pub fn json_escape(input: &str) -> String {
    quote_json_str(input)
}

#[must_use]
pub fn revision_of(bytes: &[u8]) -> String {
    let hex = blake3::hash(bytes).to_hex().to_string();
    let short = hex.get(..16).unwrap_or(&hex);
    format!("blake3:{short}")
}

#[must_use]
pub fn paint(text: &str, code: &str, enabled: bool) -> String {
    if enabled {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

#[must_use]
pub fn severity_label(sev: Severity) -> &'static str {
    match sev {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
        Severity::Help => "help",
    }
}

#[must_use]
pub fn format_diag(diag: &Diagnostic, format: OutputFormat, color: bool) -> String {
    let sev = severity_label(diag.severity);
    match format {
        OutputFormat::Json => {
            let loc = match &diag.span {
                Some(sp) => format!(
                    "{{\"file\":{},\"line\":{},\"col\":{}}}",
                    json_escape(&sp.file),
                    sp.line,
                    sp.col
                ),
                None => "null".to_owned(),
            };
            format!(
                "{{\"severity\":{},\"code\":{},\"message\":{},\"span\":{}}}",
                json_escape(sev),
                json_escape(&diag.code),
                json_escape(&diag.message),
                loc
            )
        }
        OutputFormat::Compact | OutputFormat::Toon => match &diag.span {
            Some(sp) => format!(
                "{}:{}:{}: {}[{}]: {}",
                sp.file, sp.line, sp.col, sev, diag.code, diag.message
            ),
            None => format!("{}[{}]: {}", sev, diag.code, diag.message),
        },
        OutputFormat::Text => {
            let code_color = match diag.severity {
                Severity::Error => "31;1",
                Severity::Warning => "33;1",
                Severity::Note | Severity::Help => "36;1",
            };
            let head = paint(&format!("{sev}[{}]", diag.code), code_color, color);
            match &diag.span {
                Some(sp) => format!("{head}: {}\n  --> {}:{}:{}", diag.message, sp.file, sp.line, sp.col),
                None => format!("{head}: {}", diag.message),
            }
        }
    }
}

#[must_use]
pub fn err_json(code: i32, message: &str) -> String {
    err_envelope(code, "error", "", message, "arc --help")
}

#[must_use]
pub fn err_envelope(
    exit_code: i32,
    code: &str,
    verb: &str,
    message: &str,
    hint: &str,
) -> String {
    format!(
        "{{\"ok\":false,\"exit_code\":{exit_code},\"code\":{},\"engine\":\"arc\",\"verb\":{},\"error\":{},\"hint\":{}}}\n",
        json_escape(code),
        json_escape(verb),
        json_escape(message),
        json_escape(hint),
    )
}

#[must_use]
pub fn envelope_json(
    ok: bool,
    verb: &str,
    revision: Option<&str>,
    data_json: &str,
    warnings: &[String],
    errors: &[String],
    extra_fields: &str,
) -> String {
    let rev = revision.map_or_else(String::new, |r| format!(",\"revision\":{}", json_escape(r)));
    let warn_j = warnings.iter().map(|w| json_escape(w)).collect::<Vec<_>>().join(",");
    let err_j = errors.iter().map(|e| json_escape(e)).collect::<Vec<_>>().join(",");
    let extra = if extra_fields.is_empty() {
        String::new()
    } else if extra_fields.starts_with(',') {
        extra_fields.to_owned()
    } else {
        format!(",{extra_fields}")
    };
    format!(
        "{{\"ok\":{ok},\"engine\":\"arc\",\"verb\":{}{rev},\"data\":{data_json},\"warnings\":[{warn_j}],\"errors\":[{err_j}]{extra}}}\n",
        json_escape(verb),
    )
}

#[must_use]
pub fn toon_cell(value: &str) -> String {
    if value.contains([',', '\n', '\r', '"']) {
        json_escape(value)
    } else {
        value.to_owned()
    }
}

#[must_use]
pub fn toon_kv(pairs: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (k, v) in pairs {
        let _w = writeln!(&mut out, "{k}: {v}");
    }
    out
}

#[must_use]
pub fn toon_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    let _w = writeln!(&mut out, "[{}]", headers.join(","));
    for row in rows {
        let line: Vec<String> = row.iter().map(|c| toon_cell(c)).collect();
        let _w = writeln!(&mut out, "{}", line.join(","));
    }
    out
}

#[must_use]
pub fn parse_field_list(raw: Option<&str>) -> Option<Vec<String>> {
    let list: Vec<String> = raw?
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    (!list.is_empty()).then_some(list)
}

#[must_use]
pub fn paginate<T>(items: &[T], offset: usize, limit: Option<usize>) -> (&[T], bool) {
    let start = offset.min(items.len());
    let rest = items.get(start..).unwrap_or(&[]);
    match limit {
        Some(n) => {
            let end = n.min(rest.len());
            (rest.get(..end).unwrap_or(&[]), end < rest.len())
        }
        None => (rest, false),
    }
}
