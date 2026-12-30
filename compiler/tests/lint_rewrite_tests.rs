use arc_compiler::lint::{
    RewriteError, TextEdit, apply_edits, pin_norm_edition, rename_ident_tokens,
};
use arc_compiler::syntax::Span;

const PUMP_ARCL: &str = r#"pub part Pump(
    stage_rise: Pressure = 12.95 MPa per "preliminary head",
    delta_p: Pressure = 14 MPa per "purge barrier differential",
) {
    let w1: Length = 6 mm per "NASA-STD-5012B:2019#4.2"
    let w2: Length = 8 mm per "NASA-STD-5012B:2019#4.3"
    let w3: Length = 10 mm per "NASA-STD-5012B:2019#4.4"
    require stage_rise > 0 MPa && delta_p > 0 MPa && w1 + w2 + w3 > 0 mm, "ok"
}
"#;
const TOWER_ARCL: &str = r#"pub part Tower(
    stories: Count = 6,
    self_weight: Force = 120 kN per "preliminary dead load",
) {
    let l1: f64 = 43.3 per "TCVN 5575:2012#7.4.1"
    let l2: f64 = 1.2 per "TCVN 5575:2012#Table-31"
    let l3: f64 = 210 GPa per "TCVN 5575:2012#Table-1"
    require stories >= 1, "positive story count"
    require self_weight > 0 kN && l1 > 0 && l2 > 0 && l3 > 0 && stories < 100, "ok"
    require stories <= 50, "cap"
    require stories != 0, "nonzero"
    require stories > 0, "gt"
    require stories < 99, "lt"
}
"#;
const PCB_ARCL: &str = r#"pub part FlightPcb() {
    let load: Current = 1.2 A per "MCU plus sensors plus transceiver load"
    let div: Ratio = 0.2 per "0.1% reserve resistor divider"
    let pull: Resistance = 4.7 kOhm per "I2C rise-time margin"
    let r_feedback_hi: Resistance = 40.2 kOhm +- 1% per "feedback upper leg"
    let r_feedback_lo: Resistance = 10 kOhm +- 1% per "feedback lower leg"
    let c1: Length = 0.65 mm per "IPC-2221B:2012#Table-6-1"
    let c2: Length = 0.50 mm per "IPC-2221B:2012#6.1"
    let c3: Length = 0.40 mm per "IPC-2221B:2012#6.2"
    let c4: Length = 0.30 mm per "IPC-2221B:2012#6.3"
    require load > 0 A && div > 0 && pull > 0 kOhm && r_feedback_hi > 0 kOhm && r_feedback_lo > 0 kOhm && c1 + c2 + c3 + c4 > 0 mm, "ok"
}
"#;

fn find_span(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap_or(0);
    let end = start.saturating_add(needle.len());
    Span::from_usize(start, end)
}

#[test]
fn pin_norm_edition_upgrades_undated_tcvn_5575_in_structural_tower() {
    let undated = TOWER_ARCL.replace("TCVN 5575:2012", "TCVN 5575");
    assert_eq!(undated.matches("per \"TCVN 5575#").count(), 3);

    let out = pin_norm_edition(&undated, "TCVN", "5575", "2012");
    let Ok(out) = out else {
        panic_free_fail("pin_norm_edition failed");
    };
    assert_eq!(out.edit_count, 3);
    assert_eq!(out.reparse_errors, 0);
    assert_ne!(out.old_green_hash, out.new_green_hash);
    assert_eq!(out.rewritten, TOWER_ARCL);
}

#[test]
fn pin_norm_edition_preserves_comments_strings_and_already_dated_citations() {
    let undated = TOWER_ARCL
        .replace(
            "per \"TCVN 5575:2012#Table-31\"",
            "per \"TCVN 5575#Table-31\"",
        )
        .replace(
            "per \"TCVN 5575:2012#7.4.1\"",
            "per \"TCVN 5575#7.4.1\"",
        );
    let marker = concat!("/", "/ keep per \"TCVN 5575#7.4.1\" untouched");
    let with_note = format!(
        "{marker}\npart note_check() {{\n    require 1 == 1, \"TCVN 5575#9.9\"\n}}\n{}",
        undated.strip_prefix("").unwrap_or(&undated)
    );
    let out = pin_norm_edition(&with_note, "TCVN", "5575", "2012");
    let Ok(out) = out else {
        panic_free_fail("pin_norm_edition failed");
    };
    assert_eq!(out.edit_count, 2);
    assert_eq!(out.reparse_errors, 0);
    assert!(out.rewritten.contains(marker));
    assert!(out.rewritten.contains("\"TCVN 5575#9.9\""));
    assert!(out.rewritten.contains("per \"TCVN 5575:2012#Table-31\""));
    assert!(out.rewritten.contains("per \"TCVN 5575:2012#7.4.1\""));
}

