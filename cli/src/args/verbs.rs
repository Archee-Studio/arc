use crate::args::ops::{parse_cache, parse_pkg, parse_rewrite};
use crate::args::{Command, next_val};
use crate::error::DriveError;

pub fn parse_verb(verb: &str, args: &[String]) -> Result<Command, DriveError> {
    match verb {
        "new" => parse_new(args),
        "check" | "c" => parse_check(args),
        "build" | "b" => crate::scene::focus_2d::parse_build(args),
        "diff" => crate::cmd::diff::parse_diff(args),
        "link" => parse_link(args),
        "test" | "t" => parse_test(args),
        "prove" => parse_prove(args),
        "lint" => parse_lint(args),
        "fmt" => parse_fmt(args),
        "map" => parse_map(args),
        "show" => parse_show(args),
        "import" => parse_import(args),
        "export" => crate::scene::focus_2d::parse_export(args),
        "rewrite" => parse_rewrite(args),
        "pkg" => parse_pkg(args),
        "playground" => crate::cmd::playground::parse_playground(args),
        "cache" => parse_cache(args),
        "lsp" => parse_stdio_verb(args, Command::Lsp),
        "mcp" => parse_stdio_verb(args, Command::Mcp),
        "guide" => parse_guide(args),
        "skill" => crate::cmd::skill::parse_skill(args),
        "gate" => crate::cmd::gate::parse_gate(args),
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

fn parse_check(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut strict_release = false;
    let mut package_check = false;
    let mut explain = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--strict-release" {
            strict_release = true;
        } else if arg == "--package-check" {
            package_check = true;
        } else if arg == "--explain" {
            explain = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--explain=") {
            explain = Some(v.to_owned());
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `check`")));
        } else {
            paths.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Check {
        paths,
        strict_release,
        package_check,
        explain,
    })
}

fn parse_link(args: &[String]) -> Result<Command, DriveError> {
    let mut units = Vec::new();
    let mut out = None;
    let mut eco = None;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if after_dd {
            units.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "-o" || arg == "--out" {
            out = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--out=") {
            out = Some(v.to_owned());
        } else if arg == "--eco" {
            eco = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--eco=") {
            eco = Some(v.to_owned());
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `link`")));
        } else {
            units.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    if units.is_empty() {
        return Err(DriveError::Usage("`arc link` requires at least one unit path".to_owned()));
    }
    Ok(Command::Link { units, out, eco })
}

fn parse_test(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut filter = None;
    let mut seed = 0_u64;
    let mut replay = None;
    let mut fail_fast = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--seed" {
            let v = next_val(args, &mut i, arg)?;
            seed = v.parse::<u64>().map_err(|err| DriveError::Usage(format!("invalid --seed `{v}`: {err}")))?;
        } else if let Some(v) = arg.strip_prefix("--seed=") {
            seed = v.parse::<u64>().map_err(|err| DriveError::Usage(format!("invalid --seed `{v}`: {err}")))?;
        } else if arg == "--replay" {
            replay = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--replay=") {
            replay = Some(v.to_owned());
        } else if arg == "--filter" {
            filter = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--filter=") {
            filter = Some(v.to_owned());
        } else if arg == "-x" {
            fail_fast = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `test`")));
        } else {
            paths.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Test { paths, filter, seed, replay, fail_fast })
}

fn parse_prove(args: &[String]) -> Result<Command, DriveError> {
    let mut path = None;
    let mut export_lean = None;
    let mut strict_assumptions = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if !after_dd && arg == "--" {
            after_dd = true;
        } else if !after_dd && arg == "--export-lean" {
            export_lean = Some(next_val(args, &mut i, arg)?);
        } else if !after_dd
            && let Some(v) = arg.strip_prefix("--export-lean=")
        {
            export_lean = Some(v.to_owned());
        } else if !after_dd && arg == "--strict-assumptions" {
            strict_assumptions = true;
        } else if !after_dd && arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `prove`")));
        } else if path.is_none() {
            path = Some(arg.clone());
        } else {
            return Err(DriveError::Usage(format!("unexpected positional `{arg}` for `prove`")));
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Prove { path, export_lean, strict_assumptions })
}

fn parse_lint(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut strict_release = false;
    let mut ratchet = None;
    let mut dry_run = false;
    let mut after_dd = false;
    let mut i = 0_usize;
    while let Some(arg) = args.get(i) {
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--strict-release" {
            strict_release = true;
        } else if arg == "--ratchet" {
            ratchet = Some(next_val(args, &mut i, arg)?);
        } else if let Some(v) = arg.strip_prefix("--ratchet=") {
            ratchet = Some(v.to_owned());
        } else if arg == "--dry-run" {
            dry_run = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `lint`")));
        } else {
            paths.push(arg.clone());
        }
        i = i.saturating_add(1);
    }
    Ok(Command::Lint { paths, strict_release, ratchet, dry_run })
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

fn parse_map(args: &[String]) -> Result<Command, DriveError> {
    let mut paths = Vec::new();
    let mut deps = false;
    let mut ports = false;
    let mut assumptions = false;
    let mut outline = false;
    let mut docs = false;
    let mut after_dd = false;
    for arg in args {
        if after_dd {
            paths.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--deps" {
            deps = true;
        } else if arg == "--ports" {
            ports = true;
        } else if arg == "--assumptions" {
            assumptions = true;
        } else if arg == "--outline" {
            outline = true;
        } else if arg == "--docs" {
            docs = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `map`")));
        } else {
            paths.push(arg.clone());
        }
    }
    Ok(Command::Map { paths, deps, ports, assumptions, outline, docs })
}

fn parse_show(args: &[String]) -> Result<Command, DriveError> {
    let mut pos = Vec::new();
    let mut sig = false;
    let mut ports = false;
    let mut provenance = false;
    let mut callers = false;
    let mut docs = false;
    let mut after_dd = false;
    for arg in args {
        if after_dd {
            pos.push(arg.clone());
        } else if arg == "--" {
            after_dd = true;
        } else if arg == "--sig" {
            sig = true;
        } else if arg == "--ports" {
            ports = true;
        } else if arg == "--provenance" {
            provenance = true;
        } else if arg == "--callers" {
            callers = true;
        } else if arg == "--docs" {
            docs = true;
        } else if arg.starts_with('-') {
            return Err(DriveError::Usage(format!("unknown flag `{arg}` for `show`")));
        } else {
            pos.push(arg.clone());
        }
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
