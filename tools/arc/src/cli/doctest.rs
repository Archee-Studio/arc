use std::fs;
use std::path::{Path, PathBuf};

use arc_syntax::{Lines as _, Source, parse};
use serde::Serialize;

use crate::Outcome;
use crate::verify::{Detail, FastMode, FastView, HeadroomMode, fast};

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(long, help = "Extract and parse (or --verify) fenced arcl/arc blocks")]
    test: bool,
    #[arg(long, help = "Run fast semantic verification on each runnable block")]
    verify: bool,
    #[arg(long, help = "Print results as JSON")]
    json: bool,
    #[arg(help = "Markdown file or folder to scan (defaults to docs and README.md)")]
    paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DocBlock {
    file: String,
    line: usize,
    code: String,
    ignore: bool,
    no_run: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct Failure {
    file: String,
    line: usize,
    message: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct Summary {
    pub(crate) passed: usize,
    pub(crate) failed: usize,
    pub(crate) ignored: usize,
    pub(crate) failures: Vec<Failure>,
}

fn is_arc_lang(token: &str) -> bool {
    matches!(token, "arcl" | "arc")
}

fn extract_blocks(file: &str, markdown: &str) -> Vec<DocBlock> {
    let mut blocks = Vec::new();
    let mut in_fence = false;
    let mut fence_marker = String::new();
    let mut start_line = 0_usize;
    let mut ignore = false;
    let mut no_run = false;
    let mut buf = String::new();

    for (idx, line) in markdown.lines().enumerate() {
        let trimmed = line.trim_start();
        if !in_fence {
            let ticks = trimmed.bytes().take_while(|&b| b == b'`').count();
            if ticks >= 3 {
                let info = trimmed.get(ticks..).unwrap_or("").trim();
                let mut tags = info.split(|c: char| c.is_whitespace() || c == ',');
                let lang = tags.next().unwrap_or("");
                if is_arc_lang(lang) {
                    in_fence = true;
                    fence_marker = "`".repeat(ticks);
                    start_line = idx + 1;
                    ignore = false;
                    no_run = false;
                    buf.clear();
                    for tag in tags.filter(|t| !t.is_empty()) {
                        match tag {
                            "ignore" => ignore = true,
                            "no_run" => no_run = true,
                            _ => {}
                        }
                    }
                }
            }
            continue;
        }
        if trimmed.starts_with(&fence_marker)
            && trimmed
                .get(fence_marker.len()..)
                .is_some_and(|rest| rest.trim().is_empty())
        {
            blocks.push(DocBlock {
                file: file.to_owned(),
                line: start_line,
                code: buf.clone(),
                ignore,
                no_run,
            });
            in_fence = false;
            fence_marker.clear();
            buf.clear();
        } else {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    blocks
}

fn collect_markdown(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(path.to_path_buf());
        }
        return Ok(());
    }
    if !path.is_dir() {
        return Ok(());
    }
    let entries =
        fs::read_dir(path).map_err(|err| format!("read dir {}: {err}\n", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("read entry {}: {err}\n", path.display()))?;
        let child = entry.path();
        if child.is_dir() {
            let skip = matches!(
                child.file_name().and_then(|n| n.to_str()),
                Some(".git" | "target" | "node_modules")
            );
            if !skip {
                collect_markdown(&child, out)?;
            }
        } else if child.extension().and_then(|e| e.to_str()) == Some("md") {
            out.push(child);
        }
    }
    Ok(())
}

fn gather_files(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    if paths.is_empty() {
        for default_path in ["docs", "README.md"] {
            let candidate = Path::new(default_path);
            if candidate.exists() {
                collect_markdown(candidate, &mut files)?;
            }
        }
    } else {
        for raw in paths {
            let candidate = Path::new(raw);
            if !candidate.exists() {
                return Err(format!("path not found: {raw}\n"));
            }
            collect_markdown(candidate, &mut files)?;
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn has_arc_header(code: &str) -> bool {
    code.lines()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim_start().starts_with("arc "))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    ParseOnly,
    Verify,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Text,
    Json,
}

fn verify_block(block: &DocBlock, index: usize) -> Result<(), String> {
    static NEXT_BLOCK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let seq = NEXT_BLOCK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("arc_doctest_{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|err| format!("create temp dir: {err}"))?;
    let file = dir.join(format!("block_{index}_{seq}.arcl"));
    fs::write(&file, &block.code).map_err(|err| format!("write temp block: {err}"))?;
    let view = FastView {
        mode: FastMode::Text,
        detail: Detail::Slim,
        only: &[],
        headroom: HeadroomMode::Summary,
        errors: crate::verify::CascadeErrors::Suppress,
        diagnostics: false,
    };
    let result = fast(file.to_string_lossy().as_ref(), &[], None, None, view);
    if let Err(err) = fs::remove_file(&file) {
        let _ignored = err;
    }
    match result {
        Ok((_, true)) => Ok(()),
        Ok((text, false)) => Err(text.lines().next().unwrap_or("verify failed").to_owned()),
        Err(broken) => Err(broken
            .shown()
            .lines()
            .next()
            .unwrap_or("verify error")
            .to_owned()),
    }
}

pub(crate) fn test_paths(paths: &[String], mode: Mode) -> Result<Summary, String> {
    let files = gather_files(paths)?;
    let mut summary = Summary {
        passed: 0,
        failed: 0,
        ignored: 0,
        failures: Vec::new(),
    };
    let mut temp_index = 0_usize;
    for path in files {
        let display = path.to_string_lossy().into_owned();
        let text = fs::read_to_string(&path).map_err(|err| format!("read {display}: {err}\n"))?;
        for block in extract_blocks(&display, &text) {
            if block.ignore {
                summary.ignored += 1;
                continue;
            }
            if !has_arc_header(&block.code) {
                summary.ignored += 1;
                continue;
            }
            let name = format!("{}:{}", block.file, block.line);
            let source = Source::new(name.as_str(), block.code.clone());
            let (_, reports) = parse(&source);
            if let Some(first) = reports.first() {
                summary.failed += 1;
                summary.failures.push(Failure {
                    file: block.file,
                    line: block.line,
                    message: first.message.clone(),
                });
                continue;
            }
            if mode == Mode::Verify && !block.no_run {
                temp_index += 1;
                if let Err(message) = verify_block(&block, temp_index) {
                    summary.failed += 1;
                    summary.failures.push(Failure {
                        file: block.file,
                        line: block.line,
                        message,
                    });
                    continue;
                }
            }
            summary.passed += 1;
        }
    }
    Ok(summary)
}

fn format_summary(summary: &Summary, format: OutputFormat) -> Result<String, String> {
    if format == OutputFormat::Json {
        return serde_json::to_string_pretty(summary)
            .map(|mut s| {
                s.push('\n');
                s
            })
            .map_err(|err| format!("{err}\n"));
    }
    let mut out = String::new();
    for fail in &summary.failures {
        out.line(format_args!(
            "FAIL {}:{}: {}",
            fail.file, fail.line, fail.message
        ));
    }
    out.line(format_args!(
        "doctest: {} passed, {} failed, {} ignored",
        summary.passed, summary.failed, summary.ignored
    ));
    Ok(out)
}

pub(super) fn run(args: Args) -> Outcome {
    if !args.test {
        return Err("pass `--test` to run markdown doctests\n".to_owned());
    }
    let mode = if args.verify {
        Mode::Verify
    } else {
        Mode::ParseOnly
    };
    let summary = test_paths(&args.paths, mode)?;
    let ok = summary.failed == 0;
    let format = if args.json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    let text = format_summary(&summary, format)?;
    Ok((text, ok))
}

#[cfg(test)]
#[path = "doctest.test.rs"]
mod tests;
