use arc_compiler::lint::{RewriteError, pin_norm_edition, rename_ident_tokens, settle_assumption};

const ALL_KEYWORDS: [&str; 46] = [
    "arcl",
    "use",
    "as",
    "pub",
    "package",
    "workspace",
    "part",
    "port",
    "fn",
    "type",
    "enum",
    "trait",
    "layer",
    "let",
    "solve",
    "eq",
    "rel",
    "connect",
    "invariant",
    "prop",
    "spec",
    "test",
    "requires",
    "ensures",
    "needs",
    "provide",
    "if",
    "else",
    "match",
    "for",
    "in",
    "where",
    "self",
    "given",
    "measured",
    "assumed",
    "per",
    "true",
    "false",
    "unit",
    "forall",
    "exists",
    "case",
    "minimize",
    "maximize",
    "join",
];

#[test]
fn rename_rejects_all_46_keywords_as_source_or_target() {
    let src = "arcl 0.1.0\npub part P(d: Length = 40 mm) {\n    invariant d > 0 mm\n}\n";
    for kw in ALL_KEYWORDS {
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
        "arcl 0.1.0\n{comment}\npub part UnitCheck(m: Length = 40 mm, temp: Temp = 300 K) {{\n    let d = m\n    let fit = d @ H7/k6\n    let s = 15 MPa * m^(1/2)\n    let note = \"m mm H7 k6 temp\"\n    let mode = .temp\n    let measured_t = housing.temp\n    invariant fit > 0 mm && s > 0 MPa && measured_t == temp && note != \"\", \"m\"\n}}\n"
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
    let src = r#"arcl 0.1.0
pub part PinAll(p: Pressure = 1 MPa per "ISO 286-2#Table-1") {
    let a: Pressure = p per "ISO 286-2#Table-2"
    invariant a > 0 MPa per "ISO 286-2#Table-3", "top"
    if a > 0 MPa {
        let b: Pressure = 2 MPa per "ISO 286-2#Table-4"
        invariant b > 0 MPa per "ISO 286-2#Table-5", "then"
    } else {
        let c: Pressure = 3 MPa per "ISO 286-2#Table-6"
        invariant c > 0 MPa per "ISO 286-2#Table-7", "else"
    }
}
pub invariant top_inv(x: Pressure) per "ISO 286-2#Table-8" { x > 0 MPa }
pub prop top_prop(x: Pressure in 1 MPa..2 MPa) per "ISO 286-2#Table-9" { x > 0 MPa }
pub spec PinSpec per "ISO 286-2#Table-10" {
    per "ISO 286-2#Table-11"
    invariant x > 0 MPa per "ISO 286-2#Table-12", "spec"
}
"#;
    let out = pin_norm_edition(src, "ISO", "286-2", "2010");
    let Ok(out) = out else {
        unreachable!("pin_norm_edition failed: {out:?}");
    };
    assert_eq!(out.edit_count, 12);
    assert_eq!(out.reparse_errors, 0);
    assert!(!out.rewritten.contains("per \"ISO 286-2#"));
    assert_eq!(out.rewritten.matches("ISO 286-2:2010#").count(), 12);
}

#[test]
fn settle_assumption_covers_nested_if_decls_contracts_and_tolerance() {
    let src = r#"arcl 0.1.0
pub part SettleAll(p_param: Pressure = 1 MPa assumed "param") {
    let p_let: Pressure = p_param assumed "let"
    if p_let > 0 MPa {
        let p_then: Pressure = 2 MPa assumed "then"
        invariant p_then > 0 MPa
    } else {
        let p_else: Pressure = 3 MPa assumed "else"
        invariant p_else > 0 MPa
    }
}
pub invariant inv_item(x: Pressure) assumed "inv" { x > 0 MPa }
pub prop prop_item(x: Pressure in 1 MPa..2 MPa) assumed "prop" { x > 0 MPa }
pub spec spec_item assumed "spec" {
    invariant x > 0 MPa, "s"
}
"#;
    let mut cur = src.to_owned();
    for name in [
        "p_param",
        "p_let",
        "p_then",
        "p_else",
        "inv_item",
        "prop_item",
        "spec_item",
    ] {
        let out = settle_assumption(&cur, name, "measured \"lab test\"");
        let Ok(out) = out else {
            unreachable!("settle_assumption failed for {name}: {out:?}");
        };
        assert_eq!(out.edit_count, 1, "edit count for {name}");
        assert_eq!(out.reparse_errors, 0, "reparse errors for {name}");
        cur = out.rewritten;
    }
    assert!(!cur.contains("assumed "));
}

#[test]
fn rename_skips_anchors_and_pin_norm_handles_multi_citation() {
    let src = r#"arcl 0.1.0
pub unit bar = 100 kPa
pub part MultiAndAnchor(top: Length = 10 mm, p_guess: Pressure = 100 kPa assumed "est") {
    let base = top#top
    port a: Duct(100 kPa, 1 kg/s, 300 K)
    port b: Duct(100 kPa, 1 kg/s, 300 K)
    connect a#top -> [b#top]
    let q: Pressure = 101 kPa per ["ISO 286-2#Table-1", "ISO 286-2#Table-2"]
    let c = q as kPa
    solve s: Pressure in 1 kPa..500 kPa guess p_guess
    eq s == c within 1 kPa
    minimize s where s > 0 kPa
    maximize base where base > 0 mm
    join a, b on base { offset = top }
    case nom {
        let local_p: Pressure = 5 kPa assumed "inner"
        invariant local_p > 0 kPa
    }
    sweep i in 1..3 step 1 {
        invariant i > 0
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
    assert!(renamed.rewritten.contains("connect a#top -> [b#top]"));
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

    let settled = settle_assumption(
        &pinned.rewritten,
        "local_p",
        "per [\"ISO 286-2:2010#Table-1\", \"TCVN 5575:2012#7.4.1\"]",
    );
    let Ok(settled) = settled else {
        unreachable!("settle multi failed: {settled:?}");
    };
    assert_eq!(settled.edit_count, 1);
    assert_eq!(settled.reparse_errors, 0);
    assert!(
        settled
            .rewritten
            .contains("per [\"ISO 286-2:2010#Table-1\", \"TCVN 5575:2012#7.4.1\"]")
    );
}

#[test]
fn pin_norm_and_settle_visit_grouped_join_placed_and_factored_unit() {
    let src = r#"//! Ergo rewrite module.
arcl 0.1.0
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
                let jp = 4 N assumed "join draft"
                jp
            }
        }
    }
    let f = 3..4 mm per "ISO 286-2#Table-3"
    invariant p != a && f != a, "ok"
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

    let settled = settle_assumption(&pinned.rewritten, "jp", "measured \"bench-1\"");
    let Ok(settled) = settled else {
        unreachable!("settle failed: {settled:?}");
    };
    assert_eq!(settled.reparse_errors, 0);
    assert_eq!(settled.edit_count, 1);
    assert!(settled.rewritten.contains("measured \"bench-1\""));
}

#[test]
fn pin_norm_handles_raw_strings_and_nested_origins_and_settle_recurses_origins() {
    let src = r#"arcl 0.1.0
pub part NestedOrigins() {
    let p: Pressure = 1 MPa per r"ISO 286-2#Table-1"
    let q = 2 per "OTHER:2020" (note: {
        let y = 3 per "ISO 286-2#Table-2"
        y
    })
    let a = 4 given "doc" (ctx: {
        let target = 5 assumed "inner draft"
        target
    })
    invariant true per "ISO 286-2:2010#1" (ctx: {
        let target = 6 assumed "inv draft"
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

    let settled = settle_assumption(&pinned.rewritten, "target", "measured \"lab\"");
    let Ok(settled) = settled else {
        unreachable!("settle failed: {settled:?}");
    };
    assert_eq!(settled.reparse_errors, 0);
    assert_eq!(settled.edit_count, 2);
    assert!(!settled.rewritten.contains("inner draft"));
    assert!(!settled.rewritten.contains("inv draft"));
}