#[test]
fn pin_norm_edition_handles_hyphenated_ipc_and_nasa_citations() {
    let undated_pcb = PCB_ARCL.replace("IPC-2221B:2012", "IPC-2221B");
    let pcb_out = pin_norm_edition(&undated_pcb, "IPC", "2221B", "2012");
    let Ok(pcb_out) = pcb_out else {
        panic_free_fail("pin_norm_edition failed on pcb");
    };
    assert_eq!(pcb_out.edit_count, 4);
    assert_eq!(pcb_out.reparse_errors, 0);
    assert_eq!(pcb_out.rewritten, PCB_ARCL);

    let undated_pump = PUMP_ARCL.replace("NASA-STD-5012B:2019", "NASA-STD-5012B");
    let pump_out = pin_norm_edition(&undated_pump, "NASA-STD", "5012B", "2019");
    let Ok(pump_out) = pump_out else {
        panic_free_fail("pin_norm_edition failed on pump");
    };
    assert_eq!(pump_out.edit_count, 3);
    assert_eq!(pump_out.reparse_errors, 0);
    assert_eq!(pump_out.rewritten, PUMP_ARCL);
}

#[test]
fn pin_norm_edition_is_noop_when_all_citations_are_already_dated() {
    let out = pin_norm_edition(TOWER_ARCL, "TCVN", "5575", "2012");
    let Ok(out) = out else {
        panic_free_fail("pin_norm_edition failed on already-dated tower");
    };
    assert_eq!(out.edit_count, 0);
    assert_eq!(out.reparse_errors, 0);
    assert_eq!(out.old_green_hash, out.new_green_hash);
    assert_eq!(out.rewritten, TOWER_ARCL);
}

#[test]
fn pin_norm_edition_rejects_invalid_edition() {
    let res = pin_norm_edition(TOWER_ARCL, "TCVN", "5575", "latest");
    assert!(matches!(res, Err(RewriteError::InvalidEdition { .. })));
}

#[test]
fn rename_ident_tokens_never_touches_strings_or_keywords() {
    let marker = concat!("/", "/ stories stay untouched here");
    let source = format!(
        "{marker}\n{}\n",
        TOWER_ARCL.replace(
            "require stories >= 1, \"positive story count\"",
            "require stories >= 1, \"stories must stay positive\""
        )
    );
    let out = rename_ident_tokens(&source, "stories", "tier_count");
    let Ok(out) = out else {
        panic_free_fail("rename_ident_tokens failed");
    };
    assert!(out.edit_count >= 6);
    assert_eq!(out.reparse_errors, 0);
    assert!(out.rewritten.contains(marker));
    assert!(out.rewritten.contains("\"stories must stay positive\""));
    assert!(out.rewritten.contains("tier_count: Count = 6"));
    assert!(out.rewritten.contains("require tier_count >= 1"));

    let bad_kw = rename_ident_tokens(TOWER_ARCL, "part", "module");
    assert!(matches!(bad_kw, Err(RewriteError::InvalidIdentifier { .. })));
}

