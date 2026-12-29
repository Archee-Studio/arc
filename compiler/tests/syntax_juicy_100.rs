use std::collections::HashSet;

use arc_compiler::syntax::{
    Expr, ItemKind, JoinKind, OriginKind, OriginTarget, PartMember, Pattern, Stmt,
    StringSegment, TokenKind, TraitField, TypeExpr, Visibility, format_expr, format_file, lex,
    parse, parse_expr_str, parse_interpolated_segments, structural_token_hash,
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
    check(
        r1.green.green_hash() == r2.green.green_hash(),
        "green_hash mismatch across reformat".to_owned(),
    )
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
fn the_words_of_the_language_lex() -> TestResult {
    let words = [
        "use", "pub", "part", "fn", "type", "enum", "trait", "layer", "let", "join", "require",
        "needs", "provide", "test", "if", "else", "match", "for", "in", "self", "per", "true",
        "false", "port",
    ];
    let mut tags = HashSet::new();
    for word in words {
        let kind = TokenKind::lookup_keyword(word).ok_or_else(|| format!("lookup `{word}`"))?;
        check(kind.is_keyword(), format!("`{word}` is_keyword"))?;
        check(!kind.describe().is_empty(), format!("`{word}` describe"))?;
        check(tags.insert(kind.as_u16()), format!("dup tag `{word}`"))?;
    }

    let raw_src = r##"r"C:\cad\part.step" #mating_face 1_000_000 0.000_195 0xFF_00"##;
    let kinds: Vec<TokenKind> = lex(raw_src)
        .into_iter()
        .map(|t| t.kind)
        .filter(|k| !k.is_trivia() && *k != TokenKind::Eof)
        .collect();
    check(
        kinds
            == vec![
                TokenKind::RawString,
                TokenKind::Hash,
                TokenKind::Ident,
                TokenKind::Int,
                TokenKind::Float,
                TokenKind::Int,
            ],
        format!("unexpected kinds: {kinds:?}"),
    )?;

    let doc_src = "/// Primary bearing doc\n/// Second line\n";
    let doc_toks: Vec<TokenKind> = lex(doc_src).into_iter().map(|t| t.kind).collect();
    check(
        doc_toks.iter().filter(|k| **k == TokenKind::DocComment).count() == 2,
        format!("expected 2 DocComment tokens, got {doc_toks:?}"),
    )?;
    check(TokenKind::DocComment.is_trivia(), "DocComment must be trivia")?;

    let segs = parse_interpolated_segments("stage $i: $p_out (${dp + 1}) $$ok");
    check(
        segs == vec![
            StringSegment::Literal("stage ".to_owned()),
            StringSegment::Var("i".to_owned()),
            StringSegment::Literal(": ".to_owned()),
            StringSegment::Var("p_out".to_owned()),
            StringSegment::Literal(" (".to_owned()),
            StringSegment::Expr("dp + 1".to_owned()),
            StringSegment::Literal(") $ok".to_owned()),
        ],
        format!("unexpected interpolation segments: {segs:?}"),
    )?;

    let bare_units = [
        "10 m/s2", "10 m2", "10 mm2", "10 cm2", "10 m3", "10 mm3", "10 cm3", "10 m4", "10 mm4",
        "10 Nm", "10 dK", "10 dC", "10 dF", "10 bar", "10 atm", "10 psi", "10 rpm", "10 rev",
        "10 deg", "10 sr", "10 L", "10 ft", "10 lbm", "10 lbf",
    ];
    for src in bare_units {
        let e = assert_expr_rt(src)?;
        check(matches!(e, Expr::Quantity { .. }), format!("expected Quantity for `{src}`"))?;
    }
    Ok(())
}

#[test]
fn doc_comments_preserve_green_hash_and_attach_to_items() -> TestResult {
    let bare = "pub type bar = 1e5 Pa\n";
    let docd = "/// Metric pressure bar\n/// Exact SI conversion\npub type bar = 1e5 Pa\n";
    let out_b = parse(bare);
    let out_d = parse(docd);
    check(out_b.is_ok() && out_d.is_ok(), "clean parse")?;
    check(out_d.green.text() == docd, "lossless doc CST")?;
    check(
        out_b.green.green_hash() == out_d.green.green_hash(),
        "doc comments must not perturb green_hash".to_owned(),
    )?;
    check(
        structural_token_hash(bare, &lex(bare)) == structural_token_hash(docd, &lex(docd)),
        "doc comments must not perturb structural_token_hash".to_owned(),
    )?;
    let Some(item) = out_d.file.items.first() else {
        return Err("missing item".to_owned());
    };
    check(
        item.docs == vec!["Metric pressure bar", "Exact SI conversion"],
        format!("unexpected docs: {:?}", item.docs),
    )?;
    let formatted = format_file(&out_d.file);
    check(formatted == docd, format!("doc format mismatch:\n{formatted}"))?;
    assert_roundtrip(docd)
}

#[test]
fn option_b_newline_lists_and_zero_trailing_commas() -> TestResult {
    let src = r#"use std.mech.{
    Impeller
    ShaftSeal
}

enum Regime {
    Laminar
    Transitional
    Turbulent
}

port Manifold {
    pressure: Pressure = 10 bar
    temp: Temp = 90 K
}

pub part Node(
    a: Length = 10 mm
    b: Length = 20 mm
) needs {
    CryoLOX
    SlmInconel718
} {
    let xs = [
        1
        2
        3
    ]
    let s = Inducer {
        tip_dia: 124 mm
        ..baseline
    }
    let m = match re {
        ..2300 => .Laminar
        2300..=4000 => .Transitional
        _ if re > 4000 => .Turbulent
        _ => .Laminar
    }
    port p1: Manifold(
        10 bar
        90 K
    )
    let y = combine(
        a
        b
    )
}
"#;
    assert_roundtrip(src)?;
    let formatted = format_file(&parse(src).file);
    for forbidden in [",\n", ", \n"] {
        check(
            !formatted.contains(forbidden),
            format!("unexpected trailing comma in formatted output:\n{formatted}"),
        )?;
    }
    check(formatted.contains("..2300 => .Laminar"), "missing open range arm")?;
    check(formatted.contains("2300..=4000 => .Transitional"), "missing inclusive range arm")?;
    check(formatted.contains("_ if re > 4000 => .Turbulent"), "missing guarded match arm")
}

