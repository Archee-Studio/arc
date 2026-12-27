use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use arc_syntax::nearest;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Command, CommandFactory, FromArgMatches as _};

use super::Cli;
use super::menu;
use crate::help::card;

const ALIKE: [(&str, &str); 16] = [
    ("check", "verify"),
    ("test", "verify"),
    ("validate", "verify"),
    ("lint", "verify"),
    ("review", "verify"),
    ("draw", "render"),
    ("export", "render"),
    ("plot", "render"),
    ("build", "render"),
    ("show", "read"),
    ("get", "read"),
    ("cat", "read"),
    ("open", "read"),
    ("inspect", "read"),
    ("find", "search"),
    ("list", "search"),
];
const MOVED: [(&str, &str); 2] = [
    (
        "new",
        "`arc new` is now `arc init KIND DIR`; `arc init --list` names the kinds",
    ),
    (
        "card",
        "`arc card` is now `arc read std --card`, with `--llm` for the cheat sheet or `--examples` for the contrast pack",
    ),
];
const SEARCHED: [&str; 4] = ["library", "std", "language", "all"];
const PAGES: [&str; 3] = ["docs", "guide", "skill"];
const DETACH: [&str; 4] = ["--background", "--bg", "--detach", "--async"];

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Mend {
    Again { args: Vec<String>, note: String },
    Fix(String),
}

