use super::{render, render_broken};
use crate::ask::note::Note;
use crate::folder::find::Broken;
use crate::folder::record::{Cause, Problem};
use arc_syntax::{Report, Source, Span};

#[test]
fn diagnostics_output_is_sorted_and_deduplicated() {
    let problems = vec![
        Problem {
            cause: Cause::Check,
            file: "b.arcl".to_owned(),
            line: 10,
            at: "part".to_owned(),
            message: "check failed".to_owned(),
            fix: "fix b".to_owned(),
        },
        Problem {
            cause: Cause::Text,
            file: "a.arcl".to_owned(),
            line: 2,
            at: "x".to_owned(),
            message: "unknown name `x`".to_owned(),
            fix: "define x".to_owned(),
        },
        Problem {
            cause: Cause::Text,
            file: "a.arcl".to_owned(),
            line: 2,
            at: "x".to_owned(),
            message: "unknown name `x`".to_owned(),
            fix: "define x".to_owned(),
        },
    ];
    let notes = vec![Note {
        file: "a.arcl".to_owned(),
        line: 4,
        at: "p".to_owned(),
        message: "the check message \"raw\" has no wording in the sheet's language, so the report prints it as written".to_owned(),
        fix: "translate it",
    }];
    let first = render(super::Outcome::Fail, &problems, &notes).unwrap();
    let second = render(super::Outcome::Fail, &problems, &notes).unwrap();
    assert_eq!(first, second);
    let parsed: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(parsed["version"], 1);
    assert_eq!(parsed["pass"], false);
    assert_eq!(parsed["error_count"], 2);
    assert_eq!(parsed["warning_count"], 1);
    let diags = parsed["diagnostics"].as_array().unwrap();
    assert_eq!(diags[0]["code"], "E0301");
    assert_eq!(diags[0]["file"], "a.arcl");
    assert_eq!(diags[1]["code"], "E0501");
    assert_eq!(diags[1]["file"], "b.arcl");
    assert_eq!(diags[2]["code"], "W0101");
    assert_eq!(diags[2]["severity"], "warning");
}

#[test]
fn broken_cycle_report_preserves_code_and_chain() {
    let source = Source::new("loop.arcl", "a = b\nb = a\n");
    let report = Report::new(
        &source,
        Span { start: 0, end: 1 },
        "this goes round in a circle: p.a -> p.b -> p.a",
        "break the cycle",
    );
    let text = render_broken(Broken::Text(vec![report]), "loop.arcl").unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed["diagnostics"][0]["code"], "E0304");
    assert_eq!(
        parsed["diagnostics"][0]["chain"],
        serde_json::json!(["p.a", "p.b", "p.a"])
    );
}

#[test]
fn snake_case_labels_suppress_i18n_warning_but_prose_still_warns() {
    let text = "arc 0.1.0\npart p {\n  cad = { language = \"vi\" }\n  in a = 2 mm\n  check power_drop: a > 0 mm, \"power_drop\"\n  check a > 1 mm, \"raw english prose\"\n}\n";
    let library = arc_design::Library::load("i18n.arcl", &|name| {
        (name == "i18n.arcl").then(|| text.to_owned())
    })
    .unwrap();
    let (design, bodies) = arc_design::design(&library, None).unwrap();
    let notes = crate::ask::note::notes(&design, &bodies);
    let i18n_msgs: Vec<&str> = notes
        .iter()
        .filter(|n| crate::ask::note::is_i18n(n))
        .map(|n| n.message.as_str())
        .collect();
    assert_eq!(i18n_msgs.len(), 1, "{i18n_msgs:?}");
    assert!(i18n_msgs[0].contains("raw english prose"), "{i18n_msgs:?}");
}
