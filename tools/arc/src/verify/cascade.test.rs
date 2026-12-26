use super::{Errors, filter_reports, filter_with, shown_reports};
use crate::folder::record::{Cause, Problem};
use crate::verify::Detail;

fn prob(cause: Cause, line: usize, msg: &str) -> Problem {
    Problem {
        cause,
        file: "a.arcl".to_owned(),
        line,
        at: "part".to_owned(),
        message: msg.to_owned(),
        fix: "fix".to_owned(),
    }
}

fn rep(line: usize, msg: &str) -> arc_syntax::Report {
    arc_syntax::Report {
        file: "a.arcl".to_owned(),
        line,
        column: 1,
        width: 1,
        text: "x".to_owned(),
        message: msg.to_owned(),
        fix: "define x".to_owned(),
        code: arc_syntax::classify_code(msg),
        chain: arc_syntax::extract_chain(msg),
        fixes: Vec::new(),
    }
}

#[test]
fn suppresses_downstream_echoes_unless_all_errors() {
    let problems = vec![
        prob(Cause::Text, 2, "unknown name `missing_w`"),
        prob(Cause::Check, 5, "check 1 failed"),
        prob(Cause::Rule, 6, "rule 1 failed"),
        prob(Cause::Clash, 7, "clash"),
    ];
    let filtered = filter_with(&problems, Detail::Slim, Errors::Suppress);
    assert_eq!(filtered.shown.len(), 1);
    assert_eq!(filtered.suppressed, 3);
    let footer = filtered.footer().unwrap_or_default();
    assert!(footer.contains("downstream cascade errors suppressed"));
    assert!(footer.contains("--all-errors"));

    let expanded = filter_with(&problems, Detail::Slim, Errors::All);
    assert_eq!(expanded.shown.len(), 4);
    assert_eq!(expanded.suppressed, 0);
}

#[test]
fn suppresses_repeated_unknown_symbol_reports_in_same_file() {
    let reports = vec![
        rep(3, "unknown name `foo`"),
        rep(4, "unknown name `foo`"),
        rep(5, "cannot work out `bar`"),
        rep(6, "cannot evaluate `baz`"),
    ];
    let (kept, suppressed, root_file, root_line) =
        filter_reports(reports.clone(), Errors::Suppress);
    assert_eq!(kept.len(), 1);
    assert_eq!(suppressed, 3);
    assert_eq!(root_file, "a.arcl");
    assert_eq!(root_line, 3);

    let text = shown_reports(reports.clone(), Errors::Suppress);
    assert!(text.contains("--all-errors"));

    let (all, all_suppressed, _, _) = filter_reports(reports, Errors::All);
    assert_eq!(all.len(), 4);
    assert_eq!(all_suppressed, 0);
}
