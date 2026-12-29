use arc_compiler::lint::{RewriteError, pin_norm_edition, rename_ident_tokens};

const ALL_WORDS: [&str; 24] = [
    "use",
    "pub",
    "part",
    "fn",
    "type",
    "enum",
    "trait",
    "layer",
    "let",
    "join",
    "require",
    "needs",
    "provide",
    "test",
    "if",
    "else",
    "match",
    "for",
    "in",
    "self",
    "per",
    "true",
    "false",
    "port",
];

#[test]
fn rename_rejects_every_word_as_source_or_target() {
    let src = "pub part P(d: Length = 40 mm) {\n    require d > 0 mm\n}\n";
    for kw in ALL_WORDS {
        let from_kw = rename_ident_tokens(src, kw, "valid_name");
        assert!(
            matches!(from_kw, Err(RewriteError::InvalidIdentifier { .. })),
            "expected rejection renaming from keyword `{kw}`"
        );
        let to_kw = rename_ident_tokens(src, "d", kw);
        assert!(
            matches!(to_kw, Err(RewriteError::InvalidIdentifier { .. })),
            "expected rejection renaming to keyword `{kw}`"
        );
    }
}

#[test]
fn rename_preserves_units_fits_fields_dot_variants_strings_and_comments() {
    let comment = concat!("/", "/ m mm H7 k6 temp in comment");
    let src = format!(
        "{comment}\npub part UnitCheck(m: Length = 40 mm, temp: Temp = 300 K) {{\n    let d = m\n    let fit = d @ H7/k6\n    let s = 15 MPa * m^(1/2)\n    let note = \"m mm H7 k6 temp\"\n    let mode = .temp\n    let measured_t = housing.temp\n    require fit > 0 mm && s > 0 MPa && measured_t == temp && note != \"\", \"m\"\n}}\n"
    );

    let out_m = rename_ident_tokens(&src, "m", "span_len");
    let Ok(out_m) = out_m else {
        unreachable!("rename m failed: {out_m:?}");
    };
    assert_eq!(out_m.reparse_errors, 0);
    assert!(out_m.rewritten.contains(comment));
    assert!(out_m.rewritten.contains("span_len: Length = 40 mm"));
    assert!(out_m.rewritten.contains("let d = span_len"));
    assert!(out_m.rewritten.contains("15 MPa * m^(1/2)"));
    assert!(out_m.rewritten.contains("\"m mm H7 k6 temp\""));
    assert!(out_m.rewritten.contains("\"m\""));

    let out_h7 = rename_ident_tokens(&src, "H7", "H8");
    let Ok(out_h7) = out_h7 else {
        unreachable!("rename H7 failed: {out_h7:?}");
    };
    assert_eq!(out_h7.edit_count, 0);
    assert!(out_h7.rewritten.contains("d @ H7/k6"));

    let out_k6 = rename_ident_tokens(&src, "k6", "g6");
    let Ok(out_k6) = out_k6 else {
        unreachable!("rename k6 failed: {out_k6:?}");
    };
    assert_eq!(out_k6.edit_count, 0);
    assert!(out_k6.rewritten.contains("d @ H7/k6"));

    let out_temp = rename_ident_tokens(&src, "temp", "kelvin_val");
    let Ok(out_temp) = out_temp else {
        unreachable!("rename temp failed: {out_temp:?}");
    };
    assert_eq!(out_temp.reparse_errors, 0);
    assert!(out_temp.rewritten.contains("kelvin_val: Temp = 300 K"));
    assert!(out_temp.rewritten.contains("let mode = .temp"));
    assert!(out_temp.rewritten.contains("let measured_t = housing.temp"));
    assert!(out_temp.rewritten.contains("measured_t == kelvin_val"));
    assert!(out_temp.rewritten.contains("\"m mm H7 k6 temp\""));
    assert!(out_temp.rewritten.contains(comment));
}

#[test]
fn pin_norm_edition_covers_param_let_invariant_prop_spec_and_nested_if() {
    let src = r#"pub part PinAll(p: Pressure = 1 MPa per "ISO 286-2#Table-1") {
    let a: Pressure = p per "ISO 286-2#Table-2"
    require a > 0 MPa per "ISO 286-2#Table-3", "top"
    if a > 0 MPa {
        let b: Pressure = 2 MPa per "ISO 286-2#Table-4"
        require b > 0 MPa per "ISO 286-2#Table-5", "then"
    } else {
        let c: Pressure = 3 MPa per "ISO 286-2#Table-6"
        require c > 0 MPa per "ISO 286-2#Table-7", "else"
    }
}
pub fn top_inv(x: Pressure) -> Bool per "ISO 286-2#Table-8" { x > 0 MPa }
test "top_prop" (x: Pressure in 1 MPa..2 MPa) per "ISO 286-2#Table-9" { x > 0 MPa }
pub part PinSpec(x: Pressure) per "ISO 286-2#Table-10" {
    require x > 0 MPa per "ISO 286-2#Table-12", "spec"
}
"#;
    let out = pin_norm_edition(src, "ISO", "286-2", "2010");
    let Ok(out) = out else {
        unreachable!("pin_norm_edition failed: {out:?}");
    };
    assert_eq!(out.edit_count, 11);
    assert_eq!(out.reparse_errors, 0);
    assert!(!out.rewritten.contains("per \"ISO 286-2#"));
    assert_eq!(out.rewritten.matches("ISO 286-2:2010#").count(), 11);
}