#[test]
fn declarations_visibility_generics_manifests_and_attrs() -> TestResult {
    let src = r#"package demo_pkg {
    name: "demo_pkg"
    version: "0.1.0"
    standards {
        TCVN 5575 = "2012"
        "ISO 286-2" = "2010"
    }
    views {
        iso_sheet {
            format: "svg"
            scale: "1:2"
        }
    }
}

pub use pkg.iso.H7
pub(pkg) use pkg.internal.Helper

/// Pressure alias
pub type bar = 1e5 Pa
pub(pkg) type mil = 25.4 um

@deprecated("use clamp_v2", replace: clamp_v2)
@note("generic clamp helper")
pub fn clamp<Q, S: Standard>(val: Q, lo: Q, hi: Q) -> Q {
    val
}

pub type Bounded<T> = T require self > 0

pub trait Material<S: Standard> {
    type Grade: Certified
    density: Density
    fn allow_stress(temp: Temp) -> Pressure {
        100 MPa
    }
}

pub part Stack<T, S: Standard>(n: Count) {
    if n > 0 {
        let sub = Stack { n: n - 1 }
    }
}

test "holds" (n: Count in 1..5) {
    require n >= 1, "in range"
}
"#;
    assert_roundtrip(src)?;
    let out = parse(src);
    let pkg = out.file.items.iter().find_map(|i| match &i.kind {
        ItemKind::Package(m) => Some(m),
        _ => None,
    });
    let pkg = pkg.ok_or_else(|| "missing package".to_owned())?;
    check(pkg.standards.len() == 2, "expected 2 standard pins")?;
    check(pkg.views.len() == 1, "expected 1 view recipe")?;

    let has_pub_use = out.file.items.iter().any(|i| {
        matches!(&i.kind, ItemKind::Use(u) if u.visibility == Visibility::Pub) && i.is_pub()
    });
    let has_pkg_use = out.file.items.iter().any(|i| {
        matches!(&i.kind, ItemKind::Use(u) if u.visibility == Visibility::Pkg) && !i.is_pub()
    });
    check(has_pub_use && has_pkg_use, "expected pub use and pub(pkg) use")?;

    let has_unit = out
        .file
        .items
        .iter()
        .any(|i| matches!(&i.kind, ItemKind::Type(t) if t.name == "bar" && matches!(t.ty, TypeExpr::Measure { .. })));
    check(has_unit, "expected pub type bar as a measure")?;

    let has_fn = out.file.items.iter().any(|i| match &i.kind {
        ItemKind::Fn(f) => f.type_params.len() == 2 && i.attrs.len() == 2,
        _ => false,
    });
    check(has_fn, "expected generic fn with attrs")?;

    let has_trait = out.file.items.iter().any(|i| match &i.kind {
        ItemKind::Trait(t) => {
            t.type_params.len() == 1
                && t.fields.iter().any(|f| matches!(f, TraitField::AssocType { .. }))
                && t.fields
                    .iter()
                    .any(|f| matches!(f, TraitField::Method { default_body: Some(_), .. }))
        }
        _ => false,
    });
    check(has_trait, "expected trait with assoc type and default method")?;

    let has_params = out
        .file
        .items
        .iter()
        .any(|i| matches!(&i.kind, ItemKind::Test(t) if t.params.len() == 1));
    check(has_params, "expected a test with an input")
}

