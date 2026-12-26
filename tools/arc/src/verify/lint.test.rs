use arc_design::{Library, design};
use arc_syntax::{Source, parse};

use super::source_lint;

fn lint_text(src: &str) -> Vec<crate::ask::note::Note> {
    let lib = Library::load("sample.arcl", &|name| {
        (name == "sample.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let (built, _) = design(&lib, None).unwrap();
    let source = Source::new("sample.arcl", src);
    let (parsed, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    source_lint(&source, &parsed, &built, &|a, b| a == b)
}

#[test]
fn detects_tautologies_and_self_comparisons_only() {
    let notes = lint_text(
        r#"arc 0.1.0
part demo {
  in x = 10 mm
  body = block { length = x, width = 20 mm, height = 10 mm }
  check 5 mm > 0 mm
  check true
  check x == x
  check x > 5 mm
}
"#,
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("tautological check `5 mm > 0 mm`")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("dead check `true`")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("compares `x` with itself")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.message.contains("x > 5 mm")),
        "{notes:?}"
    );
}

#[test]
fn detects_unused_in_params_and_ignores_used_ones() {
    let notes = lint_text(
        r#"arc 0.1.0
part helper {
  in used_ext = 15 mm
  in dead_param = 7 mm
  body = cylinder { d = 20 mm, length = 30 mm }
}

part main {
  in used_local = 10 mm
  h = helper {}
  body = block { length = h.used_ext, width = used_local, height = 5 mm }
  join h on body.top
}
"#,
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("unused parameter `in dead_param`")),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|n| {
            n.message.contains("unused parameter `in used_ext`") || n.message.contains("used_local")
        }),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("defaulted parameter `dead_param`")),
        "{notes:?}"
    );
}

#[test]
fn detects_checks_skipped_by_zero_count_and_unused_parts() {
    let notes = lint_text(
        r#"arc 0.1.0
part rib {
  in t = 5 mm
  body = block { length = 20 mm, width = t, height = 10 mm }
  check t >= 3 mm
}

part main {
  in span = 40 mm
  base = block { length = span, width = 30 mm, height = 10 mm }
  r = rib {}
  join r on base.top { count = 0 }
  check span >= 20 mm
}
"#,
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("silently skipped because `count = 0`")),
        "{notes:?}"
    );
    assert!(
        notes.iter().any(|n| n
            .message
            .contains("defines 1 check(s) in source, but 0 were evaluated")),
        "{notes:?}"
    );
}
