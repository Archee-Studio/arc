use arc_compiler::syntax::{
    BinaryOp, Expr, ItemKind, JoinKind, PartMember, TokenKind, format_expr, format_file, lex,
    parse, parse_expr_str, structural_token_hash,
};

type TestResult = Result<(), String>;

fn check(cond: bool, msg: impl Into<String>) -> TestResult {
    if cond { Ok(()) } else { Err(msg.into()) }
}

fn assert_file_roundtrip(src: &str) -> TestResult {
    let first = parse(src);
    check(first.is_ok(), format!("parse errors: {:?}", first.errors))?;
    check(first.green.text() == src, "green CST not lossless")?;
    let f1 = format_file(&first.file);
    let second = parse(&f1);
    check(
        second.is_ok(),
        format!("reparse errors on:\n{f1}\nerrors: {:?}", second.errors),
    )?;
    let f2 = format_file(&second.file);
    check(f1 == f2, format!("format not idempotent:\n--- f1 ---\n{f1}\n--- f2 ---\n{f2}"))?;
    Ok(())
}

fn assert_expr_roundtrip(src: &str) -> Result<Expr, String> {
    let (expr, errs) = parse_expr_str(src);
    check(errs.is_empty(), format!("expr errors for `{src}`: {errs:?}"))?;
    let f1 = format_expr(&expr);
    let (expr2, errs2) = parse_expr_str(&f1);
    check(errs2.is_empty(), format!("reparse errors for `{f1}`: {errs2:?}"))?;
    let f2 = format_expr(&expr2);
    check(f1 == f2, format!("expr format not idempotent: `{f1}` vs `{f2}`"))?;
    Ok(expr)
}

#[test]
fn inner_module_doc_comments_preserve_hashes_and_roundtrip() -> TestResult {
    let base = "arcl 0.1.0\n\n/// Shaft doc\npub part Shaft(d: Length = 40 mm) {\n    invariant d > 0 mm\n}\n";
    let with_docs = "arcl 0.1.0\n//! Flight hardware shaft module\n//!\n//! Holds the rotor interface.\n\n/// Shaft doc\npub part Shaft(d: Length = 40 mm) {\n    invariant d > 0 mm\n}\n";

    let out_base = parse(base);
    let out_docs = parse(with_docs);
    check(out_base.is_ok() && out_docs.is_ok(), "expected clean parses")?;
    check(out_docs.green.text() == with_docs, "green CST not lossless")?;
    check(
        out_base.green.green_hash() == out_docs.green.green_hash(),
        "inner doc comments must preserve green_hash",
    )?;
    check(
        structural_token_hash(base, &lex(base))
            == structural_token_hash(with_docs, &lex(with_docs)),
        "inner doc comments must preserve structural_token_hash",
    )?;
    check(
        out_docs.file.module_docs
            == vec![
                "Flight hardware shaft module".to_owned(),
                String::new(),
                "Holds the rotor interface.".to_owned(),
            ],
        format!("unexpected module_docs: {:?}", out_docs.file.module_docs),
    )?;
    let first_item = out_docs
        .file
        .items
        .first()
        .ok_or_else(|| "missing Shaft item".to_owned())?;
    check(
        first_item.docs == vec!["Shaft doc".to_owned()],
        format!("item doc broken by inner doc: {:?}", first_item.docs),
    )?;
    let formatted = format_file(&out_docs.file);
    check(
        formatted == with_docs,
        format!("unexpected formatted output:\n{formatted}"),
    )?;

    let toks = lex(with_docs);
    check(
        toks.iter()
            .filter(|t| t.kind == TokenKind::InnerDocComment)
            .count()
            == 3,
        "expected 3 InnerDocComment tokens",
    )?;
    check(TokenKind::InnerDocComment.is_trivia(), "InnerDocComment must be trivia")?;

    let str_toks = lex("\"//! not a doc\"");
    check(
        str_toks.iter().all(|t| t.kind != TokenKind::InnerDocComment),
        "//! inside string literal must not lex as InnerDocComment",
    )?;

    let no_header = "//! Headerless module\n\npart A() {}\n";
    assert_file_roundtrip(no_header)?;
    check(
        parse(no_header).file.module_docs == vec!["Headerless module".to_owned()],
        "expected module doc without header",
    )?;

    let before_header = "//! Above header\narcl 0.1.0\n\npart A() {}\n";
    let parsed_before = parse(before_header);
    check(parsed_before.is_ok(), format!("errors: {:?}", parsed_before.errors))?;
    check(
        parsed_before.file.module_docs == vec!["Above header".to_owned()],
        "expected module doc above header",
    )?;
    let fmt_before = format_file(&parsed_before.file);
    check(
        fmt_before == "arcl 0.1.0\n//! Above header\n\npart A() {\n}\n",
        format!("expected doc after header, got:\n{fmt_before}"),
    )?;
    Ok(())
}

