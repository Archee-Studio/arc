use crate::args::ops::{parse_check, parse_edit, parse_find, parse_pkg, parse_run};
use crate::args::{Command, next_val, push_csv};
use crate::error::DriveError;

pub fn parse_verb(verb: &str, args: &[String]) -> Result<Command, DriveError> {
    match verb {
        "show" => parse_show(args),
        "find" => parse_find(args),
        "check" => parse_check(args),
        "edit" => parse_edit(args),
        "build" => crate::args::build::parse_build(args),
        "diff" => crate::cmd::diff::parse_diff(args),
        "run" => parse_run(args),
        "test" => crate::args::test::parse_test(args),
        "new" => parse_new(args),
        "fmt" => parse_fmt(args),
        "pkg" => parse_pkg(args),
        "lsp" => parse_stdio_verb(args, Command::Lsp),
        "mcp" => parse_stdio_verb(args, Command::Mcp),
        "guide" => parse_guide(args),
        "inspect" => Err(DriveError::Usage(
            "unknown command `inspect` (use `arc show`)".to_owned(),
        )),
        "prove" => Err(DriveError::Usage(
            "unknown command `prove` (use `arc run --with prove` or `arc test`)".to_owned(),
        )),
        "import" => Err(DriveError::Usage(
            "unknown command `import` (use `arc build <FILE> --to arcl -o <OUT>`)".to_owned(),
        )),
        "c" => Err(DriveError::Usage(
            "unknown command `c` (use `arc check`)".to_owned(),
        )),
        "t" => Err(DriveError::Usage(
            "unknown command `t` (use `arc test`)".to_owned(),
        )),
        "b" => Err(DriveError::Usage(
            "unknown command `b` (use `arc build`)".to_owned(),
        )),
        other => Err(DriveError::Usage(format!(
            "unknown command `{other}` (run `arc --help`)"
        ))),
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
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `guide`"
            )));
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
            return Err(DriveError::Usage(format!(
                "unexpected positional `{arg}` for `new`"
            )));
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
    let mut with = Vec::new();
    let mut fields = None;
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
            "--with" => {
                let mut last = at.saturating_sub(1);
                push_csv(&mut with, &next_val(args, &mut last, arg)?);
                at = last.saturating_add(1);
            }
            "--fields" => {
                let mut last = at.saturating_sub(1);
                fields = Some(next_val(args, &mut last, arg)?);
                at = last.saturating_add(1);
            }
            joined if joined.starts_with("--out=") => {
                out = joined.strip_prefix("--out=").map(str::to_owned);
            }
            joined if joined.starts_with("--since=") => {
                since = joined.strip_prefix("--since=").map(str::to_owned);
            }
            joined if joined.starts_with("--with=") => {
                if let Some(v) = joined.strip_prefix("--with=") {
                    push_csv(&mut with, v);
                }
            }
            joined if joined.starts_with("--fields=") => {
                fields = joined.strip_prefix("--fields=").map(str::to_owned);
            }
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
    for spec in &with {
        match spec.as_str() {
            "unfold" => unfold = true,
            "sig" => sig = true,
            "ports" => ports = true,
            "provenance" => provenance = true,
            "callers" => callers = true,
            "docs" => docs = true,
            "deps" => deps = true,
            "outline" => outline = true,
            "props" | "ir" | "bom" | "mass" | "ast" => {}
            other => {
                return Err(DriveError::Usage(format!(
                    "unknown --with `{other}` for `show` (props|ir|bom|mass|ast|deps|ports|outline|docs|sig|provenance|callers|unfold)"
                )));
            }
        }
    }
    if unfold {
        return match (
            pos.as_slice(),
            sig || ports || provenance || callers || docs || deps || outline,
        ) {
            ([file], false) => Ok(Command::Unfold {
                file: file.clone(),
                out,
                since,
            }),
            _ => Err(DriveError::Usage(
                "`--unfold` takes one .arcl file and no other show flag: `arc show FILE.arcl --unfold [--since REV] [-o DIR]`".to_owned(),
            )),
        };
    }
    if since.is_some() {
        return Err(DriveError::Usage(
            "`--since` belongs to `--unfold`: `arc show FILE.arcl --unfold --since REV`".to_owned(),
        ));
    }
    if out.is_some() {
        return Err(DriveError::Usage(
            "`-o` belongs to `--unfold`: `arc show FILE.arcl --unfold -o DIR`".to_owned(),
        ));
    }
    let symbol_flag = sig || provenance || callers;
    let map_flag = deps || outline;
    let wants_model_with = with
        .iter()
        .any(|s| matches!(s.as_str(), "props" | "ir" | "bom" | "mass" | "ast"));
    let names_a_path = pos.first().is_none_or(|p| {
        p == "."
            || p.contains('/')
            || p.ends_with(".arcl")
            || crate::cmd::asset::is_asset_path(p)
    });
    if map_flag || wants_model_with || (names_a_path && !symbol_flag) {
        if symbol_flag {
            return Err(DriveError::Usage("symbol flags need a symbol name".to_owned()));
        }
        return Ok(Command::Map {
            paths: pos,
            deps,
            ports,
            outline,
            docs,
            with,
            fields,
        });
    }
    let Some(symbol) = pos.first().cloned() else {
        return Err(DriveError::Usage("`arc show` requires a symbol name or path".to_owned()));
    };
    Ok(Command::Show {
        symbol,
        path: pos.get(1).cloned(),
        sig,
        ports,
        provenance,
        callers,
        docs,
        with,
        fields,
    })
}
