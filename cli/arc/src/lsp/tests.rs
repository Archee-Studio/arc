use crate::lsp::doc::DocStore;
use crate::lsp::error::LspError;
use crate::lsp::server::LspServer;
use crate::lsp::symbols::{OriginTag, SymbolKind};
use crate::lsp::text::LineIndex;

pub(crate) const TURBOPUMP_SRC: &str = r#"arcl 0.1.0

pub type PumpWall = Length where self >= 2 mm

pub enum SealType {
    Labyrinth,
    CarbonFace,
}

pub part Inducer(
    flow: MassFlow = 42 kg/s given "engine cycle deck",
    p_in: Pressure = 0.45 MPa per "NASA-STD-5012B:2019#4.2",
) needs { FluidEnv, Shop } {
    port suction: Duct(p_in, flow, 90.19 K)
    port discharge: Duct(2.1 MPa, flow, 90.6 K)
    port drive: Rotational(32000 rpm, 120 N*m/rad)
    invariant flow > 0 kg/s, "positive flow"
}

pub part ShaftSealAssembly(
    delta_p: Pressure = 14 MPa assumed "purge barrier differential",
) needs { FluidEnv } {
    port shaft_port: Rotational(32000 rpm, 10 N*m/rad)
    let gap: Length = 0.25 mm per "ISO 286-2:2010#Table-1"
    invariant delta_p > 0 MPa && gap > 0 mm, "seal margin"
}

pub part MainImpeller() { let wall: PumpWall = 6 mm }
pub part Volute() { let wall: PumpWall = 8 mm }
pub part Diffuser() { let wall: PumpWall = 5 mm }
pub part Bearing() { let wall: PumpWall = 4 mm }
pub part Housing() { let wall: PumpWall = 10 mm }

pub prop burst_margin_holds(p: Pressure in 1 MPa..30 MPa) per "NASA-STD-5012B:2019#5.1" {
    p > 0 MPa
}

pub spec LoxTurbopumpSpec per "NASA-STD-5012B:2019#4.2" {
    invariant flow > 0 kg/s, "flow floor"
}

test "nominal flow" {
    invariant 42 kg/s > 0 kg/s, "ok"
}
"#;
pub(crate) const FLIGHT_PCB_SRC: &str = r#"arcl 0.1.0

pub part BuckRegulator28To5(
    v_in: Voltage = 28 V given "flight bus spec",
) {
    port bus_in: Rail(v_in)
    port rail_5v: Rail(5 V)
    let clr: Length = 0.65 mm per "IPC-2221B:2012#Table-6-1"
    invariant v_in > 0 V && clr >= 0.1 mm, "clearance"
}
"#;

pub(crate) const TURBOPUMP_URI: &str = "file:///turbopump.arcl";
pub(crate) const FLIGHT_PCB_URI: &str = "file:///flight_pcb.arcl";

pub(crate) fn find_line_col(src: &str, needle: &str) -> Option<(u32, u32)> {
    let byte_off = src.find(needle)?;
    let offset = u32::try_from(byte_off).ok()?;
    let pos = LineIndex::build(src).position_at(offset);
    Some((pos.line, pos.col))
}

pub(crate) fn fail_test(msg: &str) {
    let failed = Some(msg);
    assert_eq!(failed, None);
}