#[test]
fn part_members_equations_join_and_layers() -> TestResult {
    let src = r#"pub part Turbopump(p_discharge: Pressure = 28 MPa) {
    @budget(splits: 4096, timeout: 2 s)
    mach: Ratio in 1.0..5.0
    require f(mach) == 0
    let witness = mach > 0
    let (a, b) = pair
    let { voltage, current } = rail_28v
    join header, b1, b2, b3
    join mcu.spi[0..4], imu.spi[0..4]
    join flange, spacer, nozzle
    join valve on header, manifold {
        preload = 18 kN
        gasket = "spiral_wound"
    }
    join sensor in housing, bracket {
        offset: 2 mm
    }
    join a#bottom on b#top {
        flush = true
    }
    let layered = provide { CryoLOX + SlmInconel718 + IsoDrawing } {
        p_discharge
    }
}
"#;
    assert_roundtrip(src)?;
    let out = parse(src);
    let Some(ItemKind::Part(part)) = out.file.items.first().map(|i| &i.kind) else {
        return Err("missing part".to_owned());
    };
    check(
        part.members.iter().any(|m| {
            matches!(m, PartMember::Attributed { member, .. }
                if matches!(member.as_ref(), PartMember::Unknown { domain: Some(_), .. }))
        }),
        "expected @budget unknown with a range",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Require { .. })),
        "expected the equation",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Let { pattern: Some(Pattern::Tuple { .. }), .. })),
        "expected tuple destructuring let",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Let { pattern: Some(Pattern::Record { .. }), .. })),
        "expected record destructuring let",
    )?;
    let join_kinds: Vec<JoinKind> = part
        .members
        .iter()
        .filter_map(|m| match m {
            PartMember::Join { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect();
    check(
        join_kinds == vec![JoinKind::Chain, JoinKind::Chain, JoinKind::Chain, JoinKind::On, JoinKind::In, JoinKind::On],
        format!("unexpected join kinds: {join_kinds:?}"),
    )
}

#[test]
fn exprs_tolerances_anchors_quantifiers_and_provenance() -> TestResult {
    let asym = assert_expr_rt("40 mm (+0.025 / -0.000 mm)")?;
    check(matches!(asym, Expr::AsymTolerance { .. }), "expected AsymTolerance")?;
    check(
        format_expr(&asym) == "40 mm (+0.025 / -0.000 mm)",
        format!("asym fmt: {}", format_expr(&asym)),
    )?;

    let anchor = assert_expr_rt("housing#mating_face")?;
    check(matches!(anchor, Expr::Anchor { .. }), "expected Anchor")?;

    let raw = assert_expr_rt(r#"r"C:\path\to\file.step""#)?;
    check(matches!(raw, Expr::RawStr { .. }), "expected RawStr")?;

    let fa = assert_expr_rt("all(for b in bolts { b.preload >= 18 kN })")?;
    check(
        matches!(fa, Expr::Call { .. }),
        "expected all",
    )?;
    let ex = assert_expr_rt("any(for p in paths { p.ok })")?;
    check(
        matches!(ex, Expr::Call { .. }),
        "expected any",
    )?;

    let for_rec = assert_expr_rt("for { voltage, current } in rails { voltage * current }")?;
    check(
        matches!(for_rec, Expr::For { pattern: Some(Pattern::Record { .. }), .. }),
        "expected record destructuring in for",
    )?;

    let prov_src = r#"pub part ProvTest() {
    let a = 10 mm per ["NASA-STD-5012B:2019#4.2", "ASME BPVC VIII-1:2023#UG-27"]
    let b = 20 mm per "ISO 286-2:2010#Table-1" @ blake3("deadbeef")
    let c = 30 mm per measured("CMM batch", n: 12, sigma: 0.008 mm)
    let d = 40 mm per assumed("prelim", until: "CDR", owner: "propulsion")
    let p = 1_000_000 Pa
    let mu = 0.000_195 Pa * s
    let flags = 0xFF_00
    require a + b + c + d > 0 mm
    let ok = p > 0 Pa
}

test "stmt parity" {
    let (x, y) = pair
    require x == y
}
"#;
    assert_roundtrip(prov_src)?;
    let out = parse(prov_src);
    let Some(ItemKind::Part(part)) = out.file.items.first().map(|i| &i.kind) else {
        return Err("missing ProvTest".to_owned());
    };
    let check_origin = |name: &str, pred: fn(&arc_compiler::syntax::Origin) -> bool| -> TestResult {
        let found = part.members.iter().any(|m| match m {
            PartMember::Let {
                name: n,
                origin: Some(o),
                ..
            } => n == name && pred(o),
            _ => false,
        });
        check(found, format!("origin check failed for `{name}`"))
    };
    check_origin("a", |o| {
        o.kind == OriginKind::Per && matches!(&o.target, OriginTarget::MultiText(v) if v.len() == 2)
    })?;
    check_origin("b", |o| o.kind == OriginKind::Per && o.digest.is_some())?;
    check_origin("c", |o| o.kind == OriginKind::Measured && o.meta.len() == 2)?;
    check_origin("d", |o| o.kind == OriginKind::Assumed && o.meta.len() == 2)?;

    let Some(ItemKind::Test(t)) = out.file.items.get(1).map(|i| &i.kind) else {
        return Err("missing stmt parity test".to_owned());
    };
    check(
        t.body.iter().any(|s| matches!(s, Stmt::Let { pattern: Some(_), .. })),
        "expected a tuple let",
    )?;
    check(
        t.body.iter().any(|s| matches!(s, Stmt::Require { .. })),
        "expected a rule",
    )
}

#[test]
fn each_old_word_names_its_new_form() -> TestResult {
    let old = [
        ("arcl 0.1.0\npart A() {}", "the `arcl` line is gone; `edition` in `package.arcl` says it"),
        ("use a.b as c", "`as` is gone"),
        ("unit bar = 100 kPa", "`type X = v`"),
        ("fn f(x: Int) -> Int requires x > 0 { x }", "`requires` is now `require`"),
        ("fn f(x: Int) -> Int ensures result > 0 { x }", "name `result`"),
        ("part A() { invariant 1 > 0 }", "`invariant` is now `require`"),
        ("spec A { }", "`part X() { require ... }`"),
        ("prop a(x: Int in 1..2) { x > 0 }", "`test \"x\" (a: T in r) { ... }`"),
        ("part A() { solve x: Length in 1 mm..2 mm }", "`x: T in r`"),
        ("part A() { eq a == b }", "`require a == b`"),
        ("part A() { rel a > b }", "`rel` is now `require`"),
        ("part A() { connect a -> b }", "`join a, b`"),
        ("type W = Length where self > 1 mm", "`require` after a type"),
        ("part A(x: Length = 1 mm given \"s\") {}", "`per given(\"s\")`"),
        ("part A(x: Length = 1 mm assumed \"s\") {}", "`per assumed(\"s\")`"),
        ("part A() { proof let a = 1 }", "`proof let` is now `let`"),
        ("part A() { minimize a }", "`minimize` is gone"),
        ("part A() { case B { } }", "`case` is gone"),
        ("part A() { let a = forall x in xs { x > 1 } }", "`all(for x in xs { e })`"),
    ];
    for (src, wanted) in old {
        let out = parse(src);
        let first = out.errors.first().ok_or_else(|| format!("`{src}` is accepted"))?;
        check(
            first.message.contains(wanted),
            format!("`{src}` says `{}`", first.message),
        )?;
    }
    let kept = "part spec(given: Length, unit: Int) {\n    invariant = 3\n    where = given\n}\n";
    check(parse(kept).is_ok(), format!("{:?}", parse(kept).errors))
}