#[test]
fn grouped_join_on_and_in_roundtrip() -> TestResult {
    let src = "\
arcl 0.1.0

part Assembly(tall: Length = 2.5 mm, skirt: Length = 1 mm) {
    join on body#start {
        low { lift = 15.95 mm - tall }
        middle { lift = 10.95 mm - tall }
        pin { lift = -skirt, yaw = 90 deg }
        cap
    }
    join in body#top {
        bolt_a { left = 20 mm }
        bolt_b { right = 20 mm }
    }
}
";
    assert_file_roundtrip(src)?;
    let out = parse(src);
    let formatted = format_file(&out.file);
    check(formatted == src, format!("format mismatch:\n{formatted}"))?;
    let part = match out.file.items.first().map(|i| &i.kind) {
        Some(ItemKind::Part(p)) => p,
        _ => return Err("expected Part item".to_owned()),
    };
    let joins: Vec<_> = part
        .members
        .iter()
        .filter_map(|m| match m {
            PartMember::Join {
                targets,
                kind,
                hosts,
                entries,
                ..
            } => Some((targets, *kind, hosts, entries)),
            _ => None,
        })
        .collect();
    check(joins.len() == 2, format!("expected 2 joins, got {}", joins.len()))?;
    let (t0, k0, h0, e0) = joins.first().ok_or_else(|| "missing join 0".to_owned())?;
    check(t0.is_empty() && *k0 == JoinKind::On && h0.len() == 1, "bad join on header")?;
    check(e0.len() == 4, format!("expected 4 entries, got {}", e0.len()))?;
    check(
        e0.get(2).is_some_and(|e| e.options.len() == 2),
        "expected pin entry with 2 options",
    )?;
    check(
        e0.get(3).is_some_and(|e| e.options.is_empty()),
        "expected cap entry with 0 options",
    )?;
    let (t1, k1, h1, e1) = joins.get(1).ok_or_else(|| "missing join 1".to_owned())?;
    check(t1.is_empty() && *k1 == JoinKind::In && h1.len() == 1, "bad join in header")?;
    check(e1.len() == 2, format!("expected 2 entries, got {}", e1.len()))?;

    let empty_group = "arcl 0.1.0\n\npart Empty() {\n    join on body#start {}\n}\n";
    assert_file_roundtrip(empty_group)?;
    Ok(())
}

#[test]
fn inline_placed_expressions_and_in_non_regression() -> TestResult {
    let src = "\
arcl 0.1.0

part Plate() {
    low = ring(tall: 2.5 mm) on body#groove_1
    mid = ring(tall: 2.5 mm) on body#groove_1 { lift = 2 mm }
    corners = hole(d: 11 mm) in body#top { left = 20 mm, right = 20 mm }
    let sleeve = ring { tall: 3 mm } in body#bore { offset = 1 mm }
    let ok = 5 mm in 1 mm..10 mm
    let x_ok = x in a..b
    let fn_in_range = area(r) in 0..100
    let fn_in_sym_range = area(r) in lo..hi
    solve d: Length in 1 mm..=10 mm
    let total = for i in 0..4 { i }
}
";
    assert_file_roundtrip(src)?;
    let out = parse(src);
    let formatted = format_file(&out.file);
    check(formatted == src, format!("format mismatch:\n{formatted}"))?;
    let part = match out.file.items.first().map(|i| &i.kind) {
        Some(ItemKind::Part(p)) => p,
        _ => return Err("expected Part item".to_owned()),
    };

    check(
        part.members.iter().any(|m| matches!(
            m,
            PartMember::Assign {
                name,
                value: Expr::Placed {
                    kind: JoinKind::On,
                    options,
                    ..
                },
                ..
            } if name == "low" && options.is_empty()
        )),
        "expected low = ring(...) on body#groove_1",
    )?;
    check(
        part.members.iter().any(|m| matches!(
            m,
            PartMember::Assign {
                name,
                value: Expr::Placed {
                    kind: JoinKind::On,
                    options,
                    ..
                },
                ..
            } if name == "mid" && options.len() == 1
        )),
        "expected mid = ring(...) on body#groove_1 { lift = 2 mm }",
    )?;
    check(
        part.members.iter().any(|m| matches!(
            m,
            PartMember::Assign {
                name,
                value: Expr::Placed {
                    kind: JoinKind::In,
                    options,
                    ..
                },
                ..
            } if name == "corners" && options.len() == 2
        )),
        "expected corners = hole(...) in body#top { ... }",
    )?;
    check(
        part.members.iter().any(|m| matches!(
            m,
            PartMember::Let {
                name,
                value: Expr::Placed {
                    value,
                    kind: JoinKind::In,
                    options,
                    ..
                },
                ..
            } if name == "sleeve" && matches!(value.as_ref(), Expr::StructLit { .. }) && options.len() == 1
        )),
        "expected let sleeve = ring { ... } in body#bore { ... }",
    )?;

    for member_name in ["ok", "x_ok", "fn_in_range", "fn_in_sym_range"] {
        check(
            part.members.iter().any(|m| matches!(
                m,
                PartMember::Let {
                    name,
                    value: Expr::Binary { op: BinaryOp::In, .. },
                    ..
                } if name == member_name
            )),
            format!("expected `{member_name}` to remain BinaryOp::In"),
        )?;
    }

    let (placed_call, errs) = parse_expr_str("ring(tall: 2.5 mm) on body#groove_1");
    check(errs.is_empty(), format!("errors: {errs:?}"))?;
    if let Expr::Placed { value, .. } = placed_call {
        if let Expr::Call { args, arg_names, .. } = value.as_ref() {
            check(args.len() == 1, "expected 1 call arg")?;
            check(
                arg_names == &vec![Some("tall".to_owned())],
                format!("unexpected arg_names: {arg_names:?}"),
            )?;
        } else {
            return Err("expected Call inside Placed".to_owned());
        }
    } else {
        return Err("expected Placed expr".to_owned());
    }
    Ok(())
}

