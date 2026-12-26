use super::{
    EnclosureOpts, PcbEdge, board_summary, generate_enclosure_arcl, is_pcb_file, parse_kicad_pcb,
    parse_pcb_json,
};

const SAMPLE_KICAD_PCB: &str = r#"(kicad_pcb (version 20221018) (generator pcbnew)
  (general (thickness 1.6))
  (gr_rect (start 0 0) (end 80 50) (layer "Edge.Cuts"))
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 4 4)
    (property "Reference" "H1")
    (pad "1" np_thru_hole circle (at 0 0) (size 6.0 6.0) (drill 3.2))
  )
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 76 4)
    (property "Reference" "H2")
    (pad "1" np_thru_hole circle (at 0 0) (size 6.0 6.0) (drill 3.2))
  )
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 76 46)
    (property "Reference" "H3")
    (pad "1" np_thru_hole circle (at 0 0) (size 6.0 6.0) (drill 3.2))
  )
  (footprint "MountingHole:MountingHole_3.2mm_M3" (layer "F.Cu") (at 4 46)
    (property "Reference" "H4")
    (pad "1" np_thru_hole circle (at 0 0) (size 6.0 6.0) (drill 3.2))
  )
  (footprint "Connector_USB:USB_C_Receptacle" (layer "F.Cu") (at 2 25)
    (property "Reference" "J1")
    (property "Value" "USB_C")
    (property "height_mm" "3.5")
    (fp_rect (start -4 -4.5) (end 4 4.5) (layer "F.CrtYd"))
  )
  (footprint "Connector_RJ:RJ45_Amphenol" (layer "F.Cu") (at 77 25)
    (property "Reference" "J2")
    (property "Value" "RJ45")
    (property "height_mm" "13.5")
    (fp_rect (start -7 -8) (end 7 8) (layer "F.CrtYd"))
  )
  (footprint "Package_QFP:LQFP-64" (layer "F.Cu") (at 40 25)
    (property "Reference" "U1")
    (property "Value" "STM32H7")
    (property "height_mm" "4.5")
    (property "power_w" "2.4")
    (property "max_temp_c" "85")
    (fp_rect (start -6 -6) (end 6 6) (layer "F.CrtYd"))
  )
)"#;

const SAMPLE_PCB_JSON: &str = r#"{
  "name": "sensor_node",
  "board": { "width_mm": 60.0, "height_mm": 40.0, "thickness_mm": 1.6 },
  "mounting_holes": [
    { "x_mm": 4.0, "y_mm": 4.0, "drill_mm": 3.2 },
    { "x_mm": 56.0, "y_mm": 4.0, "drill_mm": 3.2 },
    { "x_mm": 56.0, "y_mm": 36.0, "drill_mm": 3.2 },
    { "x_mm": 4.0, "y_mm": 36.0, "drill_mm": 3.2 }
  ],
  "ports": [
    { "name": "usb_main", "kind": "usb_c", "edge": "west", "offset_mm": 20.0, "width_mm": 9.2, "height_mm": 3.5 },
    { "name": "dbg_hdr", "kind": "header", "edge": "north", "offset_mm": 30.0, "width_mm": 12.7, "height_mm": 8.5 }
  ],
  "keepouts": [
    { "name": "rf_can", "x_mm": 30.0, "y_mm": 20.0, "width_mm": 16.0, "height_mm": 12.0, "z_height_mm": 6.0 }
  ],
  "thermal_zones": [
    { "name": "reg_5v", "x_mm": 15.0, "y_mm": 20.0, "width_mm": 10.0, "height_mm": 10.0, "power_w": 1.8, "max_temp_c": 80.0 }
  ]
}"#;

#[test]
fn parses_kicad_pcb_outline_holes_ports_keepouts_and_thermal() {
    let spec = parse_kicad_pcb(SAMPLE_KICAD_PCB, "controller").unwrap();
    assert!((spec.width_mm - 80.0).abs() < 1e-6);
    assert!((spec.height_mm - 50.0).abs() < 1e-6);
    assert!((spec.thickness_mm - 1.6).abs() < 1e-6);
    assert_eq!(spec.mounting_holes.len(), 4);
    assert_eq!(spec.ports.len(), 2);
    assert_eq!(spec.ports[0].kind, "usb_c");
    assert_eq!(spec.ports[0].edge, PcbEdge::West);
    assert_eq!(spec.ports[1].kind, "rj45");
    assert_eq!(spec.ports[1].edge, PcbEdge::East);
    assert_eq!(spec.thermal_zones.len(), 1);
    assert!((spec.thermal_zones[0].power_w - 2.4).abs() < 1e-6);
    assert!((spec.tallest_component_mm - 13.5).abs() < 1e-6);

    let summary = board_summary(&spec);
    assert!(summary.contains("80.00 x 50.00"));
    assert!(summary.contains("usb_c"));
    assert!(summary.contains("rj45"));
}

#[test]
fn parses_pcb_json_and_generates_valid_parametric_arcl() {
    let spec = parse_pcb_json(SAMPLE_PCB_JSON, "fallback").unwrap();
    assert_eq!(spec.name, "sensor_node");
    assert!((spec.width_mm - 60.0).abs() < 1e-6);
    assert_eq!(spec.mounting_holes.len(), 4);
    assert_eq!(spec.ports.len(), 2);
    assert_eq!(spec.thermal_zones.len(), 1);

    let arcl = generate_enclosure_arcl(&spec, &EnclosureOpts::default());
    assert!(arcl.contains("part sensor_node_enclosure"));
    assert!(arcl.contains("in wall_mm ="));
    assert!(arcl.contains("in standoff_h_mm ="));
    assert!(arcl.contains("standoff_0 = standoff_boss"));
    assert!(arcl.contains("port_0_usb_main"));
    assert!(arcl.contains("port_1_dbg_hdr"));
    assert!(arcl.contains("vent_0_reg_5v"));
    assert!(arcl.contains("eda = {"));

    let src = arc_syntax::Source::new("sensor_node_enclosure.arcl", &arcl);
    let (_, reports) = arc_syntax::parse(&src);
    assert!(reports.is_empty(), "parse errors: {reports:?}\n{arcl}");
}

#[test]
fn kicad_enclosure_arcl_parses_cleanly_and_detects_pcb_extensions() {
    let spec = parse_kicad_pcb(SAMPLE_KICAD_PCB, "ctrl").unwrap();
    let arcl = generate_enclosure_arcl(&spec, &EnclosureOpts::default());
    let src = arc_syntax::Source::new("ctrl_enclosure.arcl", &arcl);
    let (_, reports) = arc_syntax::parse(&src);
    assert!(reports.is_empty(), "parse errors: {reports:?}\n{arcl}");

    assert!(is_pcb_file(std::path::Path::new("board.kicad_pcb")));
    assert!(is_pcb_file(std::path::Path::new("board.pcb.json")));
    assert!(!is_pcb_file(std::path::Path::new("board.arcl")));
}
