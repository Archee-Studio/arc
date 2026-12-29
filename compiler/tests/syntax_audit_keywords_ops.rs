use std::collections::HashSet;

use arc_compiler::syntax::{
    BinaryOp, Expr, ItemKind, OriginKind, OriginTarget, PartMember, Pattern, Stmt, TokenKind,
    UnaryOp, format_expr, format_file, lex, parse, parse_expr_str, structural_token_hash,
};

type TestResult = Result<(), String>;

fn check(cond: bool, msg: impl Into<String>) -> TestResult {
    if cond { Ok(()) } else { Err(msg.into()) }
}

fn assert_roundtrip(src: &str) -> TestResult {
    let out = parse(src);
    check(out.is_ok(), format!("parse errors: {:?}\n{src}", out.errors))?;
    check(out.green.text() == src, format!("lossless CST mismatch:\n{src}"))?;
    let f1 = format_file(&out.file);
    let r1 = parse(&f1);
    check(r1.is_ok(), format!("reparse errors: {:?}\n{f1}", r1.errors))?;
    let f2 = format_file(&r1.file);
    check(f1 == f2, format!("formatter not idempotent:\nA:\n{f1}\nB:\n{f2}"))?;
    let r2 = parse(&f2);
    check(r1.green.green_hash() == r2.green.green_hash(), "green_hash mismatch".to_owned())
}

fn assert_expr_rt(src: &str) -> Result<Expr, String> {
    let (expr, errs) = parse_expr_str(src);
    check(errs.is_empty(), format!("expr `{src}` errors: {errs:?}"))?;
    let f1 = format_expr(&expr);
    let (e2, errs2) = parse_expr_str(&f1);
    check(errs2.is_empty(), format!("formatted `{f1}` errors: {errs2:?}"))?;
    let f2 = format_expr(&e2);
    check(f1 == f2, format!("expr fmt not idempotent: `{f1}` vs `{f2}`"))?;
    Ok(expr)
}

#[test]
fn all_39_keywords_and_21_ops_lex_cleanly() -> TestResult {
    let keywords = [
        ("arcl", TokenKind::Arcl), ("use", TokenKind::Use), ("as", TokenKind::As),
        ("pub", TokenKind::Pub), ("package", TokenKind::Package), ("workspace", TokenKind::Workspace),
        ("part", TokenKind::Part), ("port", TokenKind::Port), ("fn", TokenKind::Fn),
        ("type", TokenKind::Type), ("enum", TokenKind::Enum), ("trait", TokenKind::Trait),
        ("layer", TokenKind::Layer), ("let", TokenKind::Let), ("solve", TokenKind::Solve),
        ("eq", TokenKind::Eq), ("rel", TokenKind::Rel), ("connect", TokenKind::Connect),
        ("invariant", TokenKind::Invariant), ("prop", TokenKind::Prop), ("spec", TokenKind::Spec),
        ("test", TokenKind::Test), ("requires", TokenKind::Requires), ("ensures", TokenKind::Ensures),
        ("needs", TokenKind::Needs), ("provide", TokenKind::Provide), ("if", TokenKind::If),
        ("else", TokenKind::Else), ("match", TokenKind::Match), ("for", TokenKind::For),
        ("in", TokenKind::In), ("where", TokenKind::Where), ("self", TokenKind::SelfKw),
        ("given", TokenKind::Given), ("measured", TokenKind::Measured), ("assumed", TokenKind::Assumed),
        ("per", TokenKind::Per), ("true", TokenKind::True), ("false", TokenKind::False),
    ];
    check(keywords.len() == 39, "expected 39 keywords")?;
    let mut tags = HashSet::new();
    for (w, k) in keywords {
        check(TokenKind::lookup_keyword(w) == Some(k), format!("lookup `{w}`"))?;
        check(k.is_keyword(), format!("`{w}` is_keyword"))?;
        check(!k.describe().is_empty(), format!("`{w}` describe"))?;
        check(tags.insert(k.as_u16()), format!("dup tag `{w}`"))?;
    }

    let ops = [
        ("&&", TokenKind::AndAnd), ("||", TokenKind::OrOr), ("!", TokenKind::Bang),
        ("==", TokenKind::EqEq), ("!=", TokenKind::BangEq), ("<", TokenKind::Lt),
        ("<=", TokenKind::LtEq), (">", TokenKind::Gt), (">=", TokenKind::GtEq),
        ("+", TokenKind::Plus), ("-", TokenKind::Minus), ("*", TokenKind::Star),
        ("/", TokenKind::Slash), ("^", TokenKind::Caret), ("..", TokenKind::DotDot),
        ("..=", TokenKind::DotDotEq), ("->", TokenKind::Arrow), ("=>", TokenKind::FatArrow),
        ("|>", TokenKind::PipeArrow), ("@", TokenKind::At), ("+-", TokenKind::PlusMinus),
    ];
    check(ops.len() == 21, "expected 21 operators")?;
    for (sym, kind) in ops {
        let toks: Vec<TokenKind> = lex(sym)
            .into_iter()
            .map(|t| t.kind)
            .filter(|k| !k.is_trivia() && *k != TokenKind::Eof)
            .collect();
        check(toks == vec![kind], format!("op `{sym}` lexed as {toks:?}"))?;
        check(tags.insert(kind.as_u16()), format!("dup tag `{sym}`"))?;
    }
    Ok(())
}

