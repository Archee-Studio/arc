use clap::CommandFactory as _;

use super::super::Cli;
use super::{START, every, shaped, short};

fn names() -> Vec<String> {
    Cli::command()
        .get_subcommands()
        .map(|sub| sub.get_name().to_owned())
        .collect()
}

fn listed(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| line.starts_with("  "))
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_short_list_holds_only_the_commands_a_person_starts_with() {
    let shown = listed(&short(&Cli::command()));
    assert!(shown.len() <= 10, "{shown:?}");
    for (_, group) in START {
        for name in group {
            assert!(shown.iter().any(|one| one == name), "{name} missing");
        }
    }
    assert!(!shown.iter().any(|one| one == "scan" || one == "gate"));
}

#[test]
fn every_command_is_in_the_full_list_once() {
    let all = listed(&every());
    for name in names() {
        let count = all.iter().filter(|one| **one == name).count();
        assert!(name == "help" || count == 1, "{name} listed {count} times");
    }
}

#[test]
fn every_start_command_exists() {
    let known = names();
    for (_, group) in START {
        for name in group {
            assert!(
                known.iter().any(|one| one == name),
                "{name} is not a command"
            );
        }
    }
}

#[test]
fn the_help_text_shows_the_groups_and_the_way_to_the_rest() {
    let text = shaped().render_help().to_string();
    assert!(text.contains("Do the work:"), "{text}");
    assert!(text.contains("arc help all"), "{text}");
    assert!(!text.contains("snapshot"), "{text}");
    assert!(text.lines().count() < 60, "{text}");
}
