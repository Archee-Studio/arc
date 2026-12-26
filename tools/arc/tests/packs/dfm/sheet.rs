use crate::dfm::{assert_pack_good_and_bad, verify_loaded};

const RULES: [&str; 23] = [
    "sheet_thickness_in_range",
    "sheet_feature_to_bend",
    "sheet_bend_radius_min",
    "sheet_countersink_clearances",
    "sheet_laser_hole_min",
    "sheet_waterjet_hole_min",
    "sheet_router_hole_min",
    "sheet_bend_relief_depth",
    "sheet_bend_radius_by_alloy",
    "sheet_min_flange_length",
    "sheet_hole_to_bend_min",
    "sheet_slot_to_bend_min",
    "sheet_hole_edge_and_pitch",
    "sheet_punched_hole_min",
    "sheet_bend_relief_width_depth",
    "sheet_corner_flange_gap",
    "sheet_vdie_air_bend_radius",
    "sheet_k_factor_bounds",
    "sheet_countersink_pitch",
    "sheet_hem_proportions",
    "sheet_curl_proportions",
    "sheet_notch_and_tab_limits",
    "sheet_pem_clearance",
];

const SCHEMA: &str = r#"part sheet {
  in t: length
}

part sheet_feature {
  in t: length
  in dist_to_bend: length
}

part bend {
  in radius: length
}

part sheet_countersink {
  in t: length
  in depth: length
  in to_edge: length
  in to_bend: length
}

part sheet_hole {
  in cut: text
  in d: length
  in t: length
}

part bend_relief {
  in radius: length
  in depth: length
}

part alloy_bend {
  in alloy: text
  in t: length
  in radius: length
}

part bent_flange {
  in t: length
  in bend_r: length
  in length: length
}

part hole_bend {
  in t: length
  in bend_r: length
  in dist_to_bend: length
}

part sheet_slot {
  in cuts_through_bend: flag
  in t: length
  in bend_r: length
  in dist_to_bend: length
}

part hole_spacing {
  in cut: text
  in t: length
  in to_edge: length
  in to_hole: length
}

part punched_hole {
  in alloy: text
  in t: length
  in d: length
}

part sheet_relief {
  in t: length
  in radius: length
  in width: length
  in depth: length
}

part bend_corner {
  in flange_gap: length
}

part air_bend {
  in t: length
  in v_die: length
  in radius: length
}

part bend_k_factor {
  in k_factor: number
}

part countersink_pitch {
  in t: length
  in to_csk: length
}

part sheet_hem {
  in kind: text
  in alloy: text
  in t: length
  in return_len: length
  in inside_d: length
}

part sheet_curl {
  in t: length
  in outside_r: length
  in to_hole: length
  in to_bend: length
}

part sheet_tab_notch {
  in kind: text
  in t: length
  in width: length
  in length: length
}

part sheet_pem {
  in hole_d: length
  in to_edge: length
  in outside_bend_radius: flag
}
"#;