#[test]
fn pow_unary_and_pipe_precedence() -> TestResult {
    let pow = assert_expr_rt("2^3^2")?;
    check(
        matches!(&pow, Expr::Binary { op: BinaryOp::Pow, rhs, .. }
            if matches!(rhs.as_ref(), Expr::Binary { op: BinaryOp::Pow, .. })),
        format!("expected right-assoc pow, got {pow:?}"),
    )?;

    let neg_pow = assert_expr_rt("-x^2")?;
    check(
        matches!(&neg_pow, Expr::Unary { op: UnaryOp::Neg, expr, .. }
            if matches!(expr.as_ref(), Expr::Binary { op: BinaryOp::Pow, .. })),
        format!("expected -(x^2), got {neg_pow:?}"),
    )?;

    let paren_pow = assert_expr_rt("(-x)^2")?;
    check(
        matches!(&paren_pow, Expr::Binary { op: BinaryOp::Pow, lhs, .. }
            if matches!(lhs.as_ref(), Expr::Paren { .. })),
        format!("expected (-x)^2, got {paren_pow:?}"),
    )?;

    let neg_exp = assert_expr_rt("x^-2")?;
    check(matches!(neg_exp, Expr::Binary { op: BinaryOp::Pow, .. }), "x^-2")?;

    let pipe_add = assert_expr_rt("a + b |> f")?;
    check(
        matches!(&pipe_add, Expr::Pipe { lhs, .. }
            if matches!(lhs.as_ref(), Expr::Binary { op: BinaryOp::Add, .. })),
        format!("expected (a + b) |> f, got {pipe_add:?}"),
    )?;

    let pipe_logic = assert_expr_rt("a || b && c |> f")?;
    check(
        matches!(&pipe_logic, Expr::Pipe { lhs, .. }
            if matches!(lhs.as_ref(), Expr::Binary { op: BinaryOp::Or, .. })),
        format!("expected (a || (b && c)) |> f, got {pipe_logic:?}"),
    )?;

    let pipe_chain = assert_expr_rt("xs |> filter(|x| x > 0) |> map(|x| x * 2)")?;
    check(
        matches!(&pipe_chain, Expr::Pipe { lhs, .. } if matches!(lhs.as_ref(), Expr::Pipe { .. })),
        format!("expected left-assoc pipe chain, got {pipe_chain:?}"),
    )
}

