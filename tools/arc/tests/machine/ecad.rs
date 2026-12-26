use arc_circuit::ecad::{
    EcadFaultKind, check_enclosure_clearance, emit_mount_bosses_arcl, parse_kicad_mod,
    parse_kicad_pcb,
};

const SAMPLE_KICAD_PCB: &str = r#"(kicad_pcb (version 20240108)
  (general (thickness 1.6))
  (gr_rect (start 0 0) (end 80 60) (layer "Edge.Cuts"))
  (footprint "MountingHole:M3" (layer "F.Cu") (at 5 5)
    (property "Reference" "H1")
    (property "height_mm" "1.0")
    (pad "1" np_thru_hole circle (at 0 0) (drill 3.2))
  )
  (footprint "MountingHole:M3" (layer "F.Cu") (at 75 5)
    (property "Reference" "H2")
    (property "height_mm" "1.0")
    (pad "1" np_thru_hole circle (at 0 0) (drill 3.2))
  )
  (footprint "MountingHole:M3" (layer "F.Cu") (at 75 55)
    (property "Reference" "H3")
    (property "height_mm" "1.0")
    (pad "1" np_thru_hole circle (at 0 0) (drill 3.2))
  )
  (footprint "MountingHole:M3" (layer "F.Cu") (at 5 55)
    (property "Reference" "H4")
    (property "height_mm" "1.0")
    (pad "1" np_thru_hole circle (at 0 0) (drill 3.2))
  )
  (footprint "Capacitor_THT:CP_Radial_D10" (layer "F.Cu") (at 20 20)
    (property "Reference" "C1")
    (property "height_mm" "16.5")
    (fp_rect (start -5 -5) (end 5 5) (layer "F.CrtYd"))
  )
  (footprint "Package_QFP:LQFP-100" (layer "F.Cu") (at 50 30)
    (property "Reference" "U1")
    (property "height_mm" "1.8")
    (fp_rect (start -8 -8) (end 8 8) (layer "F.CrtYd"))
  )
)"#;

const SAMPLE_KICAD_MOD: &str = r#"(footprint "Connector:JST_XH_4" (layer "F.Cu")
  (property "Reference" "J1")
  (property "height_mm" "7.0")
  (fp_rect (start -6 -3) (end 6 3) (layer "F.CrtYd"))
  (pad "1" thru_hole circle (at -3.75 0) (drill 1.0))
  (pad "2" thru_hole circle (at -1.25 0) (drill 1.0))
)"#;

#[test]
fn kicad_parse_keepouts_and_arcl_bosses() {
    let board = parse_kicad_pcb(SAMPLE_KICAD_PCB).expect("parse pcb");
    assert!((board.width_mm - 80.0).abs() < 1e-9);
    assert!((board.height_mm - 60.0).abs() < 1e-9);
    assert!((board.thickness_mm - 1.6).abs() < 1e-9);
    assert_eq!(board.mount_holes.len(), 4);
    assert!((board.mount_holes.first().expect("h1").drill_mm - 3.2).abs() < 1e-9);

    let low_lid_faults = check_enclosure_clearance(&board, [90.0, 70.0, 25.0], 15.0, 1.5);
    assert!(
        low_lid_faults
            .iter()
            .any(|f| f.kind == EcadFaultKind::LidInterference && f.target == "C1")
    );

    let ok_faults = check_enclosure_clearance(&board, [90.0, 70.0, 25.0], 20.0, 1.5);
    assert!(ok_faults.is_empty(), "{ok_faults:?}");

    let tight_wall = check_enclosure_clearance(&board, [81.0, 70.0, 25.0], 20.0, 1.5);
    assert!(
        tight_wall
            .iter()
            .any(|f| f.kind == EcadFaultKind::BoardOutOfBounds)
    );

    let arcl = emit_mount_bosses_arcl(&board, 6.0);
    assert!(arcl.contains("boss_0 = cylinder"));
    assert!(arcl.contains("boss_3 = cylinder"));
    let source = arc::Source::new("bosses.arcl", arcl.as_str());
    let (_, reports) = arc::parse(&source);
    assert!(
        reports.is_empty(),
        "emitted arcl failed to parse: {reports:?}\n{arcl}"
    );

    let mod_spec = parse_kicad_mod(SAMPLE_KICAD_MOD).expect("parse mod");
    assert_eq!(mod_spec.mount_holes.len(), 2);
    assert!((mod_spec.width_mm - 12.0).abs() < 1e-9);
    assert!((mod_spec.height_mm - 6.0).abs() < 1e-9);
    assert!(parse_kicad_pcb("(kicad_pcb (version 1)").is_err());
    assert!(parse_kicad_pcb("(other_root)").is_err());
}
