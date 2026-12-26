use crate::ast::{ExprKind, Member};
use crate::format::format;
use crate::lexer::{TokenKind, lex};
use crate::parse::{expression, parse};
use crate::report::Source;

fn parse_part(body: &str) -> (crate::ast::File, Vec<crate::report::Report>) {
    let text = format!("arc 0.1.0\npart p {{\n{body}\n}}\n");
    parse(&Source::new("t.arcl", text))
}

fn parse_expr(text: &str) -> (Option<crate::ast::Expr>, Vec<crate::report::Report>) {
    expression(&Source::new("t.arcl", text))
}

#[test]
fn sugar_01_comma_let() {
    let (file, reports) = parse_part("  let r_in = 10 mm, r_body = 20 mm, g = 2 mm");
    assert!(reports.is_empty(), "{reports:?}");
    let names: Vec<_> = file.parts[0]
        .members
        .iter()
        .filter_map(Member::name)
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(names, ["r_in", "r_body", "g"]);
}

#[test]
fn sugar_02_record_destructuring() {
    let (file, reports) = parse_part(
        "  let { d, outside, width } = table\n  let { d: bore, outside: big } = row\n  { a, b: c } = table",
    );
    assert!(reports.is_empty(), "{reports:?}");
    let names: Vec<_> = file.parts[0]
        .members
        .iter()
        .filter_map(Member::name)
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(names, ["d", "outside", "width", "bore", "big", "a", "c"]);
}

#[test]
fn sugar_03_list_destructuring() {
    let (file, reports) = parse_part("  let [x, y] = pt\n  let [u, v, _] = p3");
    assert!(reports.is_empty(), "{reports:?}");
    let names: Vec<_> = file.parts[0]
        .members
        .iter()
        .filter_map(Member::name)
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(names, ["x", "y", "u", "v"]);
}

#[test]
fn sugar_04_field_shorthand() {
    let (file, reports) = parse_part("  w = wheel { module, teeth, width, bore }");
    assert!(reports.is_empty(), "{reports:?}");
    let Some(Member::Set(field)) = file.parts[0].member("w") else {
        panic!("missing w");
    };
    let ExprKind::Record { of, fields } = &field.value.kind else {
        panic!("expected record");
    };
    assert_eq!(of.as_ref().map(|n| n.text.as_str()), Some("wheel"));
    assert_eq!(fields.len(), 4);
    assert!(matches!(&fields[2].value.kind, ExprKind::Path(p) if p.text() == "width"));
}

#[test]
fn sugar_05_record_spread() {
    let (file, reports) =
        parse_part("  g = gear { ..base, teeth = 92, helix = -10 deg }\n  r = { ..rec, x = 5 mm }");
    assert!(reports.is_empty(), "{reports:?}");
    let Some(Member::Set(g)) = file.parts[0].member("g") else {
        panic!("missing g");
    };
    assert!(matches!(&g.value.kind, ExprKind::Spread { of: Some(of), .. } if of.text == "gear"));
    let Some(Member::Set(r)) = file.parts[0].member("r") else {
        panic!("missing r");
    };
    assert!(matches!(&r.value.kind, ExprKind::Spread { of: None, .. }));
}

#[test]
fn sugar_06_chained_comparisons() {
    let (expr, reports) = parse_expr("8 deg <= beta <= 20 deg");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::And, _, _)
    ));

    let (expr, reports) = parse_expr("a < b <= c < d");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::And, _, _)
    ));
}

#[test]
fn sugar_07_tolerance_literals() {
    let (sym, reports) = parse_expr("196 mm +- 0.1 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        sym.unwrap().kind,
        ExprKind::Tolerance {
            symmetric: true,
            ..
        }
    ));

    let (asym, reports) = parse_expr("120 mm +0.03/-0 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        asym.unwrap().kind,
        ExprKind::Tolerance {
            symmetric: false,
            ..
        }
    ));

    let (add_div, reports) = parse_expr("120 mm + 0.03 / -0.01");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        add_div.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::Add, _, _)
    ));
}

