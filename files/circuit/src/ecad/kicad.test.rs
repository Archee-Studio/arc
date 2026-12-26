use super::parse_kicad_pcb;

#[test]
fn parses_gr_circle_edge_cuts() {
    let pcb = r#"(kicad_pcb (version 20240108)
  (general (thickness 1.6))
  (gr_circle (center 50 50) (end 70 50) (layer "Edge.Cuts"))
)"#;
    let board = parse_kicad_pcb(pcb).unwrap();
    assert!((board.width_mm - 40.0).abs() < 1e-9);
    assert!((board.height_mm - 40.0).abs() < 1e-9);
    assert!((board.origin_mm[0] - 30.0).abs() < 1e-9);
    assert!((board.origin_mm[1] - 30.0).abs() < 1e-9);
}

#[test]
fn gr_arc_includes_cardinal_extrema() {
    let pcb = r#"(kicad_pcb (version 20240108)
  (general (thickness 1.6))
  (gr_arc (start 7.0710678118654755 7.0710678118654755) (mid 0 -10) (end -7.0710678118654755 7.0710678118654755) (layer "Edge.Cuts"))
)"#;
    let board = parse_kicad_pcb(pcb).unwrap();
    assert!((board.origin_mm[0] - (-10.0)).abs() < 1e-6);
    assert!((board.origin_mm[1] - (-10.0)).abs() < 1e-6);
    assert!((board.width_mm - 20.0).abs() < 1e-6);
    assert!((board.height_mm - (10.0 + 7.071_067_811_865_475_5)).abs() < 1e-6);
}

#[test]
fn parses_gr_poly_with_arc_and_legacy_fp_text() {
    let pcb = r#"(kicad_pcb (version 20240108)
  (general (thickness 2.0))
  (gr_poly
    (pts (xy 0 0) (xy 60 0) (arc (start 60 0) (mid 70 10) (end 60 20)) (xy 0 20))
    (layer "Edge.Cuts")
  )
  (module "Connector:Slot" (layer "F.Cu") (at 30 10)
    (fp_text reference "J2")
    (fp_circle (center 0 0) (end 4 0) (layer "F.CrtYd"))
    (pad "1" np_thru_hole oval (at 0 0) (drill oval 3.2 5.0))
  )
)"#;
    let board = parse_kicad_pcb(pcb).unwrap();
    assert!((board.width_mm - 70.0).abs() < 1e-6);
    assert!((board.height_mm - 20.0).abs() < 1e-6);
    assert!((board.thickness_mm - 2.0).abs() < 1e-9);
    assert_eq!(board.mount_holes.len(), 1);
    assert!((board.mount_holes.first().map_or(0.0, |h| h.drill_mm) - 5.0).abs() < 1e-9);
    let ko = board.keepouts.first();
    assert_eq!(ko.map(|k| k.name.as_str()), Some("J2"));
    assert!(ko.is_some_and(|k| (k.max_mm[0] - k.min_mm[0] - 8.0).abs() < 1e-6));
}

#[test]
fn rotated_footprint_courtyard_poly_bounds() {
    let pcb = r#"(kicad_pcb (version 20240108)
  (general (thickness 1.6))
  (gr_rect (start 0 0) (end 50 50) (layer "Edge.Cuts"))
  (footprint "Test:Rot" (layer "F.Cu") (at 25 25 90)
    (property "Reference" "U9")
    (fp_poly (pts (xy -5 -2) (xy 5 -2) (xy 5 2) (xy -5 2)) (layer "F.CrtYd"))
  )
)"#;
    let board = parse_kicad_pcb(pcb).unwrap();
    let ko = board.keepouts.first();
    assert!(ko.is_some_and(|k| (k.max_mm[0] - k.min_mm[0] - 4.0).abs() < 1e-6));
    assert!(ko.is_some_and(|k| (k.max_mm[1] - k.min_mm[1] - 10.0).abs() < 1e-6));
}

#[test]
fn handles_trailing_at_escaped_refs_and_bottom_layer() {
    let pcb = r#"(kicad_pcb (version 20240108)
  (general (thickness 2.0))
  (gr_rect (start 0 0) (end 100 100) (layer "Edge.Cuts"))
  (segment (start 1 2) (end 3 4) (width 0.25) (layer "F.Cu") (net 1))
  (footprint "Test:LateAt" (layer "B.Cu")
    (property "Reference" "U\"1")
    (property "height_mm" "3.5")
    (fp_poly (pts (xy -5 -2) (xy 5 -2) (xy 5 2) (xy -5 2)) (layer "B.CrtYd"))
    (at 40 40 90)
  )
)"#;
    let board = parse_kicad_pcb(pcb).unwrap();
    let ko = board.keepouts.first();
    assert_eq!(ko.map(|k| k.name.as_str()), Some("U\"1"));
    assert!(ko.is_some_and(|k| (k.max_mm[0] - k.min_mm[0] - 4.0).abs() < 1e-6));
    assert!(ko.is_some_and(|k| (k.max_mm[1] - k.min_mm[1] - 10.0).abs() < 1e-6));
    assert!(ko.is_some_and(|k| (k.min_mm[2] - (-5.5)).abs() < 1e-9));
    assert!(ko.is_some_and(|k| (k.max_mm[2] - (-2.0)).abs() < 1e-9));
}

#[test]
fn validates_malformed_sexpr_including_skipped_subtrees() {
    let deep = format!("{}{}", "(".repeat(130), ")".repeat(130));
    let skipped_bad_str = "(kicad_pcb (gr_rect (start 0 0) (end 10 10) (layer \"Edge.Cuts\")) (segment (layer \"unterminated))";
    let skipped_bad_esc =
        "(kicad_pcb (gr_rect (start 0 0) (end 10 10) (layer \"Edge.Cuts\")) (segment \"abc\\";
    let skipped_deep = format!(
        "(kicad_pcb (gr_rect (start 0 0) (end 10 10) (layer \"Edge.Cuts\")) (segment {}{}))",
        "(".repeat(129),
        ")".repeat(129)
    );
    for bad in [
        "",
        "   ",
        ")",
        "(kicad_pcb",
        "(kicad_pcb) (extra)",
        "(other_root)",
        "(kicad_pcb (general (thickness 1.6)))",
        deep.as_str(),
        skipped_bad_str,
        skipped_bad_esc,
        skipped_deep.as_str(),
    ] {
        assert!(parse_kicad_pcb(bad).is_err(), "expected error for {bad:?}");
    }
}
