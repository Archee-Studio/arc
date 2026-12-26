use super::{TokenKind, lex};
use crate::report::Source;

fn kinds(text: &str) -> Vec<TokenKind> {
    let (tokens, reports) = lex(&Source::new("t.arcl", text));
    assert!(reports.is_empty(), "{reports:?}");
    tokens.into_iter().map(|token| token.kind).collect()
}

#[test]
fn a_number_takes_its_unit_and_fit() {
    let found = kinds("80 mm k6");
    let TokenKind::Number { value, unit, fit } = &found[0] else {
        panic!("{found:?}");
    };
    assert!((value - 80.0).abs() < 1e-12);
    assert_eq!(unit.as_ref().map(|unit| unit.name.as_str()), Some("mm"));
    assert_eq!(fit.as_deref(), Some("k6"));
}

#[test]
fn a_unit_stops_before_a_name() {
    let found = kinds("10 mm/z");
    assert_eq!(found.len(), 4);
    assert_eq!(found[1], TokenKind::Mark("/"));
    let found = kinds("2 * bolt");
    assert_eq!(found.len(), 4);
    let found = kinds("5 mm-x");
    assert_eq!(found[1], TokenKind::Mark("-"));
}

#[test]
fn unit_boundaries_do_not_eat_operators() {
    let sub = kinds("10 m - 5 mm");
    assert!(
        matches!(&sub[0], TokenKind::Number { value, unit: Some(u), .. } if (*value - 10.0).abs() < 1e-12 && u.name == "m")
    );
    assert_eq!(sub[1], TokenKind::Mark("-"));
    assert!(
        matches!(&sub[2], TokenKind::Number { value, unit: Some(u), .. } if (*value - 5.0).abs() < 1e-12 && u.name == "mm")
    );

    let mul = kinds("10 N/mm * 2");
    assert!(matches!(&mul[0], TokenKind::Number { unit: Some(u), .. } if u.name == "N/mm"));
    assert_eq!(mul[1], TokenKind::Mark("*"));
    assert!(
        matches!(&mul[2], TokenKind::Number { value, unit: None, .. } if (*value - 2.0).abs() < 1e-12)
    );

    let neg_exp = kinds("10 m^-2");
    assert!(matches!(&neg_exp[0], TokenKind::Number { unit: Some(u), .. } if u.name == "m^-2"));

    let inch = kinds("10 inch");
    assert!(matches!(&inch[0], TokenKind::Number { unit: Some(u), .. } if u.name == "inch"));
}

#[test]
fn unit_boundaries_do_not_eat_calls_or_identifiers() {
    let call = kinds("2 min(a, b)");
    assert!(matches!(&call[0], TokenKind::Number { unit: None, .. }));
    assert_eq!(call[1], TokenKind::Word("min".to_owned()));
    assert_eq!(call[2], TokenKind::Mark("("));

    for ident in ["m", "s", "h", "t", "g", "in"] {
        let tok = kinds(&format!("2 {ident}(x)"));
        assert!(
            matches!(&tok[0], TokenKind::Number { unit: None, .. }),
            "{ident}: {tok:?}"
        );
        assert_eq!(tok[1], TokenKind::Word(ident.to_owned()), "{ident}");
        assert_eq!(tok[2], TokenKind::Mark("("), "{ident}");
    }

    let under = kinds("10 m_foo");
    assert!(matches!(&under[0], TokenKind::Number { unit: None, .. }));
    assert_eq!(under[1], TokenKind::Word("m_foo".to_owned()));
}

#[test]
fn atomic_tokens_for_percent_scale_asym_tol_and_fit_pair() {
    let pct = kinds("50%");
    assert!(matches!(pct[0], TokenKind::Percent(v) if (v - 50.0).abs() < 1e-12));

    let pct_spaced = kinds("50 %");
    assert!(matches!(
        pct_spaced[0],
        TokenKind::Number { unit: None, .. }
    ));
    assert_eq!(pct_spaced[1], TokenKind::Mark("%"));

    let scale = kinds("1:2");
    assert!(matches!(
        scale[0],
        TokenKind::Scale { num, denom, .. } if (num - 1.0).abs() < 1e-12 && (denom - 2.0).abs() < 1e-12
    ));

    let tol = kinds("120 mm +0.02/-0.01");
    assert!(
        matches!(&tol[1], TokenKind::AsymTol { upper, lower } if (upper.0 - 0.02).abs() < 1e-12 && (lower.0 - 0.01).abs() < 1e-12)
    );

    let add_div = kinds("120 mm + 0.02 / -0.01");
    assert_eq!(add_div[1], TokenKind::Mark("+"));

    let fit = kinds("d @ H7/k6");
    assert_eq!(fit[1], TokenKind::Mark("@"));
    assert_eq!(fit[2], TokenKind::FitPair("H7/k6".to_owned()));

    let div = kinds("d1/d2");
    assert_eq!(div[0], TokenKind::Word("d1".to_owned()));
    assert_eq!(div[1], TokenKind::Mark("/"));
    assert_eq!(div[2], TokenKind::Word("d2".to_owned()));

    let anchor = kinds("u = @a1/b2");
    assert_eq!(anchor[2], TokenKind::Mark("@"));
    assert_eq!(anchor[3], TokenKind::Word("a1".to_owned()));
    assert_eq!(anchor[4], TokenKind::Mark("/"));
}