#[test]
fn sugar_08_unit_conversion_and_inches() {
    let (conv, reports) = parse_expr("helix as deg");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(conv.unwrap().kind, ExprKind::Convert { unit, .. } if unit.name == "deg"));

    let (inch_lit, reports) = parse_expr("10 in");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        inch_lit.unwrap().kind,
        ExprKind::Number { value, unit: Some(u), .. } if (value - 10.0).abs() < 1e-12 && u.name == "in"
    ));

    let (inch_conv, reports) = parse_expr("25.4 mm as in");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(inch_conv.unwrap().kind, ExprKind::Convert { unit, .. } if unit.name == "in"));

    let (inch_mem, reports) = parse_expr("10 in in 0..=1 ft");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(inch_mem.unwrap().kind, ExprKind::In { .. }));

    let (sum_as, reports) = parse_expr("100 mm + 50 mm as m == 0.15");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        sum_as.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::Equal, left, _) if matches!(left.kind, ExprKind::Convert { .. })
    ));
}

#[test]
fn sugar_09_list_unit_broadcast() {
    let (expr, reports) = parse_expr("[0, 20, 60, 100] mm");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::List(items) = expr.unwrap().kind else {
        panic!("expected list");
    };
    assert_eq!(items.len(), 4);
    assert!(matches!(&items[3].kind, ExprKind::Number { unit: Some(u), .. } if u.name == "mm"));

    let (nested, reports) = parse_expr("[[0, 0], [40, 0], [40, 80]] mm");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::List(rows) = nested.unwrap().kind else {
        panic!("expected list");
    };
    let ExprKind::List(first) = &rows[0].kind else {
        panic!("expected nested list");
    };
    assert!(matches!(&first[0].kind, ExprKind::Number { unit: Some(u), .. } if u.name == "mm"));

    let (_, reports) = parse_expr("[10 deg, 20] mm");
    assert!(!reports.is_empty(), "expected double-unit conflict");
}

#[test]
fn sugar_10_percent_and_scale() {
    let (pct, reports) = parse_expr("97%");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        pct.unwrap().kind,
        ExprKind::Number { value, unit: None, .. } if (value - 0.97).abs() < 1e-12
    ));

    let (scale, reports) = parse_expr("1:2");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        scale.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::Div, _, _)
    ));

    let (_, reports) = parse_expr("1:0");
    assert!(!reports.is_empty(), "expected divide by zero scale error");

    let (_, reports) =
        parse_part("  in d: length\n  scale = 1:2\n  eff = 97%\n  let { d: bore } = row");
    assert!(reports.is_empty(), "{reports:?}");
}

#[test]
fn sugar_11_numeric_underscores() {
    for sample in [
        "10_000 h",
        "210_000 MPa",
        "10_000_000",
        "1_234.56_7",
        "1_0e1_2",
    ] {
        let (tokens, reports) = lex(&Source::new("t.arcl", sample));
        assert!(reports.is_empty(), "{sample}: {reports:?}");
        assert!(
            matches!(tokens[0].kind, TokenKind::Number { .. }),
            "{sample}: {tokens:?}"
        );
    }
}

#[test]
fn sugar_12_list_comprehension() {
    let (expr, reports) = parse_expr("[polar(r, k * 60 deg) for k in 0..6]");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::Comp { clauses, .. } if clauses.len() == 1));

    let (expr, reports) = parse_expr("[x for x in xs if x > 10 mm]");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Comp { clauses, .. } if clauses[0].guards.len() == 1
    ));

    let (expr, reports) = parse_expr("[[x, y] for x in 0..3 for y in 0..3]");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::Comp { clauses, .. } if clauses.len() == 2));
}

#[test]
fn sugar_13_pipe_operator() {
    let (expr, reports) = parse_expr("a |> f |> g(2)");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::Call { name, args } = expr.unwrap().kind else {
        panic!("expected call");
    };
    assert_eq!(name.text, "g");
    assert_eq!(args.len(), 2);
    assert!(
        matches!(&args[0].kind, ExprKind::Call { name, args } if name.text == "f" && args.len() == 1)
    );

    let (expr, reports) = parse_expr("a + b |> abs == 5 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::Equal, left, _) if matches!(left.kind, ExprKind::Call { .. })
    ));
}

