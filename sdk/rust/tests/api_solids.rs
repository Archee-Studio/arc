use arc_cad::mcad::validate_glb;
use arc_sdk::{ArcSession, EmitView};
use arc_sys::fs::Fs;

const SHAPED: [EmitView; 6] = [
    EmitView::Stl,
    EmitView::Obj,
    EmitView::Glb,
    EmitView::Step,
    EmitView::Svg,
    EmitView::Dxf,
];

fn plate(length: u32) -> String {
    format!(
        "use std.mcad.shape.{{block}}\n\npub part Plate() {{\n    material = \"C45\"\n    body = block({length} mm, 60 mm, 12 mm)\n}}\n"
    )
}

#[test]
fn every_shaped_view_follows_the_design() {
    let mut session = ArcSession::in_memory();
    for (out, length) in [("short", 100), ("long", 180)] {
        let res = session.emit_views("plate", &plate(length), out, &SHAPED);
        assert!(res.is_ok(), "emit failed: {res:?}");
    }
    for view in SHAPED {
        let read = |out: &str| session.fs().read(&format!("{out}/plate.{view}")).unwrap_or_default();
        let (short, long) = (read("short"), read("long"));
        assert!(!short.is_empty(), "{view} is empty");
        assert_ne!(short, long, "{view} does not follow the design");
    }
    let glb = session.fs().read("short/plate.glb").unwrap_or_default();
    assert!(validate_glb(&glb).is_ok());
    assert!(String::from_utf8_lossy(&glb).contains("\"C45\""));
}

#[test]
fn a_design_with_no_solid_is_refused_and_writes_nothing() {
    let source = "pub part Valve(p: Pressure = 10 MPa per given(\"spec\")) {\n    require p > 0 MPa, \"positive\"\n}\n";
    let mut session = ArcSession::in_memory();
    for view in SHAPED {
        let res = session.emit_views("valve", source, "out", &[EmitView::Bom, view]);
        assert!(res.is_err_and(|err| err.to_string().contains("has no solid")), "{view}");
    }
    assert!(!session.fs().exists("out/bom.csv").unwrap_or(true));
}
