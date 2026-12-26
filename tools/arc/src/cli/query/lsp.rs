use std::path::Path;

use arc_syntax::Lines as _;
use clap::Args as Group;

use crate::Outcome;

#[derive(Group)]
pub(super) struct Args {
    #[arg(help = "Target location formatted as FILE:LINE:COL (1-based)")]
    pub(super) target: String,
    #[arg(long, help = "Print JSON output")]
    pub(super) json: bool,
}

fn parse_location(spec: &str) -> Result<(&str, u32, u32), String> {
    let (rest, col_raw) = spec
        .rsplit_once(':')
        .ok_or_else(|| format!("expected FILE:LINE:COL, got `{spec}`\n"))?;
    let (file, line_raw) = rest
        .rsplit_once(':')
        .ok_or_else(|| format!("expected FILE:LINE:COL, got `{spec}`\n"))?;
    let line = line_raw
        .parse::<u32>()
        .map_err(|err| format!("invalid line number `{line_raw}` in `{spec}`: {err}\n"))?;
    let col = col_raw
        .parse::<u32>()
        .map_err(|err| format!("invalid column number `{col_raw}` in `{spec}`: {err}\n"))?;
    if file.is_empty() || line == 0 || col == 0 {
        return Err(format!("expected 1-based FILE:LINE:COL, got `{spec}`\n"));
    }
    Ok((file, line, col))
}

pub(super) fn complete(args: Args) -> Outcome {
    let (file, line, col) = parse_location(&args.target)?;
    let items = arc_lsp::complete_at(&crate::lsp::host(), Path::new(file), line, col)
        .map_err(|err| format!("{err}\n"))?;
    if args.json {
        let body = serde_json::to_string_pretty(&items).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), true));
    }
    if items.is_empty() {
        return Ok((format!("no completions at {file}:{line}:{col}\n"), true));
    }
    let mut out = String::new();
    out.line(format_args!(
        "completions at {file}:{line}:{col} ({}):",
        items.len()
    ));
    for item in items.iter().take(40) {
        let detail = item
            .detail
            .as_deref()
            .map_or_else(String::new, |d| format!("  {d}"));
        out.line(format_args!("  [{}] {}{detail}", item.kind, item.label));
    }
    if items.len() > 40 {
        out.line(format_args!("  ... and {} more", items.len() - 40));
    }
    Ok((out, true))
}

pub(super) fn hover(args: Args) -> Outcome {
    let (file, line, col) = parse_location(&args.target)?;
    let found = arc_lsp::hover_at(&crate::lsp::host(), Path::new(file), line, col)
        .map_err(|err| format!("{err}\n"))?;
    if args.json {
        let body = serde_json::to_string_pretty(&found).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), true));
    }
    match found {
        Some(entry) => Ok((format!("{}\n", entry.markdown.trim_end()), true)),
        None => Ok((format!("no hover info at {file}:{line}:{col}\n"), true)),
    }
}