#[test]
fn sugar_14_range_and_in() {
    let (expr, reports) = parse_expr("d in 20..=100 mm and w > 5 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::And, left, _) if matches!(left.kind, ExprKind::In { .. })
    ));

    let (expr, reports) = parse_expr("x in [1, 2, 3]");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::In { .. }));
}

#[test]
fn sugar_15_match_expression() {
    let (expr, reports) =
        parse_expr("match speed {\n  ..3 mps => 9\n  3..=10 mps => 8\n  1 | 2 => 5\n  _ => 7\n}");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::Match { arms, .. } = expr.unwrap().kind else {
        panic!("expected match");
    };
    assert_eq!(arms.len(), 4);
    assert_eq!(arms[2].patterns.len(), 2);
}

#[test]
fn sugar_16_coalesce_and_none() {
    let (expr, reports) = parse_expr("corner ?? 0.06 * a");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::Coalesce(_, _)));

    let (expr, reports) = parse_expr("none ?? 5 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(
        matches!(expr.unwrap().kind, ExprKind::Coalesce(left, _) if matches!(left.kind, ExprKind::None))
    );
}

#[test]
fn sugar_17_typed_hole() {
    let (file, reports) =
        parse_part("  size = ? in [20 mm, 25 mm, 30 mm]\n  alt = ? from 20..=30 mm\n  bare = ?");
    assert!(reports.is_empty(), "{reports:?}");
    let Some(Member::Set(s)) = file.parts[0].member("size") else {
        panic!("missing size");
    };
    assert!(matches!(s.value.kind, ExprKind::HolePick { .. }));
    let Some(Member::Set(a)) = file.parts[0].member("alt") else {
        panic!("missing alt");
    };
    assert!(matches!(a.value.kind, ExprKind::HolePick { .. }));
    let Some(Member::Set(b)) = file.parts[0].member("bare") else {
        panic!("missing bare");
    };
    assert!(matches!(b.value.kind, ExprKind::Hole));
}

#[test]
fn sugar_18_approx_within() {
    let (expr, reports) = parse_expr("a_calc ~= a_std within 1%");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Approx { relative: true, .. }
    ));

    let (expr, reports) = parse_expr("a_calc ~= a_std within 0.5 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Approx {
            relative: false,
            ..
        }
    ));
}

#[test]
fn sugar_19_with_block() {
    let (file, reports) =
        parse_part("  with table { let low = d / 2, let high = outside / 2, b = width }");
    assert!(reports.is_empty(), "{reports:?}");
    let names: Vec<_> = file.parts[0]
        .members
        .iter()
        .filter_map(Member::name)
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(names, ["low", "high", "b"]);
}

#[test]
fn sugar_20_string_interpolation() {
    let (expr, reports) = parse_expr("\"Gear m={m} z={z} beta={helix as deg} deg\"");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(
        expr.unwrap().kind,
        ExprKind::Binary(crate::ast::Op::Add, _, _)
    ));

    let (esc, reports) = parse_expr("\"{{literal}}\"");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(esc.unwrap().kind, ExprKind::Text(t) if t == "{literal}"));

    let (doc, reports) = parse_expr("\"{ at, outside, room }\"");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(doc.unwrap().kind, ExprKind::Text(t) if t == "{ at, outside, room }"));

    let (_, reports) = parse_expr("\"bad {m\"");
    assert!(!reports.is_empty());

    let (_, reports) = parse_expr("\"bad {}\"");
    assert!(!reports.is_empty());
}

