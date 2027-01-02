use std::collections::{BTreeMap, BTreeSet};

use super::{TOOLS, Takes, base64};
use crate::args::{help_verb, parse_cli};
use crate::mcp::json::JsonVal;

const MAP: [&str; 2] = ["deps", "outline"];

#[test]
fn a_tool_takes_the_flags_of_its_command_and_no_other() {
    for tool in &TOOLS {
        let usage = help_verb(tool.verb);
        let words = usage.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
        let told: BTreeSet<&str> = words
            .filter(|word| word.starts_with('-') && word.len() > 1 && *word != "-o")
            .collect();
        let taken: BTreeSet<&str> = tool
            .inputs
            .iter()
            .map(|one| one.flag)
            .filter(|flag| !flag.is_empty())
            .collect();
        let more: Vec<&&str> = told.difference(&taken).collect();
        assert!(more.is_empty(), "{} lacks {more:?}", tool.name);
        for one in tool.inputs {
            let value = match one.takes {
                Takes::Names => JsonVal::Arr(vec![JsonVal::from("shaft.arcl")]),
                Takes::Name => JsonVal::from("shaft.arcl"),
                Takes::Switch => JsonVal::Bool(true),
                Takes::Text if one.key == "profile" => JsonVal::from("release"),
                Takes::Text if one.key == "with" && tool.verb == "run" => JsonVal::from("prove"),
                Takes::Text if one.key == "with" && tool.verb == "check" => JsonVal::from("fea"),
                Takes::Text if one.key == "with" && tool.verb == "show" => JsonVal::from("props"),
                Takes::Text if one.key == "e" && tool.verb == "edit" => JsonVal::from("wall=6 mm"),
                Takes::Text => JsonVal::from("step"),
                Takes::Number => JsonVal::Int(640),
            };
            let mut given = BTreeMap::from([(one.key.to_owned(), value)]);
            if one.flag.starts_with("--") && tool.verb == "check" {
                let _ = given.insert("fix".to_owned(), JsonVal::Bool(true));
            }
            if tool.verb == "check" && matches!(one.key, "with" | "limit" | "offset" | "count-only") {
                let _ = given.remove("fix");
            }
            if tool.verb == "show" && one.key != "name" {
                let _ = given.insert(
                    "name".to_owned(),
                    JsonVal::from(if MAP.contains(&one.key) { "." } else { "Shaft" }),
                );
            }
            if ["unfold", "since", "out"].contains(&one.key) && tool.verb == "show" {
                let _ = given.insert("name".to_owned(), JsonVal::from("shaft.arcl"));
                let _ = given.insert("unfold".to_owned(), JsonVal::Bool(true));
            }
            if tool.verb == "edit" && one.key != "path" {
                let _ = given.insert("path".to_owned(), JsonVal::from("shaft.arcl"));
            }
            if tool.verb == "edit" && one.key == "apply" {
                let _ = given.remove("dry-run");
            }
            if tool.verb == "diff" && one.key != "before" {
                let _ = given.insert("before".to_owned(), JsonVal::from("a.arcl"));
            }
            if tool.verb == "diff" && one.key != "after" {
                let _ = given.insert("after".to_owned(), JsonVal::from("b.arcl"));
            }
            if tool.verb == "build" && one.key == "to" {
                let _ = given.insert("path".to_owned(), JsonVal::Arr(vec![JsonVal::from("shaft.arcl")]));
            }
            let command = tool.command(&given).unwrap_or_default();
            let parsed = parse_cli(&command);
            assert!(parsed.is_ok(), "{command:?}: {parsed:?}");
        }
    }
}

#[test]
fn bytes_are_written_as_base64() {
    let cases = [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")];
    for (plain, coded) in cases {
        assert_eq!(base64(plain.as_bytes()), coded);
    }
}