#[test]
fn apply_edits_applies_out_of_order_edits_and_rejects_overlaps() {
    let first = find_span(PCB_ARCL, "per \"MCU plus sensors plus transceiver load\"");
    let second = find_span(PCB_ARCL, "per \"0.1% reserve resistor divider\"");
    let third = find_span(PCB_ARCL, "per \"I2C rise-time margin\"");

    let edits = vec![
        TextEdit::new(third, "per \"oscilloscope capture I2C-04\""),
        TextEdit::new(first, "per \"power budget bench run B\""),
        TextEdit::new(second, "per \"bom rev 7 resistor divider\""),
    ];
    let rewritten = apply_edits(PCB_ARCL, &edits);
    let Ok(rewritten) = rewritten else {
        panic_free_fail("apply_edits failed on non-overlapping edits");
    };
    assert!(rewritten.contains("per \"oscilloscope capture I2C-04\""));
    assert!(rewritten.contains("per \"power budget bench run B\""));
    assert!(rewritten.contains("per \"bom rev 7 resistor divider\""));

    let overlap_start = first.start.saturating_add(4);
    let overlap_end = first.end.saturating_add(4);
    let overlapping = vec![
        TextEdit::new(first, "per \"a\""),
        TextEdit::new(Span::new(overlap_start, overlap_end), "per \"b\""),
    ];
    let overlap_res = apply_edits(PCB_ARCL, &overlapping);
    assert!(matches!(
        overlap_res,
        Err(RewriteError::OverlappingEdits { .. })
    ));

    let dup_insert = vec![
        TextEdit::new(Span::new(first.start, first.start), "a"),
        TextEdit::new(Span::new(first.start, first.start), "b"),
    ];
    assert!(matches!(
        apply_edits(PCB_ARCL, &dup_insert),
        Err(RewriteError::OverlappingEdits { .. })
    ));

    let rev = vec![TextEdit::new(Span::new(10, 4), "x")];
    assert!(matches!(
        apply_edits(PCB_ARCL, &rev),
        Err(RewriteError::InvalidRange { .. })
    ));

    let oob = vec![TextEdit::new(Span::new(0, 999_999), "x")];
    assert!(matches!(
        apply_edits(PCB_ARCL, &oob),
        Err(RewriteError::OutOfBounds { .. })
    ));

    let utf8_sample = "let delta_p: Pressure = 14 MPa per \"Δp sensor\"";
    let delta_pos = utf8_sample.find('Δ').unwrap_or(0);
    let mid_char = Span::from_usize(delta_pos.saturating_add(1), delta_pos.saturating_add(2));
    assert!(matches!(
        apply_edits(utf8_sample, &[TextEdit::new(mid_char, "d")]),
        Err(RewriteError::InvalidCharBoundary { .. })
    ));

    let wall_sample = "let wall_t = 6 mm";
    let adj_edits = vec![
        TextEdit::new(Span::new(4, 4), "min_"),
        TextEdit::new(Span::new(4, 10), "shell_t"),
        TextEdit::new(Span::new(13, 14), "8"),
    ];
    let adj_out = apply_edits(wall_sample, &adj_edits);
    let Ok(adj_out) = adj_out else {
        panic_free_fail("apply_edits failed on adjacent spans");
    };
    assert_eq!(adj_out, "let min_shell_t = 8 mm");
}

fn panic_free_fail(msg: &str) -> ! {
    unreachable!("{msg}")
}

#[test]
fn pin_norm_edition_covers_all_five_first_class_bodies() {
    let undated = r#"pub part FiveNormPin() {
    let bore: Length = 40 mm @ H7/k6 per "ISO 286-2#Table-1"
    let tol: Length = 0.05 mm per "TCVN 2261#4"
    let datum: Length = 12 mm per "ASME Y14.5#3"
    let duty: Ratio = 1.0 per "IEC 60034-1#4"
    let clr: Length = 0.65 mm per "IPC 2221B#6.3"
    let est: Length = 1.0 mm
    require bore + tol + datum + clr + est > 0 mm && duty > 0, "ok"
}
"#;
    let steps = [
        ("ISO", "286-2", "2010", "ISO 286-2:2010#Table-1"),
        ("TCVN", "2261", "1977", "TCVN 2261:1977#4"),
        ("ASME", "Y14.5", "2018", "ASME Y14.5:2018#3"),
        ("IEC", "60034-1", "2022", "IEC 60034-1:2022#4"),
        ("IPC", "2221B", "2012", "IPC 2221B:2012#6.3"),
    ];
    let mut cur = undated.to_owned();
    for (body, code, edition, expected) in steps {
        let out = pin_norm_edition(&cur, body, code, edition);
        let Ok(out) = out else {
            panic_free_fail("pin_norm_edition failed for first-class body");
        };
        assert_eq!(out.edit_count, 1);
        assert_eq!(out.reparse_errors, 0);
        assert!(out.rewritten.contains(expected));
        cur = out.rewritten;
    }
}