#[test]
fn tolerance_fit_and_range_precedence() -> TestResult {
    let pct_src = "10 kOhm +- 1%";
    let pct = assert_expr_rt(pct_src)?;
    if let Expr::Tolerance { tol, span, .. } = &pct {
        check(tol.is_percent, "expected percent flag")?;
        check(span.slice(pct_src) == pct_src, format!("span dropped `%`: {:?}", span.slice(pct_src)))?;
        check(tol.span.slice(pct_src) == "1%", format!("tol span: {:?}", tol.span.slice(pct_src)))?;
    } else {
        return Err(format!("expected Tolerance, got {pct:?}"));
    }

    let _ = assert_expr_rt("40 mm +- 0.05 mm")?;
    let _ = assert_expr_rt("10 mm +- 0.5 mm..20 mm +- 0.5 mm")?;
    let _ = assert_expr_rt("1 + -2")?;

    let pow_tol = assert_expr_rt("x^2 +- 0.1")?;
    check(
        matches!(&pow_tol, Expr::Tolerance { value, .. }
            if matches!(value.as_ref(), Expr::Binary { op: BinaryOp::Pow, .. })),
        format!("expected (x^2) +- 0.1, got {pow_tol:?}"),
    )?;

    let neg_tol = assert_expr_rt("-40 degC +- 0.5 degC")?;
    check(
        matches!(&neg_tol, Expr::Tolerance { value, .. }
            if matches!(value.as_ref(), Expr::Unary { op: UnaryOp::Neg, .. })),
        format!("expected (-40 degC) +- 0.5 degC, got {neg_tol:?}"),
    )?;

    let rhs_pow_tol = assert_expr_rt("10 +- x^2")?;
    check(
        matches!(&rhs_pow_tol, Expr::Tolerance { tol, .. }
            if matches!(tol.delta.as_ref(), Expr::Binary { op: BinaryOp::Pow, .. })),
        format!("expected 10 +- (x^2), got {rhs_pow_tol:?}"),
    )?;

    check(matches!(assert_expr_rt("d @ H7/g6 == 40 mm @ H7/k6")?, Expr::Binary { op: BinaryOp::Eq, .. }), "fit ==")?;
    check(matches!(assert_expr_rt("d @ H7/g6 && ok")?, Expr::Binary { op: BinaryOp::And, .. }), "fit &&")?;

    let fit_div = assert_expr_rt("d @ H7 / 2")?;
    check(
        matches!(&fit_div, Expr::Binary { op: BinaryOp::Div, lhs, .. }
            if matches!(lhs.as_ref(), Expr::Fit { .. })),
        format!("expected (d @ H7) / 2, got {fit_div:?}"),
    )?;

    assert_roundtrip("part P() {\n    let a = 40 mm @ H7\n    let b = 2\n}\n")?;

    let (bad_fit, bad_fit_errs) = parse_expr_str("40 mm @");
    check(!bad_fit_errs.is_empty(), "expected error for trailing `@`")?;
    check(bad_fit.span().start == 0 && bad_fit.span().end >= 5, format!("bad fit span: {:?}", bad_fit.span()))?;

    let neg_range = assert_expr_rt("-10..=10")?;
    check(
        matches!(&neg_range, Expr::Range { start, inclusive: true, .. }
            if matches!(start.as_ref(), Expr::Unary { op: UnaryOp::Neg, .. })),
        format!("expected -10..=10, got {neg_range:?}"),
    )?;

    let temp_range = assert_expr_rt("-40 degC..85 degC")?;
    check(
        matches!(&temp_range, Expr::Range { start, end, inclusive: false, .. }
            if matches!(start.as_ref(), Expr::Unary { op: UnaryOp::Neg, .. })
                && matches!(end.as_ref(), Expr::Quantity { .. })),
        format!("expected temp range, got {temp_range:?}"),
    )?;

    let inc_unit = assert_expr_rt("24 mm..=80 mm")?;
    check(matches!(inc_unit, Expr::Range { inclusive: true, .. }), "24 mm..=80 mm")
}

