use arc_compiler::syntax::TokenKind;

use crate::lsp::complete::CompletionKind;
use crate::lsp::server::LspServer;
use crate::lsp::symbols::{OriginTag, SymbolKind};
use crate::lsp::tests::{fail_test, find_line_col};

const ALL_GRAMMAR_KEYWORDS: [&str; 46] = [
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
fn completion_includes_all_46_grammar_keywords() {
    let mut server = LspServer::new();
    let uri = "file:///kw.arcl";
    let _ = server.docs_mut().open(uri, 1, "arcl 0.1.0\n\n");
    let Ok(items) = server.complete_at(uri, 2, 1) else {
        fail_test("completion failed");
        return;
    };
    for kw in ALL_GRAMMAR_KEYWORDS {
        assert!(
            TokenKind::lookup_keyword(kw).is_some_and(TokenKind::is_keyword),
            "{kw} not a syntax keyword"
        );
        assert!(
            items
                .iter()
                .any(|item| item.kind == CompletionKind::Keyword && item.label == kw),
            "missing keyword completion `{kw}`"
        );
    }
}

#[test]
fn completion_context_handles_closed_needs_return_arrow_and_disconnect() {
    let mut server = LspServer::new();
    let src = concat!(
        "arcl 0.1.0\n",
        "pub trait Env { temp: Temp }\n",
        "pub layer LabEnv: Env { temp = 300 K }\n",
        "pub type MassKg = Mass where self > 0 kg\n",
        "pub part P(x: MassKg) needs { Env } { let y = \n",
        "pub fn f(x: MassKg) -> \n",
        "    disconnect \n",
        "}\n",
    );
    let uri = "file:///ctx.arcl";
    let _ = server.docs_mut().open(uri, 1, src);

    let Ok(after_needs) = server.complete_at(uri, 5, 47) else {
        fail_test("after_needs failed");
        return;
    };
    assert!(
        after_needs
            .iter()
            .any(|i| i.kind == CompletionKind::Keyword && i.label == "let"),
        "expected general keyword completion after closed needs block"
    );

    let Ok(after_arrow) = server.complete_at(uri, 6, 24) else {
        fail_test("after_arrow failed");
        return;
    };
    assert!(
        after_arrow.iter().any(|i| i.label == "MassKg"),
        "expected type completion after fn return arrow"
    );

    let Ok(after_disconnect) = server.complete_at(uri, 7, 16) else {
        fail_test("after_disconnect failed");
        return;
    };
    assert!(
        after_disconnect
            .iter()
            .any(|i| i.kind == CompletionKind::Keyword && i.label == "connect"),
        "disconnect should not trigger port-only completion"
    );
}

#[test]
fn symbols_and_hover_cover_all_11_decls_nested_members_and_provenance() {
    let src = r#"arcl 0.1.0
pub port FlowPort { p: Pressure = 1 MPa }
pub trait EnvTrait { temp: Temp }
pub layer SeaLevel: EnvTrait { temp = 288 K }
pub enum Mode { Idle, Active }
pub type PosLen = Length where self > 0 m
pub fn helper(d: Length = 1 m given "spec") -> Length { d }
pub part Machine(n: Count = 2 given "stages", p: Pressure = 1 MPa assumed "est") needs { EnvTrait } {
    port inlet: FlowPort(p)
    port outlet: FlowPort(p)
    solve wall: PosLen in 1 mm..10 mm
    let base: Pressure = p measured "bench"
    eq base == p
    rel coaxial(inlet, outlet)
    connect inlet -> outlet
    invariant wall > 1 mm per "ISO 286-2:2010#Table-1", "wall floor"
    if n > 1 {
        child = Machine { n: n - 1, p }
        solve inner_w: PosLen in 2 mm..8 mm
        eq inner_w == wall
        rel concentric(inlet, child.inlet)
        connect outlet -> child.inlet
        port mid: FlowPort(p)
    } else {
        fallback = Machine { n: 1, p }
    }
}
pub invariant top_inv(x: Pressure = 1 MPa per "TCVN 5575:2012#7.4.1") { x > 0 MPa }
pub prop top_prop(x: Pressure in 1 MPa..2 MPa) given "range" { x > 0 MPa }
pub spec TopSpec per "EN 1993-1-1:2005#6.3.1.2" {
    invariant x > 0 MPa assumed "draft", "draft rule"
}
test "checks machine" (k: Count = 1 measured "rig") {
    let x: Pressure = 1 MPa given "nominal"
    invariant x > 0 MPa per "ISO 286-2:2010#Table-1", "ok"
}
"#;
    let mut server = LspServer::new();
    let uri = "file:///all11.arcl";
    let open = server.docs_mut().open(uri, 1, src);
    assert_eq!(open.error_count, 0);

    let Ok(index) = server.docs().symbols(uri) else {
        fail_test("symbols missing");
        return;
    };
    let expected_kinds = [
        SymbolKind::Part,
        SymbolKind::Port,
        SymbolKind::Fn,
        SymbolKind::Type,
        SymbolKind::Enum,
        SymbolKind::Trait,
        SymbolKind::Layer,
        SymbolKind::Invariant,
        SymbolKind::Prop,
        SymbolKind::Spec,
        SymbolKind::Test,
    ];
    for kind in expected_kinds {
        assert!(
            index.top_level().iter().any(|e| e.kind == kind),
            "missing top-level kind {kind:?}"
        );
    }

    let Some(machine) = index.top_level().iter().find(|e| e.name == "Machine") else {
        fail_test("Machine symbol missing");
        return;
    };
    for tag in [
        OriginTag::Given,
        OriginTag::Measured,
        OriginTag::Assumed,
        OriginTag::Per,
    ] {
        assert!(
            machine.provenance.iter().any(|p| p.kind == tag),
            "missing provenance {tag:?} on Machine"
        );
    }
    for expected_child in [
        "inlet",
        "outlet",
        "wall",
        "base",
        "eq base == p",
        "rel coaxial(inlet, outlet)",
        "inlet -> outlet",
        "child",
        "inner_w",
        "eq inner_w == wall",
        "rel concentric(inlet, child.inlet)",
        "outlet -> child.inlet",
        "mid",
        "fallback",
    ] {
        let child = machine.children.iter().find(|c| c.name == expected_child);
        assert!(child.is_some(), "missing child `{expected_child}`");
        if let Some(c) = child {
            assert!(c.span.end > c.span.start, "empty span for `{expected_child}`");
        }
    }

    if let Some(t) = index.top_level().iter().find(|e| e.kind == SymbolKind::Test) {
        assert!(t.provenance.iter().any(|p| p.kind == OriginTag::Measured));
        assert!(t.provenance.iter().any(|p| p.kind == OriginTag::Given));
        assert!(t.provenance.iter().any(|p| p.kind == OriginTag::Per));
    } else {
        fail_test("test decl missing");
    }

    let Some((line, col)) = find_line_col(src, "checks machine") else {
        fail_test("test name not found");
        return;
    };
    let hover = server.hover_at(uri, line, col);
    assert!(matches!(hover, Ok(Some(info)) if info.kind == SymbolKind::Test));
}

#[test]
fn indexes_unit_docs_new_members_and_multi_citation_provenance() {
    let src = r#"arcl 0.1.0
/// Pressure alias for pneumatic manifolds.
pub unit bar = 100 kPa
pub trait Scaleable {
    type Output
    fn scale(x: Length) -> Length { x }
}
pub layer DefaultScale: Scaleable {
    fn scale(x: Length) -> Length { x }
}
/// Main housing assembly.
pub part Housing(d: Length = 20 mm per ["ISO 286-2:2010#Table-1", "TCVN 5575:2012#7.4.1"]) {
    let r = r"raw note"
    let asym = 20 mm (+0.1/-0.2)
    let cast_v = asym as mm
    let anch = cast_v#top
    solve wall: Length in 1 mm..10 mm guess 4 mm
    eq wall == anch within 0.1 mm
    minimize wall where wall > 1 mm
    maximize anch where anch > 0 mm
    port a: Duct(1 bar, 1 kg/s, 300 K)
    port b: Duct(1 bar, 1 kg/s, 300 K)
    connect a#top -> [b#in1, b#in2]
    @bom(kind: "fastener")
    join a, b on wall { preload = 5 N }
    case nominal {
        invariant r != "" && d > 0 mm
    }
    sweep k in 1..3 step 1 {
        invariant forall i in 0..k { i >= 0 }
    }
}
"#;
    let mut server = LspServer::new();
    let uri = "file:///new010.arcl";
    let open = server.docs_mut().open(uri, 1, src);
    assert_eq!(open.error_count, 0);

    let Ok(index) = server.docs().symbols(uri) else {
        fail_test("symbols missing");
        return;
    };
    let Some(unit_sym) = index.top_level().iter().find(|e| e.name == "bar") else {
        fail_test("unit symbol missing");
        return;
    };
    assert_eq!(unit_sym.kind, SymbolKind::Unit);
    assert_eq!(unit_sym.docs, vec!["Pressure alias for pneumatic manifolds."]);

    let Some(housing) = index.top_level().iter().find(|e| e.name == "Housing") else {
        fail_test("Housing missing");
        return;
    };
    assert_eq!(housing.docs, vec!["Main housing assembly."]);
    assert!(
        housing
            .provenance
            .iter()
            .any(|p| p.kind == OriginTag::Per && p.target.contains("TCVN 5575:2012#7.4.1"))
    );
    for child_name in [
        "wall",
        "a#top -> [b#in1, b#in2]",
        "join a, b on wall",
        "nominal",
        "k",
        "minimize wall where wall > 1 mm",
        "maximize anch where anch > 0 mm",
    ] {
        assert!(
            housing.children.iter().any(|c| c.name == child_name),
            "missing Housing child `{child_name}`"
        );
    }

    let Some((line, col)) = find_line_col(src, "pub unit bar") else {
        fail_test("unit line not found");
        return;
    };
    let bar_hover = server.hover_at(uri, line, col.saturating_add(9));
    assert!(matches!(
        bar_hover,
        Ok(Some(info))
            if info.kind == SymbolKind::Unit
                && info.markdown.contains("Pressure alias for pneumatic manifolds.")
    ));
}

#[test]
fn indexes_module_docs_grouped_join_placed_and_factored_unit() {
    let src = r#"//! Cryogenic manifold assembly.
//! Second module doc line.
arcl 0.1.0
pub part Manifold() {
    let a = [1, 2] mm per "ISO 286-2:2010#Table-1"
    let h = 10 mm
    let p = mk(a) on h {
        force = {
            let pf = 5 N measured "bench"
            pf
        }
    }
    join on h {
        a {
            preload = {
                let jp = 4 N given "spec"
                jp
            }
        }
    }
    invariant p != a, "ok"
}
"#;
    let mut server = LspServer::new();
    let uri = "file:///ergo.arcl";
    let open = server.docs_mut().open(uri, 1, src);
    assert_eq!(open.error_count, 0);

    let Ok(index) = server.docs().symbols(uri) else {
        fail_test("symbols missing");
        return;
    };
    assert_eq!(
        index.module_docs,
        vec![
            "Cryogenic manifold assembly.".to_owned(),
            "Second module doc line.".to_owned(),
        ]
    );
    let Some(manifold) = index.top_level().iter().find(|e| e.name == "Manifold") else {
        fail_test("Manifold missing");
        return;
    };
    assert!(
        manifold
            .children
            .iter()
            .any(|c| c.name == "join on h { a }"),
        "missing grouped join child: {:?}",
        manifold.children.iter().map(|c| &c.name).collect::<Vec<_>>()
    );
    for tag in [OriginTag::Per, OriginTag::Measured, OriginTag::Given] {
        assert!(
            manifold.provenance.iter().any(|p| p.kind == tag),
            "missing provenance {tag:?}"
        );
    }
}
