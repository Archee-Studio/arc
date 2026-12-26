use std::collections::HashSet;

use arc_design::{Parsed, share};
use arc_syntax::{ExprKind, Member, Part};

fn keys(part: &Part, name: &str) -> Option<Vec<String>> {
    part.members.iter().find_map(|member| match member {
        Member::Let(field) if field.name.text == name => match &field.value.kind {
            ExprKind::Record { fields, .. } => {
                Some(fields.iter().map(|one| one.name.text.clone()).collect())
            }
            _ => None,
        },
        _ => None,
    })
}

#[test]
fn every_calculation_of_the_library_names_its_symbols() {
    let mut faults = Vec::new();
    for &(file, text) in &share().parts {
        for part in &Parsed::new(file, text).file.parts {
            let names: HashSet<String> = part
                .members
                .iter()
                .filter_map(|member| match member {
                    Member::In(input) => Some(input.name.text.clone()),
                    Member::Let(field) | Member::Set(field) => Some(field.name.text.clone()),
                    _ => None,
                })
                .chain([part.name.text.clone()])
                .collect();
            for &(tongue, words) in &share().words {
                let lines = words.lines().filter_map(|line| line.split_once(" = "));
                let mut titled = false;
                for (key, _) in lines {
                    titled |= key == part.name.text;
                    let Some(rest) = key.strip_prefix(&format!("{}.", part.name.text)) else {
                        continue;
                    };
                    let value = rest.strip_prefix("notes.").unwrap_or(rest);
                    if !names.contains(value) {
                        faults.push(format!("{tongue}: `{key}` names no value of the part"));
                    }
                }
                if !titled && part.member("source").is_some() {
                    faults.push(format!("{tongue}: no line for {}", part.name.text));
                }
            }
            if part.member("source").is_some() && keys(part, "signs").is_none() {
                faults.push(format!("{file}: {} has no `signs`", part.name.text));
            }
            for record in ["signs", "notes"] {
                for key in keys(part, record).unwrap_or_default() {
                    if !names.contains(&key) {
                        let name = &part.name.text;
                        faults.push(format!("{file}: {record} of {name} has no value `{key}`"));
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