#[test]
fn unit_continuation_vs_binary_ops() -> TestResult {
    let cases = [
        ("80 mm / x", false),
        ("80 mm / s", true),
        ("80 mm / s^2", true),
        ("80 mm / r^2", false),
        ("80 mm * x", false),
        ("80 mm * x^2", false),
        ("80 kg * m^2", true),
        ("15 MPa * m^(1/2)", true),
        ("10 N * h(x)", false),
        ("10 N * t.len", false),
    ];
    for (src, expect_qty) in cases {
        let expr = assert_expr_rt(src)?;
        check(
            matches!(expr, Expr::Quantity { .. }) == expect_qty,
            format!("`{src}`: expected quantity={expect_qty}, got {expr:?}"),
        )?;
    }
    let (_, exp_errs) = parse_expr_str("10 m^(-x)");
    check(!exp_errs.is_empty(), "expected error on malformed unit exponent")
}

#[test]
fn keywords_contexts_origins_and_recovery() -> TestResult {
    let src = r#"arcl 0.1.0

package demo_pkg {
    name: "demo_pkg",
    version: "0.1.0",
    grants: [],
}

workspace demo_ws {
    name: "demo_ws",
    members: ["a", "b"],
}

use a.b.{c as d, e}
use x.y as z

enum Mode {
    Fast,
    Safe,
}

type PosLen = Length where self in 0 mm..=100 mm

trait Env {
    g: Accel,
    fn scale(v: Length) -> Length
}

layer Earth: Env {
    g = 9.81 m/s2
    fn scale(v: Length) -> Length {
        v
    }
}

layer Backup: Env {
    g = 9.81 m/s2
    fn scale(v: Length) -> Length {
        v
    }
}

port Duct {
    p: Pressure = 1 MPa,
}

pub fn compute(x: Length = 10 mm per "ISO 286-2:2010#Table-1", y: Length = 20 mm per iso_286_2_2010.clause("Table-1")) -> Length
  needs { Earth, Backup }
  requires x > 0 mm per "ISO 286-2:2010#Table-1", "x positive"
  ensures result > 0 mm given "design rule" {
    let a = provide { Earth, Backup } {
        provide { Backup } {
            x + y
        }
    }
    let single = (a,)
    let empty_semi = {
        a;
    }
    let picked = match Mode.Fast {
        .Fast => {
            a
        },
        .Safe => 1 mm,
        (1, _) => 2 mm,
        true => 3 mm,
        false => 4 mm,
        "ok" => 5 mm,
        _ => 0 mm,
    }
    let looped = for i in 0..4 where i in 0..=3 {
        i
    }
    picked
}

pub part Assembly(
    d: Length = 40 mm @ H7/k6 per "ISO 286-2:2010#Table-1",
    e: Length = 40 mm @ H7/g6 per iso_286_2_2010.clause("Table-1"),
    flag: Bool = true,
) requires d > 0 mm assumed "sanity"
  ensures e > 0 mm measured "cmm" {
    port inlet: Duct(1 MPa)
    port outlet: Duct
    solve s: Length in 1 mm..=10 mm
    let lit = 40 mm @ H7/k6 per "ISO 286-2:2010#Table-1"
    let expr_ref = 40 mm @ H7/k6 per iso_286_2_2010.clause("Table-1")
    let nested = provide { Earth, Backup } { d }
    eq s == d
    rel coaxial(inlet, outlet)
    connect inlet -> outlet
    invariant d in 1 mm..=100 mm per "ISO 286-2:2010#Table-1", "in table"
    invariant e > 0 mm per iso_286_2_2010.clause("Table-1"), "expr ref"
    if flag {
        let m = 1
    } else if d > 20 mm {
        let m = 2
    } else {
        let m = 3
    }
    for i in 0..3 where i > 0 {
        let k = i
        invariant k > 0
    }
}

pub invariant check_bound(x: Length) per "ISO 286-2:2010#Table-1" {
    x in -10 mm..=100 mm
}

pub prop check_prop(x: Length in -10 mm..=10 mm) per iso_286_2_2010.clause("Table-1") {
    x in -10 mm..=10 mm && true
}

pub spec CheckSpec per "ISO 286-2:2010#Table-1" {
    per iso_286_2_2010.clause("Table-1");
    invariant x > 0 mm per "ISO 286-2:2010#Table-1", "text ref"
    invariant y > 0 mm per iso_286_2_2010.clause("Table-1"), "expr ref"
}

test "all forms" {
    let a = 1 mm given "g"
    let b = 2 mm measured "m"
    let c = 3 mm assumed "a"
    let p = 4 mm per "ISO 286-2:2010#Table-1"
    let q = 5 mm per iso_286_2_2010.clause("Table-1")
    invariant a + b + c + p + q > 0 mm, "sum pos"
}
"#;
    assert_roundtrip(src)?;

    let out = parse(src);
    let has_else_if = out.file.items.iter().any(|it| match &it.kind {
        ItemKind::Part(p) => p.members.iter().any(|m| {
            matches!(m, PartMember::If { else_members, .. }
                if matches!(else_members.first(), Some(PartMember::If { .. })))
        }),
        _ => false,
    });
    check(has_else_if, "expected PartMember::If else-if chain")?;

    let has_contract_origin = out.file.items.iter().any(|it| match &it.kind {
        ItemKind::Fn(f) => f.contracts.iter().any(|c| {
            matches!(&c.origin, Some(o) if o.kind == OriginKind::Per
                && matches!(&o.target, OriginTarget::Text(t) if t == "ISO 286-2:2010#Table-1"))
        }),
        _ => false,
    });
    check(has_contract_origin, "expected Contract origin on fn")?;

    let fn_stmts = out.file.items.iter().find_map(|it| match &it.kind {
        ItemKind::Fn(f) => match &f.body {
            Expr::Block { stmts, .. } => Some(stmts),
            _ => None,
        },
        _ => None,
    });
    let stmts = fn_stmts.ok_or_else(|| "missing fn stmts".to_owned())?;
    check(
        stmts.iter().any(|s| matches!(s, Stmt::Let { name, value: Expr::Tuple { items, .. }, .. }
            if name == "single" && items.len() == 1)),
        "expected 1-element tuple",
    )?;
    check(
        stmts.iter().any(|s| matches!(s, Stmt::Let { name, value: Expr::Block { stmts: inner, tail: None, .. }, .. }
            if name == "empty_semi" && inner.len() == 1)),
        "expected trailing-semi block preservation",
    )?;
    check(
        stmts.iter().any(|s| matches!(s, Stmt::Let { value: Expr::Match { arms, .. }, .. }
            if arms.iter().any(|a| matches!(a.pattern, Pattern::Tuple { .. })))),
        "expected tuple pattern in match",
    )?;

    let spaced = src.replace(" -> ", "   ->   ").replace(" = ", "  =  ");
    check(parse(src).green.green_hash() == parse(&spaced).green.green_hash(), "green_hash trivia")?;
    check(
        structural_token_hash(src, &lex(src)) == structural_token_hash(&spaced, &lex(&spaced)),
        "structural_token_hash trivia",
    )?;

    let bad = "arcl 0.1.0\npart P() {\n    let x = 5 given 123\n}\n";
    let bad_out = parse(bad);
    check(
        bad_out.errors.iter().any(|e| e.message.contains("expected string literal")),
        format!("expected clear origin error, got {:?}", bad_out.errors),
    )?;
    check(bad_out.green.text() == bad, "lossless CST failed on malformed origin")
}

#[test]
fn single_element_tuple_pattern_and_block_fmt_idempotent() -> TestResult {
    let src = "arcl 0.1.0\n\npub fn f(x: Length) -> Length {\n    let t = (x,)\n    let b = {\n        x;\n    }\n    match t {\n        (v,) => v,\n    }\n}\n";
    assert_roundtrip(src)?;
    let f = format_file(&parse(src).file);
    check(f.contains("(x,)"), format!("lost tuple comma:\n{f}"))?;
    check(f.contains("(v,)"), format!("lost pattern comma:\n{f}"))?;
    check(f.contains("x;"), format!("lost trailing semi:\n{f}"))
}