#[test]
fn sheet_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part sheet_good {{
  plate = sheet {{ t = 2.0 mm }}
  feat = sheet_feature {{ t = 2.0 mm, dist_to_bend = 10 mm }}
  b = bend {{ radius = 2.0 mm }}
  csk = sheet_countersink {{ t = 2.0 mm, depth = 1.0 mm, to_edge = 10 mm, to_bend = 8 mm }}
  laser = sheet_hole {{ cut = "laser", d = 1.5 mm, t = 2.0 mm }}
  water = sheet_hole {{ cut = "waterjet", d = 2.5 mm, t = 2.0 mm }}
  router = sheet_hole {{ cut = "router", d = 4.0 mm, t = 2.0 mm }}
  rel = bend_relief {{ radius = 2.0 mm, depth = 3.0 mm }}
  ab = alloy_bend {{ alloy = "al_6061_t6", t = 2.0 mm, radius = 4.5 mm }}
  fl = bent_flange {{ t = 2.0 mm, bend_r = 2.0 mm, length = 12 mm }}
  hb = hole_bend {{ t = 2.0 mm, bend_r = 2.0 mm, dist_to_bend = 8 mm }}
  sl = sheet_slot {{ cuts_through_bend = false, t = 2.0 mm, bend_r = 2.0 mm, dist_to_bend = 12 mm }}
  sp = hole_spacing {{ cut = "laser", t = 2.0 mm, to_edge = 4 mm, to_hole = 5 mm }}
  ph = punched_hole {{ alloy = "stainless", t = 2.0 mm, d = 4.5 mm }}
  sr = sheet_relief {{ t = 2.0 mm, radius = 2.0 mm, width = 2.5 mm, depth = 5.0 mm }}
  cr = bend_corner {{ flange_gap = 0.5 mm }}
  air = air_bend {{ t = 2.0 mm, v_die = 16 mm, radius = 2.6 mm }}
  kf = bend_k_factor {{ k_factor = 0.38 }}
  cp = countersink_pitch {{ t = 2.0 mm, to_csk = 18 mm }}
  hm = sheet_hem {{ kind = "open", alloy = "mild_steel", t = 1.5 mm, return_len = 8 mm, inside_d = 2.0 mm }}
  cu = sheet_curl {{ t = 1.5 mm, outside_r = 4.0 mm, to_hole = 6.0 mm, to_bend = 14 mm }}
  tn = sheet_tab_notch {{ kind = "tab", t = 2.0 mm, width = 6 mm, length = 20 mm }}
  pm = sheet_pem {{ hole_d = 5 mm, to_edge = 14 mm, outside_bend_radius = true }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part sheet_bad {{
  plate = sheet {{ t = 0.3 mm }}
  feat = sheet_feature {{ t = 2.0 mm, dist_to_bend = 4 mm }}
  b = bend {{ radius = 0.5 mm }}
  csk = sheet_countersink {{ t = 2.0 mm, depth = 1.5 mm, to_edge = 4 mm, to_bend = 2 mm }}
  laser = sheet_hole {{ cut = "laser", d = 0.6 mm, t = 2.0 mm }}
  water = sheet_hole {{ cut = "waterjet", d = 1.2 mm, t = 2.0 mm }}
  router = sheet_hole {{ cut = "router", d = 2.0 mm, t = 2.0 mm }}
  rel = bend_relief {{ radius = 2.0 mm, depth = 2.1 mm }}
  ab = alloy_bend {{ alloy = "al_6061_t6", t = 2.0 mm, radius = 2.0 mm }}
  fl = bent_flange {{ t = 2.0 mm, bend_r = 2.0 mm, length = 6 mm }}
  hb = hole_bend {{ t = 2.0 mm, bend_r = 2.0 mm, dist_to_bend = 4 mm }}
  sl = sheet_slot {{ cuts_through_bend = false, t = 2.0 mm, bend_r = 2.0 mm, dist_to_bend = 6 mm }}
  sp = hole_spacing {{ cut = "laser", t = 2.0 mm, to_edge = 2 mm, to_hole = 3 mm }}
  ph = punched_hole {{ alloy = "stainless", t = 2.0 mm, d = 2.5 mm }}
  sr = sheet_relief {{ t = 2.0 mm, radius = 2.0 mm, width = 1.0 mm, depth = 3.0 mm }}
  cr = bend_corner {{ flange_gap = 0.1 mm }}
  air = air_bend {{ t = 2.0 mm, v_die = 8 mm, radius = 0.8 mm }}
  kf = bend_k_factor {{ k_factor = 0.65 }}
  cp = countersink_pitch {{ t = 2.0 mm, to_csk = 10 mm }}
  hm = sheet_hem {{ kind = "flat", alloy = "aluminum", t = 1.5 mm, return_len = 4 mm, inside_d = 0 mm }}
  cu = sheet_curl {{ t = 1.5 mm, outside_r = 2.0 mm, to_hole = 2.5 mm, to_bend = 6 mm }}
  tn = sheet_tab_notch {{ kind = "tab", t = 2.0 mm, width = 3 mm, length = 25 mm }}
  pm = sheet_pem {{ hole_d = 5 mm, to_edge = 8 mm, outside_bend_radius = false }}
}}
"#
    );

    assert_pack_good_and_bad("sheet_deep", "std/dfm_sheet.arql", &good, &bad, &RULES);
}

#[test]
fn tight_bend_radius_in_6061_t6_is_caught() {
    let body = r#"part alloy_bend {
  in alloy: text
  in t: length
  in radius: length
}

part clip {
  tight = alloy_bend { alloy = "al_6061_t6", t = 3 mm, radius = 3 mm }
}
"#;
    let (_, failed, _) = verify_loaded("tight_bend", body, "std/dfm_sheet.arql");
    assert_eq!(failed, vec!["sheet_bend_radius_by_alloy"]);
}
