use arc_compiler::syntax::{Expr, RedElement, TokenKind, format_expr, parse, parse_expr_str};

type TestResult = Result<(), String>;

fn check(cond: bool, msg: impl Into<String>) -> TestResult {
    if cond { Ok(()) } else { Err(msg.into()) }
}

#[test]
fn green_hash_ignores_comments_and_whitespace() -> TestResult {
    let comment_prefix = ["/", "/"].concat();
    let base = "arcl 0.1.0\n\npub part Shaft(d: Length = 40 mm @ H7/k6) {\n    invariant d > 0 mm\n}\n";
    let edited = format!(
        "{comment_prefix} flight hardware shaft\narcl   0.1.0\n\n\n{comment_prefix} extra spacing\npub   part  Shaft(  d:  Length = 40  mm @ H7/k6 )  {{\n        invariant   d > 0 mm   {comment_prefix} positive\n}}\n"
    );
    let semantic = "arcl 0.1.0\n\npub part Shaft(d: Length = 42 mm @ H7/k6) {\n    invariant d > 0 mm\n}\n";

    let a = parse(base);
    let b = parse(&edited);
    let c = parse(semantic);

    check(a.is_ok() && b.is_ok() && c.is_ok(), "expected clean parses")?;
    check(a.green.text() == base, "base green CST not lossless")?;
    check(b.green.text() == edited, "edited green CST not lossless")?;
    check(
        a.green.green_hash() == b.green.green_hash(),
        "comment and whitespace edits must preserve green_hash".to_owned(),
    )?;
    check(
        a.green.green_hash() != c.green.green_hash(),
        "semantic edit must change green_hash".to_owned(),
    )?;
    let ha = arc_compiler::syntax::structural_token_hash(base, &arc_compiler::syntax::lex(base));
    let hb = arc_compiler::syntax::structural_token_hash(&edited, &arc_compiler::syntax::lex(&edited));
    let hc = arc_compiler::syntax::structural_token_hash(semantic, &arc_compiler::syntax::lex(semantic));
    check(
        ha == hb && ha != hc,
        "structural_token_hash must match Blood 0 trivia-invariance".to_owned(),
    )?;
    Ok(())
}

#[test]
fn red_node_spans_match_exact_source_bytes() -> TestResult {
    let src = "arcl 0.1.0\npart Nozzle(t: Length = 2.5 mm) {}\n";
    let out = parse(src);
    check(out.is_ok(), "expected valid parse")?;
    let red = out.green.red();
    let full = red.span();
    check(full.slice(src) == src, "root red span mismatch")?;

    let mut found_nozzle = false;
    for child in red.children() {
        if let RedElement::Node(node) = child
            && node.span().slice(src).starts_with("part Nozzle")
        {
            found_nozzle = true;
            let expected = "part Nozzle(t: Length = 2.5 mm) {}";
            check(
                node.span().slice(src) == expected,
                format!("got span slice {:?}", node.span().slice(src)),
            )?;
        }
    }
    check(found_nozzle, "did not find Nozzle red node")?;
    Ok(())
}

#[test]
fn lexer_covers_all_operators_and_per_keyword() -> TestResult {
    let src = "&& || ! == != <= >= < > + - * / ^ .. ..= -> => |> @ +- per";
    let tokens = arc_compiler::syntax::lex(src);
    let kinds: Vec<TokenKind> = tokens
        .into_iter()
        .map(|t| t.kind)
        .filter(|k| !k.is_trivia() && *k != TokenKind::Eof)
        .collect();
    let expected = vec![
        TokenKind::AndAnd,
        TokenKind::OrOr,
        TokenKind::Bang,
        TokenKind::EqEq,
        TokenKind::BangEq,
        TokenKind::LtEq,
        TokenKind::GtEq,
        TokenKind::Lt,
        TokenKind::Gt,
        TokenKind::Plus,
        TokenKind::Minus,
        TokenKind::Star,
        TokenKind::Slash,
        TokenKind::Caret,
        TokenKind::DotDot,
        TokenKind::DotDotEq,
        TokenKind::Arrow,
        TokenKind::FatArrow,
        TokenKind::PipeArrow,
        TokenKind::At,
        TokenKind::PlusMinus,
        TokenKind::Per,
    ];
    check(kinds == expected, format!("operator mismatch: {kinds:?}"))?;
    Ok(())
}

