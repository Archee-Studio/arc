use crate::dfm::verify_loaded;
use crate::judge::verify_cli;

const RULES: [&str; 23] = [
    "asm_bearing_fillet_clearance",
    "asm_bearing_shoulder_height",
    "asm_bearing_locating_floating",
    "asm_bearing_shaft_fit",
    "asm_bearing_housing_fit",
    "asm_bearing_seat_finish_and_runout",
    "asm_bearing_grease_and_clearance",
    "asm_bolt_thread_engagement",
    "asm_bolt_edge_and_spacing_ec3",
    "asm_flange_sealing_bolt_pitch",
    "asm_wrench_access_clearance",
    "asm_seal_shaft_leadin_chamfer",
    "asm_seal_shaft_counterface",
    "asm_seal_housing_bore",
    "asm_keyway_din6885_fillet_clearance",
    "asm_circlip_groove_margin",
    "asm_gear_rim_backup_ratio",
    "asm_spur_pinion_undercut",
    "asm_dfa_insertion_chamfer",
    "asm_dfa_pyramid_and_symmetry",
    "asm_shaft_two_supports",
    "asm_shaft_retained_join",
    "asm_bearing_contact_required",
];

const SCHEMA: &str = r#"part bearing_seat {
  in fillet_r: length
  in bearing_chamfer_r_min: length
}

part bearing_shoulder {
  in shoulder_h: length
  in din5418_h_min: length
  in shoulder_d: length
  in bearing_ring_face_od: length
}

part bearing_arrangement {
  in bearing_count: number
  in locating_count: number
  in non_locating_internal_float: flag
  in non_locating_outer_loose_fit: flag
  in non_locating_outer_clamped: flag
}

part bearing_fit {
  in member: text
  in load_rotation: text
  in fit: text
}

part bearing_finish {
  in member: text
  in ra_um: number
  in runout_it: number
}

part bearing_housing {
  in housing_grease_fill_pct: number
  in contact_seals_relub: flag
  in has_grease_escape_hole: flag
  in delta_t_c: number
  in clearance_c3: flag
}

part thread_grip {
  in parent_mat: text
  in d: length
  in engagement: length
  in has_helicoil: flag
}

part bolt_pattern {
  in hole_d: length
  in e1: length
  in e2: length
  in p1: length
  in p2: length
}

part flange_bolts {
  in bolt_d: length
  in pitch: length
}

part hex_fastener {
  in tool: text
  in across_flats: length
  in clearance_d: length
  in clearance_r: length
  in swing_deg: number
}

part shaft_seal_seat {
  in chamfer_deg: number
  in chamfer_radial: length
}

part shaft_seal_surface {
  in fit: text
  in ra_um: number
  in plunge_ground: flag
  in hardness_hrc: number
  in surface_speed_ms: number
}

part seal_housing_bore {
  in fit: text
  in ra_um: number
  in chamfer_deg: number
  in seal_width: length
  in bore_depth: length
  in corner_r: length
}

part keyway_corner {
  in r_fillet: length
  in din6885_r_min: length
  in din6885_r_max: length
  in key_chamfer: length
  in t1: length
  in t2: length
  in key_h: length
}

part circlip_land {
  in ring_s: length
  in width: length
  in radial_depth: length
  in edge_margin: length
}

part gear_rim {
  in whole_depth: length
  in module: length
  in rim_thickness: length
  in rim_over_keyway: length
}

part spur_pinion {
  in teeth: number
  in pitch_d: length
  in face_width: length
  in contact_ratio: number
}

part peg_hole_mate {
  in hole_d: length
  in peg_chamfer_w: length
  in chamfer_angle_deg: number
}

part assembly_step {
  in top_down_z_axis: flag
  in requires_hold_down: flag
  in can_nest_or_tangle: flag
}
"#;

