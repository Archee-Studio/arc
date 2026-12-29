use std::collections::HashSet;

use arc_compiler::syntax::{
    Expr, ItemKind, JoinKind, OriginKind, OriginTarget, PartMember, Pattern, QuantifierKind, Stmt,
    StringSegment, TokenKind, TraitField, Visibility, format_expr, format_file, lex,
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
fn all_46_keywords_and_new_tokens_lex() -> TestResult {
    let added = [
        ("unit", TokenKind::Unit),
        ("forall", TokenKind::Forall),
        ("exists", TokenKind::Exists),
        ("case", TokenKind::Case),
        ("minimize", TokenKind::Minimize),
        ("maximize", TokenKind::Maximize),
        ("join", TokenKind::Join),
    ];
    let mut tags = HashSet::new();
    for (kw, kind) in added {
        check(TokenKind::lookup_keyword(kw) == Some(kind), format!("lookup `{kw}`"))?;
        check(kind.is_keyword(), format!("`{kw}` is_keyword"))?;
        check(!kind.describe().is_empty(), format!("`{kw}` describe"))?;
        check(tags.insert(kind.as_u16()), format!("dup tag `{kw}`"))?;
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
    let bare = "arcl 0.1.0\n\npub unit bar = 1e5 Pa\n";
    let docd = "arcl 0.1.0\n\n/// Metric pressure bar\n/// Exact SI conversion\npub unit bar = 1e5 Pa\n";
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
    let src = r#"arcl 0.1.0

use std.mech.{
    Impeller
    ShaftSeal as Seal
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
    let src = r#"arcl 0.1.0

package demo_pkg {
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
pub unit bar = 1e5 Pa
pub(pkg) unit mil = 25.4 um

@deprecated("use clamp_v2", replace: clamp_v2)
@note("generic clamp helper")
pub fn clamp<Q, S: Standard>(val: Q, lo: Q, hi: Q) -> Q decreases n {
    val
}

pub type Bounded<T> = T where self > 0

pub trait Material<S: Standard> {
    type Grade: Certified
    density: Density
    fn allow_stress(temp: Temp) -> Pressure {
        100 MPa
    }
}

pub part Stack<T, S: Standard>(n: Count) decreases n {
    if n > 0 {
        let sub = Stack { n: n - 1 }
    }
}

test "overload failure" expect_fail {
    invariant 1 == 2, "expected failure"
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
        .any(|i| matches!(&i.kind, ItemKind::Unit(u) if u.name == "bar"));
    check(has_unit, "expected pub unit bar")?;

    let has_fn = out.file.items.iter().any(|i| match &i.kind {
        ItemKind::Fn(f) => f.type_params.len() == 2 && f.decreases.is_some() && i.attrs.len() == 2,
        _ => false,
    });
    check(has_fn, "expected generic fn with attrs and decreases")?;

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

    let has_expect_fail = out
        .file
        .items
        .iter()
        .any(|i| matches!(&i.kind, ItemKind::Test(t) if t.expect_fail));
    check(has_expect_fail, "expected expect_fail test")
}

#[test]
fn part_members_equations_join_and_layers() -> TestResult {
    let src = r#"arcl 0.1.0

pub part Turbopump(p_discharge: Pressure = 28 MPa) {
    @budget(splits: 4096, timeout: 2 s)
    solve mach: Ratio in 1.0..5.0 guess 2.2
    eq f(mach) == 0 within 1e-9 Pa
    minimize total_mass where sf >= 1.5
    maximize efficiency where cavitation_ok
    proof let witness = mach > 0
    let (a, b) = pair
    let { voltage, current } = rail_28v
    connect header -> [b1, b2, b3]
    connect mcu.spi[0..4] -> imu.spi[0..4]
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
    case MaxQ {
        let q = 42 kPa
        invariant q < 50 kPa
    }
    sweep wall_t in 2 mm..8 mm step 0.5 mm {
        invariant wall_t >= 2 mm
    }
    let layered = provide { CryoLOX + SlmInconel718 + IsoDrawing } {
        p_discharge as bar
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
                if matches!(member.as_ref(), PartMember::Solve { guess: Some(_), .. }))
        }),
        "expected @budget solve with guess",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Eq { within: Some(_), .. })),
        "expected eq with within",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Minimize { condition: Some(_), .. })),
        "expected minimize",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Maximize { condition: Some(_), .. })),
        "expected maximize",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Let { is_proof: true, .. })),
        "expected proof let",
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
        join_kinds == vec![JoinKind::Chain, JoinKind::On, JoinKind::In, JoinKind::On],
        format!("unexpected join kinds: {join_kinds:?}"),
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Case { name, .. } if name == "MaxQ")),
        "expected case MaxQ",
    )?;
    check(
        part.members
            .iter()
            .any(|m| matches!(m, PartMember::Sweep { var, step: Some(_), .. } if var == "wall_t")),
        "expected sweep wall_t",
    )?;
    let has_multi_connect = part.members.iter().any(|m| {
        matches!(m, PartMember::Connect { targets, .. } if targets.len() == 3)
    });
    let has_slice_connect = part.members.iter().any(|m| {
        matches!(m, PartMember::Connect { from, targets, .. }
            if from.index.is_some() && targets.first().is_some_and(|t| t.index.is_some()))
    });
    check(has_multi_connect && has_slice_connect, "expected multi and slice connect")
}