#[test]
fn turbopump_and_pcb_parse_clean_and_early_cutoff_on_trivia() {
    let mut store = DocStore::new();
    let u1 = store.open(TURBOPUMP_URI, 1, TURBOPUMP_SRC);
    assert!(u1.semantic_changed);
    assert_eq!(u1.error_count, 0);
    assert!(u1.symbol_count >= 10);

    let spaced_and_commented = format!(
        "  \n// header note\n{}",
        TURBOPUMP_SRC.replace("pub part Inducer(", "pub   part   Inducer(\n  ")
    );
    let u2 = store.change(TURBOPUMP_URI, 2, spaced_and_commented);
    assert!(u2.is_ok());
    if let Ok(update) = u2 {
        assert!(!update.semantic_changed);
        assert_eq!(update.green_hash, u1.green_hash);
        assert_eq!(update.prev_green_hash, Some(u1.green_hash));
        assert_eq!(update.content_blake3, u1.content_blake3);
        assert_eq!(update.error_count, 0);
    }

    let semantic_edit = TURBOPUMP_SRC.replace("42 kg/s", "46 kg/s");
    let u3 = store.change(TURBOPUMP_URI, 3, semantic_edit);
    assert!(u3.is_ok());
    if let Ok(update) = u3 {
        assert!(update.semantic_changed);
        assert_ne!(update.green_hash, u1.green_hash);
        assert_ne!(update.content_blake3, u1.content_blake3);
    }

    let stale = store.change(TURBOPUMP_URI, 2, TURBOPUMP_SRC);
    assert!(matches!(stale, Err(LspError::StaleVersion { .. })));

    let pcb_open = store.open(FLIGHT_PCB_URI, 1, FLIGHT_PCB_SRC);
    assert_eq!(pcb_open.error_count, 0);
    let pcb_trivia = format!(
        "{}\n// flight bus review\n",
        FLIGHT_PCB_SRC.replace("28 V given", "28 V   given")
    );
    let pcb_change = store.change(FLIGHT_PCB_URI, 2, pcb_trivia);
    assert!(pcb_change.is_ok());
    if let Ok(update) = pcb_change {
        assert!(!update.semantic_changed);
    }
}

#[test]
fn string_with_double_slash_is_not_treated_as_comment() {
    let mut store = DocStore::new();
    let a = "pub part Inducer(flow: MassFlow = 42 kg/s given \"cycle deck // rev 4\") { invariant flow > 0 kg/s }";
    let b = "pub part Inducer(flow: MassFlow = 42 kg/s given \"cycle deck // rev 5\") { invariant flow > 0 kg/s }";
    let u1 = store.open("file:///inducer.arcl", 1, a);
    let u2 = store.change("file:///inducer.arcl", 2, b);
    assert!(u2.is_ok());
    if let Ok(update) = u2 {
        assert!(update.semantic_changed);
        assert_ne!(update.green_hash, u1.green_hash);
        assert_ne!(update.content_blake3, u1.content_blake3);
    }
}

#[test]
fn live_diagnostics_on_syntax_error_and_recovery() {
    let mut store = DocStore::new();
    let broken = "pub part BuckRegulator28To5(v_in: Voltage = 28 V { port bus_in: Rail(v_in) }";
    let open = store.open(FLIGHT_PCB_URI, 1, broken);
    assert!(open.error_count > 0);
    let diags = store.diagnostics(FLIGHT_PCB_URI);
    assert!(diags.is_ok());
    if let Ok(list) = diags {
        assert!(!list.is_empty());
        assert!(list.first().is_some_and(|d| d.span.is_some()));
    }

    let fixed = store.change(FLIGHT_PCB_URI, 2, FLIGHT_PCB_SRC);
    assert!(fixed.is_ok());
    if let Ok(update) = fixed {
        assert_eq!(update.error_count, 0);
        assert!(update.semantic_changed);
    }
    let cleared = store.diagnostics(FLIGHT_PCB_URI);
    assert!(cleared.is_ok_and(|list| list.is_empty()));
}

