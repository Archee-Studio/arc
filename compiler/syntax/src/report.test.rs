use super::{distance, nearest};

#[test]
fn recovered_reports_match_independent_source_positions() {
    let source = super::Source::new("check.arcl", "é🔩\r\n\nvalve = 42 mm\n尾\n");
    let mut reporter = super::Reporter::new(&source);
    let offsets = 0..=source.text.len() + 1;
    for at in offsets
        .clone()
        .step_by(3)
        .chain(offsets.clone().rev())
        .chain(offsets)
    {
        let span = super::Span {
            start: at,
            end: at + 1,
        };
        assert_eq!(
            reporter.report(span, "bad", "try"),
            super::Report::new(&source, span, "bad", "try")
        );
    }
}

fn full(a: &str, b: &str) -> usize {
    let mut row: Vec<_> = (0..=b.chars().count()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.chars().enumerate() {
            next.push(
                (next[j] + 1)
                    .min(row[j + 1] + 1)
                    .min(row[j] + usize::from(x != y)),
            );
        }
        row = next;
    }
    *row.last().unwrap()
}

#[test]
fn band_agrees_with_full_unicode_distance() {
    let mut words = vec![String::new()];
    for _ in 0..5 {
        let more: Vec<_> = words
            .iter()
            .flat_map(|word| ['a', '🔩'].map(|ch| format!("{word}{ch}")))
            .collect();
        words.extend(more);
        words.sort();
        words.dedup();
    }
    for a in &words {
        let chars: Vec<_> = a.chars().collect();
        for b in &words {
            let expected = full(a, b);
            for limit in 1..=3 {
                assert_eq!(
                    distance(&chars, b, limit),
                    (expected <= limit).then_some(expected),
                    "{a} {b} {limit}"
                );
            }
        }
    }
    assert_eq!(nearest("rod", ["rot", "rob"]), Some("rob"));
}

#[test]
fn diagnostic_codes_classify_and_format_trace() {
    assert_eq!(super::classify_code("expected `}`"), Some("E0102"));
    assert_eq!(super::classify_code("unknown name `foo`"), Some("E0301"));
    assert_eq!(
        super::classify_code("this goes round in a circle: a.x -> a.y -> a.x"),
        Some("E0304")
    );
    assert_eq!(
        super::lookup_code("e0104").map(|entry| entry.category),
        Some("syntax")
    );
    assert!(super::lookup_code("E9999").is_none());
    let source = super::Source::new("cycle.arcl", "a = b");
    let report = super::Report::new(
        &source,
        super::Span { start: 0, end: 1 },
        "this goes round in a circle: p.a -> p.b -> p.a",
        "break the cycle",
    );
    assert_eq!(report.code, Some("E0304"));
    assert_eq!(report.chain, vec!["p.a", "p.b", "p.a"]);
    let shown = report.show();
    assert!(shown.contains("[E0304]"), "{shown}");
    assert!(shown.contains("trace: p.a -> p.b -> p.a"), "{shown}");
}

#[test]
fn machine_fix_serializes_when_present_and_skips_when_empty() {
    let source = super::Source::new("a.arcl", "arc 0.1.0\npart p { x = bolt { } }\n");
    let plain = super::Report::new(
        &source,
        super::Span { start: 23, end: 27 },
        "unknown name `bolt`",
        "import std/bolt",
    );
    assert!(plain.fixes.is_empty());
    let mut plain_buf = Vec::new();
    ciborium::into_writer(&plain, &mut plain_buf).unwrap();
    let plain_val: ciborium::Value = ciborium::from_reader(plain_buf.as_slice()).unwrap();
    let plain_map = plain_val.as_map().unwrap();
    assert!(!plain_map.iter().any(|(k, _)| k.as_text() == Some("fixes")));

    let with_fix = plain.with_fix(super::MachineFix {
        title: "import std/bolt".to_owned(),
        file: "a.arcl".to_owned(),
        start: 10,
        end: 10,
        replacement: "use std/bolt\n".to_owned(),
    });
    assert_eq!(with_fix.fixes.len(), 1);
    let mut fixed_buf = Vec::new();
    ciborium::into_writer(&with_fix, &mut fixed_buf).unwrap();
    let fixed_val: ciborium::Value = ciborium::from_reader(fixed_buf.as_slice()).unwrap();
    let fixed_map = fixed_val.as_map().unwrap();
    let fixes = fixed_map
        .iter()
        .find(|(k, _)| k.as_text() == Some("fixes"))
        .and_then(|(_, v)| v.as_array())
        .unwrap();
    assert_eq!(fixes.len(), 1);
    let fix_map = fixes[0].as_map().unwrap();
    assert!(
        fix_map
            .iter()
            .any(|(k, v)| k.as_text() == Some("replacement")
                && v.as_text() == Some("use std/bolt\n"))
    );
}
