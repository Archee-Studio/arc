#[path = "fmt/fix.rs"]
mod fix;

use std::path::{Path, PathBuf};

use arc_syntax::{DEFAULT_MAX_WIDTH, FormatOptions, Lines as _, Source, format_with, keep, parse};

use crate::Outcome;

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(help = "A .arcl/.arql file or a folder to scan recursively")]
    paths: Vec<String>,
    #[arg(
        long,
        help = "Exit 1 and list files that need formatting instead of rewriting them"
    )]
    check: bool,
    #[arg(long, help = "Apply safe canonicalization rewrites before formatting")]
    fix: bool,
    #[arg(
        long,
        default_value_t = DEFAULT_MAX_WIDTH,
        value_name = "N",
        help = "Maximum line width for formatting and checks"
    )]
    width: usize,
}

fn skip_dir(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(".git" | "target" | "node_modules")
    )
}

fn is_arc_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("arcl" | "arql")
    )
}

fn collect_dir(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}\n", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("read entry {}: {err}\n", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if !skip_dir(&path) {
                collect_dir(&path, out)?;
            }
            continue;
        }
        if is_arc_file(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn gather(inputs: &[String]) -> Result<Vec<PathBuf>, String> {
    let defaults = [".".to_owned()];
    let list = if inputs.is_empty() {
        &defaults[..]
    } else {
        inputs
    };
    let mut files = Vec::new();
    for raw in list {
        let path = Path::new(raw);
        if !path.exists() {
            return Err(format!("path not found: {raw}\n"));
        }
        if path.is_file() {
            if !is_arc_file(path) {
                return Err(format!("`{raw}` is not a .arcl or .arql file\n"));
            }
            files.push(path.to_path_buf());
        } else if path.is_dir() {
            collect_dir(path, &mut files)?;
        } else {
            return Err(format!("`{raw}` is not a .arcl or .arql file or folder\n"));
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

#[derive(Clone, Copy)]
pub(crate) enum FixMode {
    Off,
    Apply,
}

#[cfg(test)]
pub(crate) fn format_with_width(name: &str, text: &str, width: usize) -> Result<String, String> {
    format_with_options(name, text, width, FixMode::Off)
}

pub(crate) fn format_with_options(
    name: &str,
    text: &str,
    width: usize,
    mode: FixMode,
) -> Result<String, String> {
    if width == 0 {
        return Err("--width must be greater than 0\n".to_owned());
    }
    let source = Source::new(name, text);
    let (_, reports) = parse(&source);
    if !reports.is_empty() {
        return Err(crate::folder::find::shown(&reports));
    }
    let (prepared, changed) = if matches!(mode, FixMode::Apply) {
        let (rewritten, did_change) = fix::canonicalize(name, text);
        (did_change.then_some(rewritten), did_change)
    } else {
        (None, false)
    };
    let input_text = prepared.as_deref().unwrap_or(text);
    let formatted = format_with(
        &Source::new(name, input_text),
        FormatOptions { max_width: width },
    );
    if formatted == input_text && (!changed || prepared.is_some()) {
        return Ok(formatted);
    }
    let (_, check_reports) = parse(&Source::new(name, &formatted));
    if check_reports.is_empty() {
        Ok(formatted)
    } else {
        Err(crate::folder::find::shown(&check_reports))
    }
}

pub(super) fn run(args: Args) -> Outcome {
    if args.width == 0 {
        return Err("--width must be greater than 0\n".to_owned());
    }
    let files = gather(&args.paths)?;
    let mut drifted = Vec::new();
    let mut rewritten = Vec::new();
    for path in files {
        let raw = std::fs::read_to_string(&path)
            .map_err(|err| format!("read {}: {err}\n", path.display()))?;
        let display = path.to_string_lossy().replace('\\', "/");
        let mode = if args.fix {
            FixMode::Apply
        } else {
            FixMode::Off
        };
        let formatted = format_with_options(&display, &raw, args.width, mode)?;
        if formatted != raw {
            if args.check {
                drifted.push(display);
            } else {
                keep(&path, formatted.as_bytes())
                    .map_err(|err| format!("write {}: {err}\n", path.display()))?;
                rewritten.push(display);
            }
        }
    }
    if args.check {
        let mut out = String::new();
        for file in &drifted {
            out.line(format_args!("{file}"));
        }
        return Ok((out, drifted.is_empty()));
    }
    let mut out = String::new();
    for file in &rewritten {
        out.line(format_args!("formatted {file}"));
    }
    Ok((out, true))
}

#[cfg(test)]
#[path = "fmt.test.rs"]
mod tests;