#[test]
fn factored_unit_suffixes_on_lists_and_ranges() -> TestResult {
    let list_1d = assert_expr_roundtrip("[0, 20, 80] mm")?;
    check(
        matches!(
            &list_1d,
            Expr::FactoredUnit { expr, unit, .. }
                if matches!(expr.as_ref(), Expr::List { items, .. } if items.len() == 3)
                    && unit.factors.first().is_some_and(|f| f.symbol == "mm")
        ),
        format!("unexpected 1d list expr: {list_1d:?}"),
    )?;

    let list_2d = assert_expr_roundtrip("[[0, 0], [60, 0], [0, 60]] mm")?;
    check(
        matches!(
            &list_2d,
            Expr::FactoredUnit { expr, .. }
                if matches!(expr.as_ref(), Expr::List { items, .. } if items.len() == 3)
        ),
        format!("unexpected 2d list expr: {list_2d:?}"),
    )?;

    let flow_range = assert_expr_roundtrip("38..46 kg/s")?;
    check(
        matches!(
            &flow_range,
            Expr::FactoredUnit { expr, unit, .. }
                if matches!(expr.as_ref(), Expr::Range { start, end, inclusive: false, .. }
                    if matches!(start.as_ref(), Expr::Int { raw, .. } if raw == "38")
                        && matches!(end.as_ref(), Expr::Int { raw, .. } if raw == "46"))
                    && unit.factors.len() == 2
        ),
        format!("unexpected flow range expr: {flow_range:?}"),
    )?;

    let inc_range = assert_expr_roundtrip("0..=100 mm")?;
    check(
        matches!(
            &inc_range,
            Expr::FactoredUnit { expr, .. }
                if matches!(expr.as_ref(), Expr::Range { inclusive: true, .. })
        ),
        format!("unexpected inclusive range expr: {inc_range:?}"),
    )?;

    let explicit_range = assert_expr_roundtrip("38 kg/s..46 kg/s")?;
    check(
        matches!(
            &explicit_range,
            Expr::Range { start, end, inclusive: false, .. }
                if matches!(start.as_ref(), Expr::Quantity { .. })
                    && matches!(end.as_ref(), Expr::Quantity { .. })
        ),
        format!("explicit range must stay Expr::Range: {explicit_range:?}"),
    )?;

    let (_, trail_err) = parse_expr_str("[0, 20, 80] foo");
    check(
        !trail_err.is_empty(),
        "unknown ident after list must not parse as FactoredUnit",
    )?;

    let (_, nl_err) = parse_expr_str("[0, 20, 80]\nmm");
    check(
        !nl_err.is_empty(),
        "unit on next line after list must not parse as FactoredUnit",
    )?;

    Ok(())
}