#[test]
fn asm_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part asm_good {{
  b1 = block {{ length = 30 mm, width = 30 mm, height = 16 mm, role = "bearing" }}
  b2 = block {{ length = 30 mm, width = 30 mm, height = 16 mm, role = "bearing" }}
  shaft = cylinder {{ d = 20 mm, length = 80 mm, role = "shaft" }}
  join shaft on b1.top {{ centred = true }}
  join b2 on shaft.end {{ centred = true }}

  seat = bearing_seat {{ fillet_r = 0.8 mm, bearing_chamfer_r_min = 1.1 mm }}
  sh = bearing_shoulder {{ shoulder_h = 4.0 mm, din5418_h_min = 3.5 mm, shoulder_d = 38 mm, bearing_ring_face_od = 42 mm }}
  arr = bearing_arrangement {{ bearing_count = 2, locating_count = 1, non_locating_internal_float = false, non_locating_outer_loose_fit = true, non_locating_outer_clamped = false }}
  sfit = bearing_fit {{ member = "shaft", load_rotation = "rotating", fit = "k5" }}
  hfit = bearing_fit {{ member = "housing", load_rotation = "stationary", fit = "H7" }}
  sfin = bearing_finish {{ member = "shaft", ra_um = 0.6, runout_it = 5 }}
  bh = bearing_housing {{ housing_grease_fill_pct = 35, contact_seals_relub = true, has_grease_escape_hole = true, delta_t_c = 15, clearance_c3 = true }}
  bolt = thread_grip {{ parent_mat = "cast_iron", d = 10 mm, engagement = 16 mm, has_helicoil = false }}
  pat = bolt_pattern {{ hole_d = 11 mm, e1 = 16 mm, e2 = 16 mm, p1 = 30 mm, p2 = 30 mm }}
  fl = flange_bolts {{ bolt_d = 10 mm, pitch = 45 mm }}
  hex = hex_fastener {{ tool = "socket", across_flats = 16 mm, clearance_d = 26 mm, clearance_r = 20 mm, swing_deg = 60 }}
  ss = shaft_seal_seat {{ chamfer_deg = 20, chamfer_radial = 1.5 mm }}
  ssf = shaft_seal_surface {{ fit = "h11", ra_um = 0.4, plunge_ground = true, hardness_hrc = 58, surface_speed_ms = 6 }}
  shb = seal_housing_bore {{ fit = "H8", ra_um = 2.0, chamfer_deg = 20, seal_width = 7 mm, bore_depth = 8 mm, corner_r = 0.4 mm }}
  kw = keyway_corner {{ r_fillet = 0.3 mm, din6885_r_min = 0.25 mm, din6885_r_max = 0.4 mm, key_chamfer = 0.5 mm, t1 = 5.0 mm, t2 = 3.3 mm, key_h = 8.0 mm }}
  cg = circlip_land {{ ring_s = 1.5 mm, width = 1.6 mm, radial_depth = 0.7 mm, edge_margin = 2.5 mm }}
  gr = gear_rim {{ whole_depth = 5.625 mm, module = 2.5 mm, rim_thickness = 8 mm, rim_over_keyway = 8 mm }}
  sp = spur_pinion {{ teeth = 21, pitch_d = 52.5 mm, face_width = 45 mm, contact_ratio = 1.55 }}
  peg = peg_hole_mate {{ hole_d = 10 mm, peg_chamfer_w = 0.8 mm, chamfer_angle_deg = 30 }}
  step = assembly_step {{ top_down_z_axis = true, requires_hold_down = false, can_nest_or_tangle = false }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part asm_bad {{
  shaft = cylinder {{ d = 20 mm, length = 80 mm, role = "shaft" }}

  seat = bearing_seat {{ fillet_r = 1.2 mm, bearing_chamfer_r_min = 1.1 mm }}
  sh = bearing_shoulder {{ shoulder_h = 2.0 mm, din5418_h_min = 3.5 mm, shoulder_d = 44 mm, bearing_ring_face_od = 42 mm }}
  arr = bearing_arrangement {{ bearing_count = 2, locating_count = 2, non_locating_internal_float = false, non_locating_outer_loose_fit = false, non_locating_outer_clamped = true }}
  sfit = bearing_fit {{ member = "shaft", load_rotation = "rotating", fit = "g6" }}
  hfit = bearing_fit {{ member = "housing", load_rotation = "stationary", fit = "P7" }}
  sfin = bearing_finish {{ member = "shaft", ra_um = 1.6, runout_it = 7 }}
  bh = bearing_housing {{ housing_grease_fill_pct = 80, contact_seals_relub = true, has_grease_escape_hole = false, delta_t_c = 15, clearance_c3 = false }}
  bolt = thread_grip {{ parent_mat = "cast_iron", d = 10 mm, engagement = 10 mm, has_helicoil = false }}
  pat = bolt_pattern {{ hole_d = 11 mm, e1 = 10 mm, e2 = 10 mm, p1 = 20 mm, p2 = 20 mm }}
  fl = flange_bolts {{ bolt_d = 10 mm, pitch = 80 mm }}
  hex = hex_fastener {{ tool = "socket", across_flats = 16 mm, clearance_d = 20 mm, clearance_r = 12 mm, swing_deg = 15 }}
  ss = shaft_seal_seat {{ chamfer_deg = 45, chamfer_radial = 0.3 mm }}
  ssf = shaft_seal_surface {{ fit = "h9", ra_um = 1.6, plunge_ground = false, hardness_hrc = 30, surface_speed_ms = 6 }}
  shb = seal_housing_bore {{ fit = "H11", ra_um = 6.3, chamfer_deg = 45, seal_width = 7 mm, bore_depth = 7 mm, corner_r = 1.5 mm }}
  kw = keyway_corner {{ r_fillet = 0.6 mm, din6885_r_min = 0.25 mm, din6885_r_max = 0.4 mm, key_chamfer = 0.4 mm, t1 = 4.8 mm, t2 = 3.2 mm, key_h = 8.0 mm }}
  cg = circlip_land {{ ring_s = 1.5 mm, width = 1.5 mm, radial_depth = 0.7 mm, edge_margin = 1.5 mm }}
  gr = gear_rim {{ whole_depth = 5.625 mm, module = 2.5 mm, rim_thickness = 5 mm, rim_over_keyway = 4 mm }}
  sp = spur_pinion {{ teeth = 14, pitch_d = 35 mm, face_width = 50 mm, contact_ratio = 1.05 }}
  peg = peg_hole_mate {{ hole_d = 10 mm, peg_chamfer_w = 0.2 mm, chamfer_angle_deg = 60 }}
  step = assembly_step {{ top_down_z_axis = false, requires_hold_down = true, can_nest_or_tangle = true }}
}}
"#
    );

    let mut expected_all: Vec<String> = RULES.iter().map(|s| (*s).to_owned()).collect();
    expected_all.sort();
    let (passed, failed, idle) = verify_loaded("asm_deep_good", &good, "std/dfm_asm.arql");
    assert!(idle.is_empty(), "asm_deep_good idle: {idle:?}");
    assert!(failed.is_empty(), "asm_deep_good failed: {failed:?}");
    assert_eq!(passed, expected_all);
    let (code, report) = verify_cli("asm_deep_good", &good, "std/dfm_asm.arql");
    assert_eq!(code, 0, "{report}");

    let mut expected_bad: Vec<String> = RULES
        .iter()
        .copied()
        .filter(|name| *name != "asm_bearing_contact_required")
        .map(str::to_owned)
        .collect();
    expected_bad.sort();
    let (bad_passed, bad_failed, bad_idle) =
        verify_loaded("asm_deep_bad", &bad, "std/dfm_asm.arql");
    assert!(bad_passed.is_empty(), "asm_deep_bad passed: {bad_passed:?}");
    assert_eq!(bad_idle, vec!["asm_bearing_contact_required"]);
    assert_eq!(bad_failed, expected_bad);
    let (bad_code, bad_report) = verify_cli("asm_deep_bad", &bad, "std/dfm_asm.arql");
    assert_eq!(bad_code, 1, "{bad_report}");
}

#[test]
fn unmounted_bearing_fails_contact_rule() {
    let body = r#"part stray_bearing {
  ring = block { length = 30 mm, width = 30 mm, height = 16 mm, role = "bearing" }
}
"#;
    let (passed, failed, _) = verify_loaded("unmounted_bearing", body, "std/dfm_asm.arql");
    assert!(passed.is_empty(), "{passed:?}");
    assert_eq!(failed, vec!["asm_bearing_contact_required"]);
    let (code, report) = verify_cli("unmounted_bearing", body, "std/dfm_asm.arql");
    assert_eq!(code, 1, "{report}");
}

#[test]
fn short_cast_iron_thread_engagement_is_caught() {
    let body = r#"part thread_grip {
  in parent_mat: text
  in d: length
  in engagement: length
  in has_helicoil: flag
}

part flange_mount {
  m12 = thread_grip { parent_mat = "cast_iron", d = 12 mm, engagement = 12 mm, has_helicoil = false }
}
"#;
    let (_, failed, _) = verify_loaded("short_ci_thread", body, "std/dfm_asm.arql");
    assert_eq!(failed, vec!["asm_bolt_thread_engagement"]);
}

#[test]
fn shaft_with_single_bearing_fails_graph_support_rule() {
    let body = r#"part drive {
  b1 = block { length = 30 mm, width = 30 mm, height = 16 mm, role = "bearing" }
  shaft = cylinder { d = 20 mm, length = 80 mm, role = "shaft" }
  join shaft on b1.top { centred = true }
}
"#;
    let (passed, failed, _) = verify_loaded("single_bearing_shaft", body, "std/dfm_asm.arql");
    assert!(passed.contains(&"asm_shaft_retained_join".to_owned()));
    assert!(passed.contains(&"asm_bearing_contact_required".to_owned()));
    assert_eq!(failed, vec!["asm_shaft_two_supports"]);
}
