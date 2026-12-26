use super::BriefReport;
use crate::verify::headroom::RankedMargin;
use arc_prove::M6Summary;

fn sample_margin(rank: usize, pct: f64, path: &str) -> RankedMargin {
    RankedMargin {
        rank,
        path: path.to_owned(),
        detail: "1.52 >= 1.5".to_owned(),
        lhs: "1.52".to_owned(),
        op: ">=".to_owned(),
        rhs: "1.5".to_owned(),
        unit: String::new(),
        margin_pct: pct,
        delta: 0.02,
        delta_text: "+0.02".to_owned(),
        source: "check",
        rel_diff_pct: None,
        tol_pct: None,
    }
}

#[test]
fn brief_text_is_compact_and_contains_scorecard_fields() {
    let report = BriefReport {
        pass: false,
        status: "FAIL",
        file: "box.arcl".to_owned(),
        bodies: 4,
        checks_passed: 3,
        checks_total: 4,
        rules_passed: 1,
        rules_total: 2,
        clashes: 1,
        top_escape: Some("move a by +5.0 mm along +X".to_owned()),
        headroom: vec![
            sample_margin(1, 1.3, "shaft.sf"),
            sample_margin(2, 4.0, "wall.t"),
            sample_margin(3, 9.5, "bolt.m"),
            sample_margin(4, 25.0, "ignored"),
        ],
        m6: Some(M6Summary {
            clean: false,
            total: 2,
            balloon_overlaps: 1,
            text_overlaps: 1,
            frame_touches: 0,
            duplicate_overprints: 0,
        }),
        proofs_proved: 2,
        proofs_total: 3,
        next_fix: Some("increase wall thickness".to_owned()),
        suppressed_cascades: 3,
    };
    let text = report.format_text();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() <= 18, "brief exceeded 18 lines:\n{text}");
    assert!(lines[0].contains("FAIL | checks 3/4 | clashes 1 (move a by +5.0 mm along +X)"));
    assert!(lines[0].contains("m6 1/1/0/0"));
    assert!(lines[0].contains("proofs 2/3"));
    assert!(text.contains("next: increase wall thickness"));
    assert!(text.contains("--all-errors"));
    let json = report.format_json().unwrap();
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["status"], "FAIL");
    assert_eq!(value["clashes"], 1);
}