#[test]
fn symbol_index_covers_real_machines_and_all_decl_kinds() {
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(TURBOPUMP_URI, 1, TURBOPUMP_SRC);
    let Ok(index) = server.docs().symbols(TURBOPUMP_URI) else {
        fail_test("turbopump symbols missing");
        return;
    };
    let top = index.top_level();
    let inducer = top.iter().find(|s| s.name == "Inducer");
    assert!(inducer.is_some());
    if let Some(sym) = inducer {
        assert_eq!(sym.kind, SymbolKind::Part);
        assert!(sym.is_pub);
        assert_eq!(sym.needs, vec!["FluidEnv", "Shop"]);
        assert!(sym.ports.iter().any(|p| p.starts_with("suction:")));
        assert!(sym.ports.iter().any(|p| p.starts_with("discharge:")));
        assert!(sym.ports.iter().any(|p| p.starts_with("drive:")));
        assert!(
            sym.provenance
                .iter()
                .any(|p| p.kind == OriginTag::Per && p.target.contains("NASA-STD-5012B"))
        );
        assert!(
            sym.provenance
                .iter()
                .any(|p| p.kind == OriginTag::Given && p.target.contains("engine cycle deck"))
        );
        let expected = find_line_col(TURBOPUMP_SRC, "pub part Inducer(");
        assert_eq!(expected, Some((sym.span.line, sym.span.col)));
    }
    assert!(top.iter().any(|s| s.name == "SealType" && s.kind == SymbolKind::Enum));
    assert!(top.iter().any(|s| s.name == "PumpWall" && s.kind == SymbolKind::Type));
    assert!(
        top.iter()
            .any(|s| s.name == "burst_margin_holds" && s.kind == SymbolKind::Prop)
    );
    assert!(
        top.iter()
            .any(|s| s.name == "LoxTurbopumpSpec" && s.kind == SymbolKind::Spec)
    );
    assert!(top.iter().any(|s| s.kind == SymbolKind::Test));

    let decls_src = r#"arcl 0.1.0
pub port FuelDuct { flow: MassFlow, temp: Temp }
pub trait CryoEnv { temp: Temp }
pub layer LoxSeaLevel: CryoEnv { temp = 90.19 K }
pub fn tip_speed(d: Length, omega: AngularVelocity) -> Velocity { 0.5 * d * omega }
pub invariant positive_flow(flow: MassFlow) per "NASA-STD-5012B:2019#4.2" { flow > 0 kg/s }
"#;
    let _ = server.docs_mut().open("file:///decls.arcl", 1, decls_src);
    if let Ok(d_idx) = server.docs().symbols("file:///decls.arcl") {
        let names_kinds: Vec<(&str, SymbolKind)> = d_idx
            .top_level()
            .iter()
            .map(|e| (e.name.as_str(), e.kind))
            .collect();
        assert!(names_kinds.contains(&("FuelDuct", SymbolKind::Port)));
        assert!(names_kinds.contains(&("CryoEnv", SymbolKind::Trait)));
        assert!(names_kinds.contains(&("LoxSeaLevel", SymbolKind::Layer)));
        assert!(names_kinds.contains(&("tip_speed", SymbolKind::Fn)));
        assert!(names_kinds.contains(&("positive_flow", SymbolKind::Invariant)));
    } else {
        fail_test("decls symbols missing");
    }
}

#[test]
fn hover_at_exact_line_col_returns_signature_ports_and_provenance() {
    let mut server = LspServer::new();
    let _ = server.docs_mut().open(TURBOPUMP_URI, 1, TURBOPUMP_SRC);
    let _ = server.docs_mut().open(FLIGHT_PCB_URI, 1, FLIGHT_PCB_SRC);

    let Some((line, col)) = find_line_col(TURBOPUMP_SRC, "ShaftSealAssembly(") else {
        fail_test("ShaftSealAssembly not found");
        return;
    };
    let hover = server.hover_at(TURBOPUMP_URI, line, col);
    assert!(hover.is_ok());
    if let Ok(Some(info)) = hover {
        assert_eq!(info.name, "ShaftSealAssembly");
        assert_eq!(info.kind, SymbolKind::Part);
        assert!(info.signature.contains("part ShaftSealAssembly"));
        assert!(info.ports.iter().any(|p| p.starts_with("shaft_port:")));
        assert!(info.needs.contains(&"FluidEnv".to_owned()));
        assert!(info.provenance.iter().any(|p| p.kind == OriginTag::Assumed));
        assert!(info.provenance.iter().any(|p| p.kind == OriginTag::Per));
        assert!(info.markdown.contains("provenance:"));
    } else {
        fail_test("hover returned None");
    }

    let Some((p_line, p_col)) = find_line_col(FLIGHT_PCB_SRC, "BuckRegulator28To5(") else {
        fail_test("BuckRegulator28To5 not found");
        return;
    };
    let pcb_hover = server.hover_at(FLIGHT_PCB_URI, p_line, p_col);
    assert!(pcb_hover.is_ok());
    if let Ok(Some(info)) = pcb_hover {
        assert_eq!(info.name, "BuckRegulator28To5");
        assert!(info.ports.iter().any(|p| p.starts_with("bus_in:")));
        assert!(info.provenance.iter().any(|p| p.kind == OriginTag::Given));
        assert!(info.provenance.iter().any(|p| p.kind == OriginTag::Per));
    } else {
        fail_test("pcb hover returned None");
    }
}

