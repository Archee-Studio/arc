use arc_cad::{GdtIssue, gdt_issues};
use arc_design::Design;

use crate::ask::note::Note;

fn place(design: &Design, issue: GdtIssue) -> Note {
    let node = design.root.walk().find(|one| one.path == issue.path);
    if let Some(fact) = node.and_then(|one| one.facts.iter().find(|fact| fact.name == "cad")) {
        return Note {
            file: fact.file.clone(),
            line: fact.line,
            at: format!("{}.cad", issue.path),
            message: format!("{}: {}", issue.rule, issue.message),
            fix: issue.fix,
        };
    }
    let (file, line) = design
        .line(&issue.path)
        .unwrap_or((design.file.as_str(), 1));
    Note {
        file: file.to_owned(),
        line,
        at: issue.path,
        message: format!("{}: {}", issue.rule, issue.message),
        fix: issue.fix,
    }
}

pub(crate) fn check(design: &Design) -> Vec<Note> {
    gdt_issues(&design.root)
        .into_iter()
        .map(|issue| place(design, issue))
        .collect()
}

#[cfg(test)]
#[path = "gdt.test.rs"]
mod tests;