#[test]
fn rename_skips_anchors_and_pin_norm_handles_multi_citation() {
    let src = r#"pub type bar = 100 kPa
pub part MultiAndAnchor(top: Length = 10 mm, p_guess: Pressure = 100 kPa per "est") {
    let base = top#top
    port a: Duct(100 kPa, 1 kg/s, 300 K)
    port b: Duct(100 kPa, 1 kg/s, 300 K)
    join a#top, b#top
    let q: Pressure = 101 kPa per ["ISO 286-2#Table-1", "ISO 286-2#Table-2"]
    let c = q
    s: Pressure in 1 kPa..500 kPa
    require s == c && p_guess > 0 kPa
    join a, b on base { offset = top }
    if top > 0 mm {
        let local_p: Pressure = 5 kPa per "inner"
        require local_p > 0 kPa
    }
}
"#;
    let renamed = rename_ident_tokens(src, "top", "crown");
    let Ok(renamed) = renamed else {
        unreachable!("rename failed: {renamed:?}");
    };
    assert_eq!(renamed.reparse_errors, 0);
    assert!(renamed.rewritten.contains("crown: Length = 10 mm"));
    assert!(renamed.rewritten.contains("let base = crown#top"));
    assert!(renamed.rewritten.contains("join a#top, b#top"));
    assert!(renamed.rewritten.contains("offset = crown"));

    let pinned = pin_norm_edition(&renamed.rewritten, "ISO", "286-2", "2010");
    let Ok(pinned) = pinned else {
        unreachable!("pin failed: {pinned:?}");
    };
    assert_eq!(pinned.edit_count, 2);
    assert_eq!(pinned.reparse_errors, 0);
    assert!(
        pinned
            .rewritten
            .contains("per [\"ISO 286-2:2010#Table-1\", \"ISO 286-2:2010#Table-2\"]")
    );
}

#[test]
fn pin_norm_visits_grouped_join_placed_and_factored_unit() {
    let src = r#"//! Ergo rewrite module.
pub part ErgoRewrite() {
    let a = [1, 2] mm
    let h = 10 mm
    let p = mk(a) on h {
        force = {
            let pf = 5 N per "ISO 286-2#Table-1"
            pf
        }
    }
    join on h {
        a {
            preload = {
                let jp = 4 N per "join draft"
                jp
            }
        }
    }
    let f = 3..4 mm per "ISO 286-2#Table-3"
    require p != a && f != a, "ok"
}
"#;
    let pinned = pin_norm_edition(src, "ISO", "286-2", "2010");
    let Ok(pinned) = pinned else {
        unreachable!("pin failed: {pinned:?}");
    };
    assert_eq!(pinned.reparse_errors, 0);
    assert_eq!(pinned.edit_count, 2);
    assert!(pinned.rewritten.contains("ISO 286-2:2010#Table-1"));
    assert!(pinned.rewritten.contains("ISO 286-2:2010#Table-3"));
}

#[test]
fn pin_norm_handles_raw_strings_and_nested_origins() {
    let src = r#"pub part NestedOrigins() {
    let p: Pressure = 1 MPa per r"ISO 286-2#Table-1"
    let q = 2 per "OTHER:2020" (note: {
        let y = 3 per "ISO 286-2#Table-2"
        y
    })
    let a = 4 per "doc" (ctx: {
        let target = 5 per "inner draft"
        target
    })
    require true per "ISO 286-2:2010#1" (ctx: {
        let target = 6 per "inv draft"
        target
    }), "ok"
}
"#;
    let pinned = pin_norm_edition(src, "ISO", "286-2", "2010");
    let Ok(pinned) = pinned else {
        unreachable!("pin failed: {pinned:?}");
    };
    assert_eq!(pinned.reparse_errors, 0);
    assert_eq!(pinned.edit_count, 2);
    assert!(pinned.rewritten.contains("per r\"ISO 286-2:2010#Table-1\""));
    assert!(pinned.rewritten.contains("per \"ISO 286-2:2010#Table-2\""));
}