#[test]
fn context_aware_completions_for_ports_layers_members_and_keywords() {
    let mut server = LspServer::new();
    let snippet = concat!(
        "arcl 0.1.0\n",
        "pub trait AvionicsEnv { temp: Temp }\n",
        "pub layer IpcClass3: AvionicsEnv { temp = 313 K }\n",
        "pub part BuckRegulator(v_in: Voltage = 28 V) needs { AvionicsEnv } {\n",
        "    port bus_in: Rail(v_in)\n",
        "    port rail_5v: Rail(5 V)\n",
        "    connect \n",
        "    provide { \n",
        "    BuckRegulator.\n",
        "    inv\n",
        "}\n"
    );
    let uri = "file:///pcb_complete.arcl";
    let _ = server.docs_mut().open(uri, 1, snippet);

    let port_items = server.complete_at(uri, 7, 13);
    assert!(port_items.is_ok());
    if let Ok(list) = port_items {
        assert!(list.iter().any(|i| i.label == "bus_in"));
        assert!(list.iter().any(|i| i.label == "rail_5v"));
    }

    let layer_items = server.complete_at(uri, 8, 15);
    assert!(layer_items.is_ok());
    if let Ok(list) = layer_items {
        assert!(list.iter().any(|i| i.label == "IpcClass3"));
        assert!(list.iter().any(|i| i.label == "AvionicsEnv"));
    }

    let member_items = server.complete_at(uri, 9, 19);
    assert!(member_items.is_ok());
    if let Ok(list) = member_items {
        assert!(list.iter().any(|i| i.label == "bus_in"));
        assert!(list.iter().any(|i| i.label == "v_in"));
    }

    let kw_items = server.complete_at(uri, 10, 8);
    assert!(kw_items.is_ok());
    if let Ok(list) = kw_items {
        assert!(list.iter().any(|i| i.label == "invariant"));
    }
}

#[test]
fn formatting_round_trips_turbopump_and_flight_pcb() {
    let mut server = LspServer::new();
    let messy = "arcl 0.1.0\npub   part  Inducer( flow:MassFlow=42 kg/s ){port suction:Duct(0.45 MPa,flow,90 K)   invariant flow>=38 kg/s}";
    let _ = server.docs_mut().open("file:///messy.arcl", 1, messy);
    let formatted = server.format_document("file:///messy.arcl");
    assert!(formatted.is_ok());
    if let Ok(text) = formatted {
        assert!(text.contains("pub part Inducer("));
        assert!(text.contains("    port suction: Duct("));
        assert!(text.contains("    invariant flow >= 38 kg/s"));
    }

    let _ = server.docs_mut().open(TURBOPUMP_URI, 1, TURBOPUMP_SRC);
    let pump_fmt = server.format_document(TURBOPUMP_URI);
    assert!(pump_fmt.is_ok());
    if let Ok(text) = pump_fmt {
        let mut check_store = DocStore::new();
        let u = check_store.open(TURBOPUMP_URI, 1, text);
        assert_eq!(u.error_count, 0);
    }

    let _ = server
        .docs_mut()
        .open("file:///broken.arcl", 1, "pub part Bad( {");
    let err = server.format_document("file:///broken.arcl");
    assert!(matches!(err, Err(LspError::FormatHasSyntaxErrors { .. })));
}