#[test]
fn formatter_round_trips_all_20_sugars() {
    let src = "\
arc 0.1.0
part demo {
  let r_in = 10 mm, r_body = 20 mm, g = 2 mm
  let { d, outside: big } = table
  let [x, y, _] = p3
  base = { teeth = 40, module = 2 mm }
  w = wheel { module, teeth, width, bore }
  gear2 = gear { ..base, teeth = 92, helix = -10 deg }
  tol_sym = 196 mm +- 0.1 mm
  tol_asym = 120 mm +0.03/-0 mm
  deg_val = helix as deg
  pts = [[0, 0], [40, 0], [40, 80]] mm
  eff = 97%
  sc = 1:2
  life = 10_000 h
  ring = [polar(r, k * 60 deg) for k in 0..6]
  piped = a |> f |> g(2)
  grade = match speed {
    ..3 mps => 9
    3..=10 mps => 8
    _ => 7
  }
  c = corner ?? 0.06 * a
  size = ? in [20 mm, 25 mm, 30 mm]
  with table {
    let low = d / 2
    b = width
  }
  label = \"Gear m={m} z={z} beta={helix as deg} deg\"
  check 8 deg <= beta <= 20 deg
  check d in 20..=100 mm
  check a_calc ~= a_std within 1%
  check a_calc ~= a_std within 0.5 mm
}
";
    let formatted = format(&Source::new("demo.arcl", src));
    let (_, reports) = parse(&Source::new("demo.arcl", &formatted));
    assert!(
        reports.is_empty(),
        "formatted:\n{formatted}\nreports: {reports:?}"
    );
}

#[test]
fn within_membership_and_inch_alias() {
    let (expr, reports) = parse_expr("x within 20..=100 mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::In { .. }));

    let (inch_within, reports) = parse_expr("10 in within 0..=1 ft");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(inch_within.unwrap().kind, ExprKind::In { .. }));

    let (inch_word, reports) = parse_expr("10 inch within 0..=1 ft");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(inch_word.unwrap().kind, ExprKind::In { .. }));

    let (param_ok, reports) = parse_part("  in within = 0.03\n  check abs(1 - 1) <= within");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(param_ok.parts[0].member("within").is_some());
}

#[test]
fn partial_unit_broadcast_is_rejected_and_keywords_skipped() {
    let (_, reports) = parse_expr("[x, 10] mm");
    assert!(!reports.is_empty(), "expected partial broadcast error");

    let (_, reports) = parse_expr("[1 + 2, 10] mm");
    assert!(!reports.is_empty(), "expected partial broadcast error");

    let (expr, reports) = parse_expr("[1, 2] within 0..10");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::In { .. }));

    let (expr, reports) = parse_expr("[[0, 0], [40, 80]] mm");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(expr.unwrap().kind, ExprKind::List(_)));

    assert!(super::form::is_non_unit_keyword("match"));
    assert!(super::form::is_non_unit_keyword("where"));
    assert!(super::form::is_non_unit_keyword("within"));
}

#[test]
fn if_else_block_and_chained_else_if_syntax() {
    let (expr, reports) = parse_expr("if a > 0 { 10 mm } else { 20 mm }");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::Call { name, args } = expr.unwrap().kind else {
        panic!("expected if call");
    };
    assert_eq!(name.text, "if");
    assert_eq!(args.len(), 3);

    let (chain, reports) = parse_expr("if a > 10 { 1 } else if a > 0 { 2 } else { 3 }");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::Call { name, args } = chain.unwrap().kind else {
        panic!("expected chained if call");
    };
    assert_eq!(name.text, "if");
    assert!(
        matches!(&args[2].kind, ExprKind::Call { name, args } if name.text == "if" && args.len() == 3)
    );

    let (paren_cond, reports) = parse_expr("if (a > 0) { 1 } else { 2 }");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(matches!(paren_cond.unwrap().kind, ExprKind::Call { name, .. } if name.text == "if"));

    let (legacy, reports) = parse_expr("if(a > 0, 10 mm, 20 mm)");
    assert!(reports.is_empty(), "{reports:?}");
    assert!(
        matches!(legacy.unwrap().kind, ExprKind::Call { name, args } if name.text == "if" && args.len() == 3)
    );

    let (_, reports) = parse_expr("if a > 0 { 10 mm }");
    assert!(!reports.is_empty(), "expected missing else error");
}

#[test]
fn fit_pair_atomic_token_parses_without_adjacency_checks() {
    let (expr, reports) = parse_expr("d @ H7/k6");
    assert!(reports.is_empty(), "{reports:?}");
    let ExprKind::Call { name, args } = expr.unwrap().kind else {
        panic!("expected fit call");
    };
    assert_eq!(name.text, "fit");
    assert!(matches!(&args[1].kind, ExprKind::Text(spec) if spec == "H7/k6"));
}
