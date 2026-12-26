use crate::dfm::{assert_pack_good_and_bad, verify_loaded};

const RULES: [&str; 20] = [
    "cnc_tube_wall_min",
    "cnc_metal_wall_min",
    "cnc_plastic_wall_min",
    "cnc_pocket_depth_ratio",
    "cnc_corner_radius_vs_depth",
    "cnc_hole_depth_ratio",
    "cnc_hole_diameter_min",
    "cnc_thread_length_band",
    "cnc_corner_radius_oversize_cutter",
    "cnc_pocket_floor_radius",
    "cnc_blind_hole_drill_cone",
    "cnc_blind_tap_bottom_clearance",
    "cnc_hole_to_edge_min",
    "cnc_tall_feature_aspect",
    "cnc_turning_shaft_ld",
    "cnc_boring_bar_overhang",
    "cnc_groove_and_thread_undercut",
    "cnc_shaft_shoulder_din509_and_fatigue",
    "cnc_shcs_counterbore_din974",
    "cnc_wrench_clearance",
];

const SCHEMA: &str = r#"part wall {
  in material: text
  in thickness: length
}

part pocket {
  in width: length
  in depth: length
  in corner_radius: length
}

part thread {
  in d: length
  in length: length
}

part pocket_cutter {
  in cutter_d: length
  in corner_radius: length
}

part pocket_floor {
  in floor_radius: length
}

part blind_hole {
  in d: length
  in flat_bottom_required: flag
  in drill_cone_depth: length
  in tip_angle_deg: number
}

part blind_thread {
  in d: length
  in pitch: length
  in unthreaded_bottom: length
}

part tapped_edge {
  in d: length
  in center_to_edge: length
}

part tall_feature {
  in height: length
  in width: length
}

part turned_shaft {
  in d: length
  in length: length
  in has_tailstock: flag
  in has_steady_rest: flag
}

part turned_bore {
  in bar: text
  in bar_d: length
  in depth: length
}

part turned_groove {
  in kind: text
  in width: length
  in depth: length
  in pitch: length
}

part shaft_shoulder {
  in has_din509_undercut: flag
  in mating_chamfer: length
  in undercut_a_min: length
  in fillet_r: length
  in fatigue_loaded: flag
  in d_minor: length
}

part cap_screw_counterbore {
  in fastener: text
  in head_d: length
  in head_h: length
  in washer_h: length
  in cb_d: length
  in cb_depth: length
}

part wrench_access {
  in tool: text
  in across_flats: length
  in clearance_d: length
  in clearance_r: length
  in swing_deg: number
}
"#;