fn word(arg: &str) -> String {
    let plain = arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./,=@:+".contains(c) || !c.is_ascii());
    if plain && !arg.is_empty() {
        arg.to_owned()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

fn line(args: &[String]) -> String {
    let mut words = args.iter().skip(1).map(|arg| word(arg));
    let rest: Vec<String> = words.by_ref().collect();
    format!("arc {}", rest.join(" "))
}

fn told(problem: &str, args: &[String]) -> Mend {
    Mend::Fix(format!("{problem}\n    fix: `{}`\n", line(args)))
}

fn verbs(top: &Command) -> Vec<&str> {
    top.get_subcommands().map(Command::get_name).collect()
}

fn verb_at(args: &[String], top: &Command) -> Option<usize> {
    let names = verbs(top);
    args.iter()
        .skip(1)
        .position(|arg| names.contains(&arg.as_str()))
        .map(|at| at + 1)
}

fn flag(arg: &str) -> &str {
    arg.split_once('=').map_or(arg, |(head, _)| head)
}

fn longs(command: &Command) -> Vec<String> {
    let own = command.get_arguments().filter_map(clap::Arg::get_long);
    own.map(|long| format!("--{long}")).collect()
}

fn takes(command: &Command, name: &str) -> bool {
    let long = name.trim_start_matches('-');
    command
        .get_arguments()
        .find(|arg| arg.get_long() == Some(long))
        .is_some_and(|arg| arg.get_action().takes_values())
}

fn context(err: &clap::Error, kind: ContextKind) -> Option<String> {
    match err.get(kind)? {
        ContextValue::String(text) => Some(text.clone()),
        ContextValue::Strings(texts) => texts.first().cloned(),
        _ => None,
    }
}

fn choices(err: &clap::Error) -> Vec<String> {
    match err.get(ContextKind::ValidValue) {
        Some(ContextValue::Strings(texts)) => texts.clone(),
        _ => Vec::new(),
    }
}

fn unknown_verb(args: &[String], top: &Command, wrong: &str) -> Mend {
    let names = verbs(top);
    if PAGES.contains(&wrong) {
        return Mend::Fix(format!(
            "arc has no command `{wrong}`\n    fix: `arc --skill` prints the guide and names its pages\n"
        ));
    }
    let alike = ALIKE
        .iter()
        .find(|(own, _)| *own == wrong)
        .map(|(_, verb)| *verb);
    let near = alike.or_else(|| nearest(wrong, names.iter().copied()));
    let problem = format!("arc has no command `{wrong}`");
    let Some(near) = near else {
        let all = names.join(", ");
        return Mend::Fix(format!(
            "{problem}\n    fix: the commands are {all}; `arc --help` says what each does\n"
        ));
    };
    let mut fixed = args.to_vec();
    if let Some(at) = fixed.iter().position(|arg| arg == wrong)
        && let Some(own) = fixed.get_mut(at)
    {
        near.clone_into(own);
    }
    told(&problem, &fixed)
}

fn before_verb(args: &[String], top: &Command, verb: usize, bad: &str) -> Option<Mend> {
    let at = args
        .iter()
        .position(|arg| flag(arg) == bad)
        .filter(|at| *at < verb)?;
    let name = args.get(verb)?;
    let command = top.find_subcommand(name)?;
    if !longs(command).iter().any(|long| long == bad) {
        return None;
    }
    let count = if takes(command, bad) && !args.get(at)?.contains('=') {
        2
    } else {
        1
    };
    let mut rest = args.to_vec();
    if at + count > rest.len() {
        return None;
    }
    let moved: Vec<String> = rest.drain(at..at + count).collect();
    rest.extend(moved);
    let note = format!("note: `{bad}` goes after `{name}`; ran `{}`\n", line(&rest));
    Some(Mend::Again { args: rest, note })
}

fn detached(args: &[String], bad: &str) -> Option<Mend> {
    if !DETACH.contains(&bad) {
        return None;
    }
    let rest: Vec<String> = args
        .iter()
        .filter(|arg| flag(arg) != bad)
        .cloned()
        .collect();
    let note = format!(
        "note: arc has no `{bad}`; it ran in the foreground and returned once its work was done\n"
    );
    Some(Mend::Again { args: rest, note })
}

fn sourced(args: &[String], verb: usize, bad: &str) -> Option<Mend> {
    if bad != "--source" || args.get(verb).map(String::as_str) != Some("search") {
        return None;
    }
    let names: Vec<&String> = args
        .iter()
        .skip(verb + 1)
        .filter(|arg| !arg.starts_with('-'))
        .collect();
    let first = names.first()?;
    let file = card::holder(first)?;
    let mut rest: Vec<String> = args.iter().take(verb).cloned().collect();
    rest.push("read".to_owned());
    rest.push(file);
    rest.extend(names.into_iter().cloned());
    rest.push("--source".to_owned());
    let note = format!("note: `--source` belongs to read; ran `{}`\n", line(&rest));
    Some(Mend::Again { args: rest, note })
}

fn scoped(args: &[String], verb: usize, bad: &str) -> Option<Mend> {
    if bad != "--scope" || args.get(verb).map(String::as_str) != Some("search") {
        return None;
    }
    let at = args.iter().position(|arg| flag(arg) == bad)?;
    let inline = args.get(at)?.split_once('=').map(|(_, value)| value);
    let value = inline.or_else(|| args.get(at + 1).map(String::as_str));
    let count = if inline.is_some() || value.is_none() {
        1
    } else {
        2
    };
    let mut rest = args.to_vec();
    rest.drain(at..at + count);
    let covers = "`arc search` has no `--scope`; it looks through the std library and the language";
    if value.is_none_or(|value| SEARCHED.contains(&value)) {
        let note = format!("note: {covers}; ran `{}`\n", line(&rest));
        return Some(Mend::Again { args: rest, note });
    }
    Some(Mend::Fix(format!(
        "{covers}, not your own files\n    fix: `{}`, or `arc read <folder>` for what your files are for\n",
        line(&rest)
    )))
}

fn strip_invalid_for(args: &[String], owner: &Command, keep_flag: &str) -> Vec<String> {
    let mut out = Vec::new();
    let known = longs(owner);
    let mut skip = false;
    for (idx, arg) in args.iter().enumerate() {
        if skip {
            skip = false;
            continue;
        }
        if idx == 0 || !arg.starts_with('-') || arg == "-" || arg == "--" {
            out.push(arg.clone());
            continue;
        }
        let name = flag(arg);
        if name == keep_flag || known.iter().any(|k| k == name) {
            out.push(arg.clone());
            if !arg.contains('=')
                && takes(owner, name)
                && let Some(val) = args.get(idx + 1)
                && !val.starts_with('-')
            {
                out.push(val.clone());
                skip = true;
            }
        }
    }
    out
}

fn elsewhere(args: &[String], top: &Command, verb: usize, bad: &str) -> Option<Mend> {
    let name = args.get(verb)?;
    let current = top.find_subcommand(name)?;
    if name == "query" && bad == "--part" {
        let plain: Vec<String> = args.iter().filter(|arg| *arg != bad).cloned().collect();
        if parsed(&plain).is_ok() {
            return Some(told("`arc query` takes the part without a flag", &plain));
        }
    }
    let owners: Vec<&Command> = top
        .get_subcommands()
        .filter(|other| other.get_name() != name)
        .filter(|other| longs(other).iter().any(|long| long == bad))
        .collect();
    let first_owner = *owners.first()?;
    for owner in &owners {
        let mut fixed = args.to_vec();
        if let Some(own) = fixed.get_mut(verb) {
            owner.get_name().clone_into(own);
        }
        if parsed(&fixed).is_ok() {
            let problem = format!(
                "`arc {name}` has no `{bad}`; `{bad}` belongs to `arc {}`",
                owner.get_name()
            );
            return Some(told(&problem, &fixed));
        }
    }
    let bad_kind = if takes(first_owner, bad) {
        Flag::Valued
    } else {
        Flag::Bare
    };
    let current_cmd = without(args, bad, bad_kind);
    let mut owner_args = args.to_vec();
    if let Some(own) = owner_args.get_mut(verb) {
        first_owner.get_name().clone_into(own);
    }
    let owner_cmd = strip_invalid_for(&owner_args, first_owner, bad);
    let cur_ok = parsed(&current_cmd).is_ok();
    let own_ok = parsed(&owner_cmd).is_ok();
    let problem = format!(
        "`arc {name}` has no `{bad}`; `{bad}` belongs to `arc {}` and cannot be combined here",
        first_owner.get_name()
    );
    if cur_ok && own_ok {
        return Some(Mend::Fix(format!(
            "{problem}\n    fix: run them separately: `{}` and `{}`\n",
            line(&current_cmd),
            line(&owner_cmd)
        )));
    }
    if own_ok {
        return Some(told(&problem, &owner_cmd));
    }
    let cur_help = format!("arc {name} --help");
    let own_help = format!("arc {} --help", first_owner.get_name());
    let _ = current;
    Some(Mend::Fix(format!(
        "{problem}\n    fix: check `{cur_help}` and `{own_help}` for valid flags\n"
    )))
}

fn misspelt(args: &[String], top: &Command, err: &clap::Error, bad: &str) -> Mend {
    let verb = verb_at(args, top);
    let command = verb
        .and_then(|at| args.get(at))
        .and_then(|name| top.find_subcommand(name))
        .unwrap_or(top);
    let known = longs(command);
    let said = verb
        .and_then(|at| args.get(at))
        .map_or_else(|| "arc".to_owned(), |name| format!("arc {name}"));
    let problem = format!("`{said}` has no `{bad}`");
    let suggested = context(err, ContextKind::SuggestedArg)
        .map(|own| flag(&own).to_owned())
        .filter(|own| known.contains(own));
    let near =
        suggested.or_else(|| nearest(bad, known.iter().map(String::as_str)).map(str::to_owned));
    match near.as_deref() {
        Some(near) => {
            let fixed: Vec<String> = args
                .iter()
                .map(|arg| {
                    if flag(arg) == bad {
                        arg.replacen(bad, near, 1)
                    } else {
                        arg.clone()
                    }
                })
                .collect();
            told(&problem, &fixed)
        }
        None => Mend::Fix(format!(
            "{problem}\n    fix: it takes {}; `{said} --help` says what each does\n",
            known.join(", ")
        )),
    }
}

fn unknown_flag(args: &[String], top: &Command, err: &clap::Error, bad: &str) -> Mend {
    let verb = verb_at(args, top);
    if let Some(found) = detached(args, bad) {
        return found;
    }
    if let Some(verb) = verb {
        let found = before_verb(args, top, verb, bad)
            .or_else(|| sourced(args, verb, bad))
            .or_else(|| scoped(args, verb, bad))
            .or_else(|| elsewhere(args, top, verb, bad));
        if let Some(found) = found {
            return found;
        }
    }
    misspelt(args, top, err, bad)
}

fn value_of(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|arg| flag(arg) == name)?;
    let own = args.get(at)?;
    match own.split_once('=') {
        Some((_, value)) => Some(value.to_owned()),
        None => args.get(at + 1).cloned(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flag {
    Bare,
    Valued,
}

fn without(args: &[String], name: &str, kind: Flag) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for arg in args {
        if skip {
            skip = false;
            continue;
        }
        if flag(arg) == name {
            skip = kind == Flag::Valued && !arg.contains('=');
            continue;
        }
        out.push(arg.clone());
    }
    out
}

fn ending(path: &str) -> Option<String> {
    let end = Path::new(path).extension()?;
    Some(end.to_string_lossy().to_lowercase())
}

fn clash(args: &[String], top: &Command, err: &clap::Error) -> Mend {
    let named = |kind: ContextKind| {
        let text = context(err, kind)?;
        let head = text.split_whitespace().next()?.to_owned();
        Some(head)
    };
    let (Some(one), Some(two)) = (named(ContextKind::InvalidArg), named(ContextKind::PriorArg))
    else {
        return Mend::Fix(format!("{}\n    fix: `arc --help`\n", first_line(err)));
    };
    let command = verb_at(args, top)
        .and_then(|at| args.get(at))
        .and_then(|name| top.find_subcommand(name))
        .unwrap_or(top);
    let pair = [one.as_str(), two.as_str()];
    if pair.contains(&"--change") && pair.contains(&"--to") {
        let to = value_of(args, "--to");
        let out = value_of(args, "-o").or_else(|| value_of(args, "--out"));
        if let (Some(to), Some(out)) = (to, out)
            && ending(&out).as_deref() == Some(to.as_str())
        {
            let rest = without(args, "--to", Flag::Valued);
            let note = format!(
                "note: the ending of -o picks the kind; ran `{}`\n",
                line(&rest)
            );
            return Mend::Again { args: rest, note };
        }
        let rest = without(args, "--to", Flag::Valued);
        return told(
            "--change writes the kind its -o ends with, so --to does not go with it",
            &rest,
        );
    }
    if pair.contains(&"--package") && pair.contains(&"--to") {
        let rest = without(args, "--to", kind_of(command, "--to"));
        let note = format!(
            "note: --package writes the package, so --to is left out; run it as a second call for the files; ran `{}`\n",
            line(&rest)
        );
        return Mend::Again { args: rest, note };
    }
    let kind = |name: &str| {
        if takes(command, name) {
            Flag::Valued
        } else {
            Flag::Bare
        }
    };
    let first = without(args, &two, kind(&two));
    let second = without(args, &one, kind(&one));
    Mend::Fix(format!(
        "`{one}` and `{two}` do not go together in one call\n    fix: run them as two calls: `{}` and `{}`\n",
        line(&first),
        line(&second)
    ))
}

fn kind_of(command: &Command, name: &str) -> Flag {
    if takes(command, name) {
        Flag::Valued
    } else {
        Flag::Bare
    }
}

fn swapped(arg: &str, given: &str, near: &str) -> String {
    let (head, value) = match arg.split_once('=') {
        Some((head, value)) if head.starts_with('-') => (format!("{head}="), value),
        _ => (String::new(), arg),
    };
    let parts = value
        .split(',')
        .map(|part| if part == given { near } else { part });
    format!("{head}{}", parts.collect::<Vec<_>>().join(","))
}

fn wrong_value(args: &[String], err: &clap::Error) -> Mend {
    let given = context(err, ContextKind::InvalidValue).unwrap_or_default();
    let named = context(err, ContextKind::InvalidArg).unwrap_or_default();
    let name = named.split_whitespace().next().unwrap_or("").to_owned();
    let all = choices(err);
    let problem = format!("`{given}` is not a value of {name}");
    let near = context(err, ContextKind::SuggestedValue)
        .filter(|own| all.contains(own))
        .or_else(|| nearest(&given, all.iter().map(String::as_str)).map(str::to_owned));
    match near.filter(|_| !given.is_empty()) {
        Some(near) => {
            let fixed: Vec<String> = args.iter().map(|arg| swapped(arg, &given, &near)).collect();
            told(&problem, &fixed)
        }
        None => Mend::Fix(format!(
            "{problem}\n    fix: give one of {}\n",
            all.join(", ")
        )),
    }
}

fn first_line(err: &clap::Error) -> String {
    let text = err.render().to_string();
    let line = text.lines().next().unwrap_or("");
    line.trim_start_matches("error: ").to_owned()
}

fn missing(args: &[String], top: &Command, err: &clap::Error) -> Mend {
    let wanted = match err.get(ContextKind::InvalidArg) {
        Some(ContextValue::Strings(texts)) => texts.join(" "),
        _ => context(err, ContextKind::InvalidArg).unwrap_or_default(),
    };
    let name = verb_at(args, top).and_then(|at| args.get(at)).cloned();
    let said = name.map_or_else(|| "arc".to_owned(), |name| format!("arc {name}"));
    let here =
        matches!(said.as_str(), "arc verify" | "arc read" | "arc render") && wanted == "<FILE>";
    let call = if here {
        format!("`{} .` for this folder", line(args))
    } else {
        format!("`{} {wanted}`", line(args))
    };
    Mend::Fix(format!(
        "`{said}` needs {wanted}\n    fix: {call}; `{said} --help` says what it takes\n"
    ))
}

pub(super) fn mend(args: &[String], err: &clap::Error) -> Mend {
    let top = Cli::command();
    match err.kind() {
        ErrorKind::InvalidSubcommand => {
            let wrong = context(err, ContextKind::InvalidSubcommand).unwrap_or_default();
            unknown_verb(args, &top, &wrong)
        }
        ErrorKind::UnknownArgument => {
            let bad = context(err, ContextKind::InvalidArg).unwrap_or_default();
            let bad = flag(&bad).to_owned();
            let verb = verb_at(args, &top);
            let stray = verb.is_none()
                && args
                    .iter()
                    .skip(1)
                    .find(|arg| !arg.starts_with('-'))
                    .is_some_and(|arg| *arg == bad);
            if stray {
                unknown_verb(args, &top, &bad)
            } else if !bad.starts_with('-') {
                let name = verb
                    .and_then(|at| args.get(at))
                    .map_or("arc", String::as_str);
                Mend::Fix(format!(
                    "`arc {name}` does not take unexpected argument `{bad}`\n    fix: run `arc {name} --help` to see its arguments\n"
                ))
            } else {
                unknown_flag(args, &top, err, &bad)
            }
        }
        ErrorKind::ArgumentConflict => clash(args, &top, err),
        ErrorKind::InvalidValue => wrong_value(args, err),
        ErrorKind::MissingRequiredArgument => missing(args, &top, err),
        _ => Mend::Fix(format!("{}\n    fix: `arc --help`\n", first_line(err))),
    }
}

fn shown(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    )
}

fn say(text: &str) {
    let _sent = std::io::stderr().write_all(text.as_bytes());
}

pub(super) fn moved(args: &[String]) -> Option<String> {
    let first = args.get(1)?;
    let (_, said) = MOVED.iter().find(|(own, _)| own == first)?;
    Some(format!("{said}\n"))
}

fn parsed(args: &[String]) -> Result<Cli, clap::Error> {
    let found = menu::shaped().try_get_matches_from(args)?;
    Cli::from_arg_matches(&found)
}

fn recovery_example(args: &[String]) -> &'static str {
    let top = Cli::command();
    let verb = verb_at(args, &top)
        .and_then(|at| args.get(at))
        .map_or("", String::as_str);
    match verb {
        "verify" => "arc verify design/part.arcl --only fail",
        "read" => "arc read design/part.arcl --compact",
        "render" => "arc render design/part.arcl --to dxf,pdf",
        "patch" => "arc patch design/part.arcl --part main --set d=20mm",
        "eval" => "arc eval --file design/part.arcl 'main.d * 2'",
        "fmt" => "arc fmt design/part.arcl",
        "fix" => "arc fix design/part.arcl --dry-run",
        "inspect" => "arc inspect design/part.arcl --bounds",
        "pick" => "arc pick design/part.arcl --at 0.5,0.5 --norm --json",
        "search" => "arc search cylinder",
        "diff" => "arc diff old.arcl new.arcl --visual",
        "init" => "arc init bracket design",
        "test" => "arc test design/part.arcl",
        "check" => "arc check design/part.arcl",
        "language" => "arc language --json",
        _ => "arc --skill quick",
    }
}

pub(super) fn parse(args: &[String]) -> Result<Cli, ExitCode> {
    if args.get(1).map(String::as_str) == Some("help")
        && args.get(2).map(String::as_str) == Some("all")
        && args.len() == 3
    {
        let _sent = std::io::stdout().write_all(menu::every().as_bytes());
        return Err(ExitCode::SUCCESS);
    }
    if let Some(said) = moved(args) {
        say(&said);
        return Err(ExitCode::from(2));
    }
    let err = match parsed(args) {
        Ok(cli) => return Ok(cli),
        Err(err) => err,
    };
    if shown(err.kind()) {
        let _shown = err.print();
        let code = u8::try_from(err.exit_code()).unwrap_or(2);
        return Err(ExitCode::from(code));
    }
    match mend(args, &err) {
        Mend::Again { args: again, note } => match parsed(&again) {
            Ok(cli) => {
                say(&note);
                Ok(cli)
            }
            Err(later) => {
                let text = match mend(&again, &later) {
                    Mend::Fix(text) | Mend::Again { note: text, .. } => text,
                };
                let example = recovery_example(&again);
                say(&format!("{text}    example: `{example}`\n"));
                Err(ExitCode::from(2))
            }
        },
        Mend::Fix(text) => {
            let example = recovery_example(args);
            say(&format!("{text}    example: `{example}`\n"));
            Err(ExitCode::from(2))
        }
    }
}

#[cfg(test)]
#[path = "usage.test.rs"]
mod tests;
