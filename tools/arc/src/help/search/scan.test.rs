use arc_design::{about, share};
use arc_syntax::{Source, parse};

use super::Group;
use super::scan_parts_file;
use super::scan_rules_file;
use crate::help::search::brief;

#[test]
fn fast_shelf_scanner_matches_full_parser_on_entire_std() {
    let shared = share();
    for &(file, text) in &shared.parts {
        let source = Source::new(format!("std/{file}"), text);
        let (parsed, _) = parse(&source);
        let want: Vec<(String, String, String, String)> = parsed
            .parts
            .iter()
            .map(|part| {
                (
                    part.name.text.clone(),
                    brief(&source, part),
                    about(part).to_owned(),
                    format!("use std/{}", file.trim_end_matches(".arcl")),
                )
            })
            .collect();
        let got = scan_parts_file(file, text).unwrap_or_else(|| {
            panic!("scan_parts_file returned None on std/{file}");
        });
        let got_tuples: Vec<(String, String, String, String)> = got
            .into_iter()
            .map(|e| {
                assert_eq!(e.group, Group::Part);
                (e.name, e.form, e.note, e.place)
            })
            .collect();
        assert_eq!(got_tuples, want, "mismatch on std/{file}");
    }
    for &(file, text) in &shared.rules {
        let (parsed, _) = parse(&Source::new(file, text));
        let want: Vec<(String, String, String, String)> = parsed
            .rules
            .iter()
            .map(|rule| {
                (
                    rule.name.text.clone(),
                    rule.name.text.clone(),
                    rule.say.clone().unwrap_or_default(),
                    format!("arc verify FILE std/{file}"),
                )
            })
            .collect();
        let got = scan_rules_file(file, text).unwrap_or_else(|| {
            panic!("scan_rules_file returned None on std/{file}");
        });
        let got_tuples: Vec<(String, String, String, String)> = got
            .into_iter()
            .map(|e| {
                assert_eq!(e.group, Group::Rule);
                (e.name, e.form, e.note, e.place)
            })
            .collect();
        assert_eq!(got_tuples, want, "mismatch on std/{file}");
    }
}
