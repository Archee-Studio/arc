use crate::args::ops::{parse_check, parse_pkg};
use crate::args::{Command, next_val};
use crate::error::DriveError;

pub fn parse_verb(verb: &str, args: &[String]) -> Result<Command, DriveError> {
    match verb {
        "new" => parse_new(args),
        "check" | "c" => parse_check(args),
        "build" | "b" => crate::args::build::parse_build(args),
        "diff" => crate::cmd::diff::parse_diff(args),
        "test" | "t" => crate::args::test::parse_test(args),
        "fmt" => parse_fmt(args),
        "show" => parse_show(args),
        "import" => parse_import(args),
        "pkg" => parse_pkg(args),
        "run" => crate::cmd::playground::parse_playground(args),
        "lsp" => parse_stdio_verb(args, Command::Lsp),
        "mcp" => parse_stdio_verb(args, Command::Mcp),
        "guide" => parse_guide(args),
        other => Err(DriveError::Usage(format!("unknown command `{other}` (run `arc --help`)"))),
    }
}

fn parse_guide(args: &[String]) -> Result<Command, DriveError> {
    let mut topic = None;
    let mut after_dd = false;
    for arg in args {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if topic.is_none() {
            topic = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `guide`")));
        }
    }
    Ok(Command::Guide { topic })
}

fn parse_stdio_verb(args: &[String], cmd: Command) -> Result<Command, DriveError> {
    for arg in args {
        if arg != "--stdio" {
            return Err(DriveError::Usage(format!("unknown flag `{arg}`")));
        }
    }
    Ok(cmd)
}

fn parse_new(args: &[String]) -> Result<Command, DriveError> {
    let mut path: Option<String> = None;
    let mut lib = false;
    let mut workspace = false;
    let mut name = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
            i = i.saturating_add(1);
            continue;
        }
        if !after_dd {
            if arg == "--lib" {
                lib = true;
                i = i.saturating_add(1);
                continue;
            } else if arg == "--workspace" {
                workspace = true;
                i = i.saturating_add(1);
                continue;
            } else if arg == "--name" {
                name = Some(next_val(args, &mut i, arg)?);
                i = i.saturating_add(1);
                continue;
            } else if let Some(v) = arg.strip_prefix("--name=") {
                name = Some(v.to_owned());
                i = i.saturating_add(1);
                continue;
            } else if arg.starts_with('-') {
                return Err(DriveError::Usage(format!("unknown flag `{arg}` for `new`")));
            }
        }
        if path.is_none() {
            path = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `new`")));
        }
        i = i.saturating_add(1);
    }
    Ok(Command::New {
        path: path.unwrap_or_else(|| "arc_project".to_owned()),
        lib,
        workspace,
        name,
    })
}

fn parse_fmt(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut check = false;
    let mut after_dd = false;
    for arg in args {
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--check" {
            check = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `fmt`")));
        } else {
            paths.push(arg.clone());
        }
    }
    Ok(Command::Fmt { paths, check })
}

fn parse_show(args: &[String]) -> Result<Command, DriveError> {
    let mut pos = Vec::new();
    let mut sig = false;
    let mut ports = false;
    let mut provenance = false;
    let mut callers = false;
    let mut docs = false;
    let mut deps = false;
    let mut outline = false;
    let mut after_dd = false;
    let mut unfold = false;
    let mut out = None;
    let mut since = None;
    let mut at = 0_usize;
    while let Some(arg) = args.get(at) {
        at = at.saturating_add(1);
        if after_dd {
            pos.push(arg.clone());
            continue;
        }
        match arg.as_str() {
            "--" => after_dd = true,
            "--unfold" => unfold = true,
            "-o" | "--out" => {
                let mut last = at.saturating_sub(1);
                out = Some(next_val(args, &mut last, arg)?);
                at = last.saturating_add(1);
            }
            "--since" => {
                let mut last = at.saturating_sub(1);
                since = Some(next_val(args, &mut last, arg)?);
                at = last.saturating_add(1);
            }
            joined if joined.starts_with("--out=") => out = joined.strip_prefix("--out=").map(str::to_owned),
            joined if joined.starts_with("--since=") => since = joined.strip_prefix("--since=").map(str::to_owned),
            "--sig" => sig = true,
            "--ports" => ports = true,
            "--provenance" => provenance = true,
            "--callers" => callers = true,
            "--docs" => docs = true,
            "--deps" => deps = true,
            "--outline" => outline = true,
            flag if flag.starts_with('-') => {
                return Err(DriveError::Usage(format!("unknown flag `{flag}` for `show`")));
            }
            _ => pos.push(arg.clone()),
        }
    }
    if unfold {
        return match (pos.as_slice(), sig || ports || provenance || callers || docs || deps || outline) {
            ([file], false) => Ok(Command::Unfold { file: file.clone(), out, since }),
            _ => Err(DriveError::Usage(
                "`--unfold` takes one .arcl file and no other show flag: `arc show FILE.arcl --unfold [--since REV] [-o DIR]`".to_owned(),
            )),
        };
    }
    if since.is_some() {
        return Err(DriveError::Usage("`--since` belongs to `--unfold`: `arc show FILE.arcl --unfold --since REV`".to_owned()));
    }
    if out.is_some() {
        return Err(DriveError::Usage("`-o` belongs to `--unfold`: `arc show FILE.arcl --unfold -o DIR`".to_owned()));
    }
    let symbol_flag = sig || provenance || callers;
    let map_flag = deps || outline;
    let names_a_path = pos
        .first()
        .is_none_or(|p| p == "." || p.contains('/') || p.ends_with(".arcl"));
    if map_flag || (names_a_path && !symbol_flag) {
        if symbol_flag {
            return Err(DriveError::Usage("symbol flags need a symbol name".to_owned()));
        }
        return Ok(Command::Map { paths: pos, deps, ports, outline, docs });
    }
    let Some(symbol) = pos.first().cloned() else {
        return Err(DriveError::Usage("`arc show` requires a symbol name".to_owned()));
    };
    Ok(Command::Show {
        symbol,
        path: pos.get(1).cloned(),
        sig,
        ports,
        provenance,
        callers,
        docs,
    })
}

fn parse_import(args: &[String]) -> Result<Command, DriveError> {
    let mut file = None;
    let mut out = None;
    let mut dry_run = false;
    let mut report = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && (arg == "-o" || arg == "--out") {
            out = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--out=")
        {
            out = Some(v.to_owned());
        } else if !after_dd && arg == "--dry-run" {
            dry_run = true;
        } else if !after_dd && arg == "--report" {
            report = true;
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `import`")));
        } else if file.is_none() {
            file = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `import`")));
        }
        i = i.saturating_add(1);
    }
    let Some(file) = file else {
        return Err(DriveError::Usage("`arc import` requires a file path".to_owned()));
    };
    Ok(Command::Import { file, out, dry_run, report })
}