#[test]
fn cnc_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cnc_good {{
  base = block {{ length = 40 mm, width = 40 mm, height = 20 mm }}
  sleeve = tube {{ d = 20 mm, bore = 18 mm, length = 16 mm }}
  bore = cylinder {{ d = 6 mm, length = 16 mm, cut = true }}
  join sleeve on base.top
  join bore in base.end
  metal = wall {{ material = "metal", thickness = 1.5 mm }}
  plastic = wall {{ material = "plastic", thickness = 2.0 mm }}
  cav = pocket {{ width = 10 mm, depth = 18 mm, corner_radius = 6 mm }}
  tap = thread {{ d = 8 mm, length = 16 mm }}
  cut_r = pocket_cutter {{ cutter_d = 6 mm, corner_radius = 4.5 mm }}
  floor = pocket_floor {{ floor_radius = 0.5 mm }}
  bhole = blind_hole {{ d = 10 mm, flat_bottom_required = false, drill_cone_depth = 3.2 mm, tip_angle_deg = 118 }}
  btap = blind_thread {{ d = 8 mm, pitch = 1.25 mm, unthreaded_bottom = 5 mm }}
  edge = tapped_edge {{ d = 8 mm, center_to_edge = 14 mm }}
  fin = tall_feature {{ height = 12 mm, width = 4 mm }}
  shaft = turned_shaft {{ d = 20 mm, length = 50 mm, has_tailstock = false, has_steady_rest = false }}
  tbore = turned_bore {{ bar = "carbide", bar_d = 12 mm, depth = 60 mm }}
  groove = turned_groove {{ kind = "thread_undercut", width = 4 mm, depth = 1.5 mm, pitch = 1.25 mm }}
  step = shaft_shoulder {{ has_din509_undercut = false, mating_chamfer = 0 mm, undercut_a_min = 0 mm, fillet_r = 1.6 mm, fatigue_loaded = true, d_minor = 30 mm }}
  cb = cap_screw_counterbore {{ fastener = "ISO_4762", head_d = 13 mm, head_h = 8 mm, washer_h = 1.6 mm, cb_d = 15 mm, cb_depth = 10.5 mm }}
  wr = wrench_access {{ tool = "socket", across_flats = 16 mm, clearance_d = 26 mm, clearance_r = 20 mm, swing_deg = 60 }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part cnc_bad {{
  base = block {{ length = 40 mm, width = 40 mm, height = 20 mm }}
  sleeve = tube {{ d = 20 mm, bore = 19 mm, length = 16 mm }}
  bore = cylinder {{ d = 2.0 mm, length = 26 mm, cut = true }}
  join sleeve on base.top
  join bore in base.end
  metal = wall {{ material = "metal", thickness = 0.5 mm }}
  plastic = wall {{ material = "plastic", thickness = 1.0 mm }}
  cav = pocket {{ width = 5 mm, depth = 30 mm, corner_radius = 0.5 mm }}
  tap = thread {{ d = 8 mm, length = 30 mm }}
  cut_r = pocket_cutter {{ cutter_d = 10 mm, corner_radius = 5 mm }}
  floor = pocket_floor {{ floor_radius = 2.5 mm }}
  bhole = blind_hole {{ d = 10 mm, flat_bottom_required = false, drill_cone_depth = 1 mm, tip_angle_deg = 90 }}
  btap = blind_thread {{ d = 8 mm, pitch = 1.25 mm, unthreaded_bottom = 2 mm }}
  edge = tapped_edge {{ d = 8 mm, center_to_edge = 8 mm }}
  fin = tall_feature {{ height = 20 mm, width = 4 mm }}
  shaft = turned_shaft {{ d = 20 mm, length = 90 mm, has_tailstock = false, has_steady_rest = false }}
  tbore = turned_bore {{ bar = "steel", bar_d = 10 mm, depth = 60 mm }}
  groove = turned_groove {{ kind = "thread_undercut", width = 2 mm, depth = 1.5 mm, pitch = 1.25 mm }}
  step = shaft_shoulder {{ has_din509_undercut = false, mating_chamfer = 0 mm, undercut_a_min = 0 mm, fillet_r = 0.8 mm, fatigue_loaded = true, d_minor = 30 mm }}
  cb = cap_screw_counterbore {{ fastener = "ISO_4762", head_d = 13 mm, head_h = 8 mm, washer_h = 1.6 mm, cb_d = 13.5 mm, cb_depth = 9.0 mm }}
  wr = wrench_access {{ tool = "socket", across_flats = 16 mm, clearance_d = 20 mm, clearance_r = 12 mm, swing_deg = 15 }}
}}
"#
    );

    assert_pack_good_and_bad("cnc_deep", "std/dfm_cnc.arql", &good, &bad, &RULES);
}

#[test]
fn shallow_blind_tap_clearance_is_caught() {
    let body = r#"part blind_thread {
  in d: length
  in pitch: length
  in unthreaded_bottom: length
}

part block_tap {
  m10 = blind_thread { d = 10 mm, pitch = 1.5 mm, unthreaded_bottom = 3 mm }
}
"#;
    let (_, failed, _) = verify_loaded("shallow_blind_tap", body, "std/dfm_cnc.arql");
    assert_eq!(failed, vec!["cnc_blind_tap_bottom_clearance"]);
}
