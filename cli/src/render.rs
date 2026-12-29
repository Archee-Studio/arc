use std::fmt::Write as _;

use arc_sys_io::{Diagnostic, Severity};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputFormat {
    #[default]
    Tty,
    Compact,
    Json,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorMode {
    #[default]
    Auto,
    Always,
    Never,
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
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let code = u32::from(c);
                let _w = write!(&mut out, "\\u{code:04x}");
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[must_use]
pub fn use_color(mode: ColorMode) -> bool {
    match mode {
        ColorMode::Always => true,
        ColorMode::Never | ColorMode::Auto => false,
    }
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
        OutputFormat::Compact => match &diag.span {
            Some(sp) => format!(
                "{}:{}:{}: {}[{}]: {}",
                sp.file, sp.line, sp.col, sev, diag.code, diag.message
            ),
            None => format!("{}[{}]: {}", sev, diag.code, diag.message),
        },
        OutputFormat::Tty => {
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
    format!(
        "{{\"ok\":false,\"exit_code\":{code},\"error\":{}}}\n",
        json_escape(message)
    )
}
