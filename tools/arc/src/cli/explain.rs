use arc_syntax::{CODES, DiagnosticCode, lookup_code};

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(help = "Diagnostic code to explain, such as E0104, W0101 or ARC1002")]
    pub(super) code: Option<String>,
    #[arg(long, help = "List all registered diagnostic codes")]
    pub(super) list: bool,
    #[arg(long, help = "Print the explanation as JSON")]
    pub(super) json: bool,
}

fn format_entry(entry: &DiagnosticCode) -> String {
    format!(
        "{} [{}] — {}\n\n{}\n\nexample:\n  {}\n\nfix:\n  {}\n",
        entry.code, entry.category, entry.title, entry.summary, entry.example, entry.fix
    )
}

fn format_list() -> String {
    let mut out = String::new();
    for entry in CODES {
        out.push_str(entry.code);
        out.push_str("  ");
        out.push_str(entry.category);
        out.push_str("  ");
        out.push_str(entry.title);
        out.push('\n');
    }
    out
}

pub(super) fn run(args: Args) -> Result<(String, bool), String> {
    if args.list || args.code.is_none() {
        let text = if args.json {
            let body = serde_json::to_string_pretty(CODES).map_err(|err| format!("{err}\n"))?;
            format!("{body}\n")
        } else {
            format_list()
        };
        return Ok((text, true));
    }
    let requested = args.code.unwrap_or_default();
    let Some(entry) = lookup_code(&requested) else {
        return Err(format!(
            "unknown diagnostic code `{requested}`\n    fix: run `arc explain --list` to see every code, E and W codes and the ARC codes\n"
        ));
    };
    let text = if args.json {
        let body = serde_json::to_string_pretty(entry).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        format_entry(entry)
    };
    Ok((text, true))
}

#[cfg(test)]
#[path = "explain.test.rs"]
mod tests;