#[test]
fn exprs_tolerances_anchors_quantifiers_and_provenance() -> TestResult {
    let asym = assert_expr_rt("40 mm (+0.025 / -0.000 mm)")?;
    check(matches!(asym, Expr::AsymTolerance { .. }), "expected AsymTolerance")?;
    check(
        format_expr(&asym) == "40 mm (+0.025 / -0.000 mm)",
        format!("asym fmt: {}", format_expr(&asym)),
    )?;

    let cast = assert_expr_rt("p_discharge as bar")?;
    check(matches!(cast, Expr::Cast { .. }), "expected Cast")?;

    let anchor = assert_expr_rt("housing#mating_face")?;
    check(matches!(anchor, Expr::Anchor { .. }), "expected Anchor")?;

    let raw = assert_expr_rt(r#"r"C:\path\to\file.step""#)?;
    check(matches!(raw, Expr::RawStr { .. }), "expected RawStr")?;

    let fa = assert_expr_rt("forall b in bolts { b.preload >= 18 kN }")?;
    check(
        matches!(fa, Expr::Quantifier { kind: QuantifierKind::Forall, .. }),
        "expected forall",
    )?;
    let ex = assert_expr_rt("exists p in paths { p.ok }")?;
    check(
        matches!(ex, Expr::Quantifier { kind: QuantifierKind::Exists, .. }),
        "expected exists",
    )?;

    let for_rec = assert_expr_rt("for { voltage, current } in rails { voltage * current }")?;
    check(
        matches!(for_rec, Expr::For { pattern: Some(Pattern::Record { .. }), .. }),
        "expected record destructuring in for",
    )?;

    let prov_src = r#"arcl 0.1.0

pub part ProvTest() {
    let a = 10 mm per ["NASA-STD-5012B:2019#4.2", "ASME BPVC VIII-1:2023#UG-27"]
    let b = 20 mm per "ISO 286-2:2010#Table-1" @ blake3("deadbeef")
    let c = 30 mm measured "CMM batch" (n: 12, sigma: 0.008 mm)
    let d = 40 mm assumed "prelim" (until: "CDR", owner: "propulsion")
    let p = 1_000_000 Pa
    let mu = 0.000_195 Pa * s
    let flags = 0xFF_00
    invariant a + b + c + d > 0 mm
    proof let ok = p > 0 Pa
}

test "stmt parity" {
    let (x, y) = pair
    solve z: Ratio in 0..1 guess 0.5
    eq z == 0.5 within 1e-6
    connect bus[0..2] -> [dev0, dev1]
    invariant x == y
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
        t.body.iter().any(|s| matches!(s, Stmt::Solve { guess: Some(_), .. })),
        "expected Stmt::Solve with guess",
    )?;
    check(
        t.body.iter().any(|s| matches!(s, Stmt::Eq { within: Some(_), .. })),
        "expected Stmt::Eq with within",
    )?;
    check(
        t.body
            .iter()
            .any(|s| matches!(s, Stmt::Connect { from, targets, .. } if from.index.is_some() && targets.len() == 2)),
        "expected Stmt::Connect indexed + multi-branch",
    )
}