#[test]
fn error_recovery_preserves_subsequent_items_and_text() -> TestResult {
    let src = "arcl 0.1.0\n\npart Broken( {\n    let x = @@@\n}\n\npub part Healthy(d: Length = 12 mm) {\n    invariant d > 0 mm\n}\n";
    let out = parse(src);
    check(!out.errors.is_empty(), "expected parse errors on broken part")?;
    check(
        out.green.text() == src,
        "lossless green CST must preserve broken source verbatim".to_owned(),
    )?;
    check(
        out.file.items.len() >= 2,
        format!("expected recovery to parse Healthy part, got {} items", out.file.items.len()),
    )?;
    Ok(())
}

#[test]
fn quantity_newline_boundary_and_expr_fmt() -> TestResult {
    let (q, q_errs) = parse_expr_str("15 MPa * m^(1/2)");
    check(q_errs.is_empty(), format!("quantity errors: {q_errs:?}"))?;
    check(matches!(q, Expr::Quantity { .. }), "expected Quantity expr")?;
    check(
        format_expr(&q) == "15 MPa * m^(1/2)",
        format!("unexpected formatted quantity: {}", format_expr(&q)),
    )?;

    let src = "arcl 0.1.0\n\npart Stiffener() {\n    let count = 6\n    width = 10 mm\n}\n";
    let out = parse(src);
    check(out.is_ok(), format!("newline parse error: {:?}", out.errors))?;

    let (div_expr, div_errs) = parse_expr_str("80 mm / blades");
    check(div_errs.is_empty(), format!("div expr errors: {div_errs:?}"))?;
    check(
        matches!(
            div_expr,
            Expr::Binary {
                op: arc_compiler::syntax::ast::BinaryOp::Div,
                ..
            }
        ),
        format!("expected binary Div for `80 mm / blades`, got {div_expr:?}"),
    )?;

    let (vel_expr, vel_errs) = parse_expr_str("80 mm / s");
    check(vel_errs.is_empty(), format!("vel expr errors: {vel_errs:?}"))?;
    check(
        matches!(vel_expr, Expr::Quantity { .. }),
        format!("expected compound unit Quantity for `80 mm / s`, got {vel_expr:?}"),
    )?;
    Ok(())
}

#[test]
fn an_empty_record_is_written_without_a_gap() -> TestResult {
    let (expr, errors) = parse_expr_str("Cad {  }");
    check(errors.is_empty(), "expected a clean parse")?;
    let written = format_expr(&expr);
    check(written == "Cad {}", format!("got `{written}`"))
}

#[test]
fn interpolated_segments_ignore_braces_inside_strings() -> TestResult {
    use arc_compiler::syntax::{StringSegment, parse_interpolated_segments};

    let cases = [
        (
            r#"a ${"}"} b"#,
            vec![
                StringSegment::Literal("a ".to_owned()),
                StringSegment::Expr(r#""}""#.to_owned()),
                StringSegment::Literal(" b".to_owned()),
            ],
        ),
        (
            r#"${"a}b"}"#,
            vec![StringSegment::Expr(r#""a}b""#.to_owned())],
        ),
        (
            r#"${"a\"}"}"#,
            vec![StringSegment::Expr(r#""a\"}""#.to_owned())],
        ),
        (
            r#"${"a\\"}"#,
            vec![StringSegment::Expr(r#""a\\""#.to_owned())],
        ),
        (
            r#"${r"}"}"#,
            vec![StringSegment::Expr(r#"r"}""#.to_owned())],
        ),
        (
            r#"${r"a\" + "}"}"#,
            vec![StringSegment::Expr(r#"r"a\" + "}""#.to_owned())],
        ),
        (
            r#"${"a}b" + { let x = "}"; x }}"#,
            vec![StringSegment::Expr(r#""a}b" + { let x = "}"; x }"#.to_owned())],
        ),
    ];
    for (input, expected) in cases {
        let actual = parse_interpolated_segments(input);
        check(
            actual == expected,
            format!("for `{input}`: expected {expected:?}, got {actual:?}"),
        )?;
    }
    Ok(())
}
