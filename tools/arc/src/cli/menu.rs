use std::fmt::Write as _;

use clap::{Command, CommandFactory};

use super::Cli;

pub(super) const START: [(&str, &[&str]); 2] = [
    ("Do the work", &["search", "read", "verify", "render"]),
    (
        "Around the work",
        &["init", "fmt", "test", "diff", "explain"],
    ),
];

const MORE: &str = "More";

fn about(top: &Command, name: &str) -> String {
    top.find_subcommand(name)
        .and_then(Command::get_about)
        .map(ToString::to_string)
        .unwrap_or_default()
}

fn rows(top: &Command, names: &[&str]) -> String {
    let mut out = String::new();
    for name in names {
        let _written = writeln!(out, "  {name:<9} {}", about(top, name));
    }
    out
}

fn rest(top: &Command) -> Vec<&str> {
    let first: Vec<&str> = START
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    top.get_subcommands()
        .map(Command::get_name)
        .filter(|name| *name != "help" && !first.contains(name))
        .collect()
}

pub(super) fn short(top: &Command) -> String {
    let mut out = String::new();
    for (title, names) in START {
        let _written = write!(out, "{title}:\n{}\n", rows(top, names));
    }
    out.push_str("`arc help all` lists every command; `arc help COMMAND` explains one.");
    out
}

pub(super) fn every() -> String {
    let top = Cli::command();
    let mut out = String::new();
    for (title, names) in START {
        let _written = write!(out, "{title}:\n{}\n", rows(&top, names));
    }
    let _written = write!(out, "{MORE}:\n{}", rows(&top, &rest(&top)));
    out
}

pub(super) fn shaped() -> Command {
    let top = Cli::command();
    let listing = short(&top);
    let names: Vec<String> = top
        .get_subcommands()
        .map(|sub| sub.get_name().to_owned())
        .collect();
    let mut shaped = top
        .before_help(listing)
        .override_usage("arc [OPTIONS] [COMMAND]")
        .help_template(
            "{about}\n\n{usage-heading} {usage}\n\n{before-help}\n{all-args}\n{after-help}",
        );
    for name in names {
        shaped = shaped.mut_subcommand(name, |sub| sub.hide(true));
    }
    shaped
}

#[cfg(test)]
#[path = "menu.test.rs"]
mod tests;
