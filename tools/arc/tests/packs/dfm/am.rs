use crate::dfm::{assert_pack_good_and_bad, verify_loaded};

const RULES: [&str; 14] = [
    "am_dmls_wall_min",
    "am_dmls_overhang_angle",
    "am_dmls_bridge_max",
    "am_dmls_escape_holes",
    "am_dmls_channel_geometry",
    "am_dmls_min_features_and_gap",
    "am_dmls_machining_stock",
    "am_fdm_limits",
    "am_sla_limits",
    "am_sls_limits",
    "am_mjf_limits",
    "am_bj_and_metal_extrusion_limits",
    "am_dmls_lattice_limits",
    "am_text_detail_min",
];

const SCHEMA: &str = r#"part am_wall {
  in process: text
  in t: length
  in height: length
}

part am_overhang {
  in process: text
  in supported: flag
  in alloy: text
  in angle_from_plate_deg: number
}

part am_bridge {
  in process: text
  in supported: flag
  in span: length
}

part am_cavity {
  in process: text
  in escape_hole_count: number
  in escape_hole_d: length
}

part am_channel {
  in process: text
  in d: length
  in shape: text
  in vertical: flag
}

part am_feature {
  in process: text
  in pin_d: length
  in feature_size: length
  in wall_gap: length
}

part am_machined_face {
  in process: text
  in stock: length
  in threaded: flag
  in thread_post_tapped: flag
}

part am_fdm {
  in wall_t: length
  in overhang_deg: number
  in bridge_span: length
  in hole_d: length
  in moving_gap: length
  in pin_d: length
}

part am_sla {
  in supported_wall: length
  in unsupported_wall: length
  in hole_d: length
  in hollow: flag
  in wall_t: length
  in drain_hole_d: length
  in moving_gap: length
}

part am_sls {
  in wall_t: length
  in hole_d: length
  in moving_gap: length
  in pin_d: length
  in hollow: flag
  in escape_hole_d: length
}

part am_mjf {
  in wall_t: length
  in connecting_gap: length
  in moving_gap: length
  in hollow: flag
  in drain_hole_count: number
  in drain_hole_d: length
}

part am_metal_sinter {
  in process: text
  in wall_t: length
  in feature_size: length
  in hole_d: length
  in hollow: flag
  in escape_hole_d: length
  in overhang_deg: number
}

part am_lattice {
  in process: text
  in strut_d: length
  in strut_angle_deg: number
  in cell_bridge: length
}

part am_detail {
  in process: text
  in stroke: length
  in depth: length
  in font_h: length
}
"#;

#[test]
fn am_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part am_good {{
  w = am_wall {{ process = "dmls", t = 1.2 mm, height = 20 mm }}
  oh = am_overhang {{ process = "dmls", supported = false, alloy = "Ti6Al4V", angle_from_plate_deg = 50 }}
  br = am_bridge {{ process = "dmls", supported = false, span = 1.5 mm }}
  cav = am_cavity {{ process = "dmls", escape_hole_count = 2, escape_hole_d = 5 mm }}
  ch = am_channel {{ process = "dmls", d = 6 mm, shape = "circle", vertical = false }}
  ft = am_feature {{ process = "dmls", pin_d = 1.5 mm, feature_size = 0.8 mm, wall_gap = 0.5 mm }}
  mf = am_machined_face {{ process = "dmls", stock = 0.5 mm, threaded = true, thread_post_tapped = true }}
  fdm = am_fdm {{ wall_t = 1.2 mm, overhang_deg = 40, bridge_span = 6 mm, hole_d = 3 mm, moving_gap = 0.6 mm, pin_d = 4 mm }}
  sla = am_sla {{ supported_wall = 0.8 mm, unsupported_wall = 1.2 mm, hole_d = 1.0 mm, hollow = true, wall_t = 2.5 mm, drain_hole_d = 4 mm, moving_gap = 0.6 mm }}
  sls = am_sls {{ wall_t = 1.2 mm, hole_d = 2.0 mm, moving_gap = 0.4 mm, pin_d = 1.2 mm, hollow = true, escape_hole_d = 6 mm }}
  mjf = am_mjf {{ wall_t = 1.0 mm, connecting_gap = 0.5 mm, moving_gap = 0.8 mm, hollow = true, drain_hole_count = 2, drain_hole_d = 6 mm }}
  bj = am_metal_sinter {{ process = "binder_jetting", wall_t = 2.5 mm, feature_size = 2.5 mm, hole_d = 2 mm, hollow = true, escape_hole_d = 6 mm, overhang_deg = 0 }}
  lat = am_lattice {{ process = "dmls", strut_d = 0.5 mm, strut_angle_deg = 50, cell_bridge = 1.5 mm }}
  det = am_detail {{ process = "dmls", stroke = 0.6 mm, depth = 0.6 mm, font_h = 3 mm }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part am_bad {{
  w = am_wall {{ process = "dmls", t = 0.4 mm, height = 20 mm }}
  oh = am_overhang {{ process = "dmls", supported = false, alloy = "316L", angle_from_plate_deg = 40 }}
  br = am_bridge {{ process = "dmls", supported = false, span = 4.0 mm }}
  cav = am_cavity {{ process = "dmls", escape_hole_count = 1, escape_hole_d = 2 mm }}
  ch = am_channel {{ process = "dmls", d = 12 mm, shape = "circle", vertical = false }}
  ft = am_feature {{ process = "dmls", pin_d = 0.5 mm, feature_size = 0.3 mm, wall_gap = 0.2 mm }}
  mf = am_machined_face {{ process = "dmls", stock = 0.1 mm, threaded = true, thread_post_tapped = false }}
  fdm = am_fdm {{ wall_t = 0.4 mm, overhang_deg = 60, bridge_span = 18 mm, hole_d = 1 mm, moving_gap = 0.2 mm, pin_d = 1.5 mm }}
  sla = am_sla {{ supported_wall = 0.2 mm, unsupported_wall = 0.5 mm, hole_d = 0.3 mm, hollow = true, wall_t = 1.2 mm, drain_hole_d = 2 mm, moving_gap = 0.2 mm }}
  sls = am_sls {{ wall_t = 0.4 mm, hole_d = 0.8 mm, moving_gap = 0.1 mm, pin_d = 0.4 mm, hollow = true, escape_hole_d = 2 mm }}
  mjf = am_mjf {{ wall_t = 0.3 mm, connecting_gap = 0.2 mm, moving_gap = 0.3 mm, hollow = true, drain_hole_count = 1, drain_hole_d = 2 mm }}
  bj = am_metal_sinter {{ process = "binder_jetting", wall_t = 1.0 mm, feature_size = 1.0 mm, hole_d = 0.8 mm, hollow = true, escape_hole_d = 2 mm, overhang_deg = 60 }}
  lat = am_lattice {{ process = "dmls", strut_d = 0.2 mm, strut_angle_deg = 30, cell_bridge = 4 mm }}
  det = am_detail {{ process = "dmls", stroke = 0.2 mm, depth = 0.2 mm, font_h = 1 mm }}
}}
"#
    );

    assert_pack_good_and_bad("am_deep", "std/dfm_am.arql", &good, &bad, &RULES);
}

#[test]
fn thin_metal_am_wall_is_caught() {
    let body = r#"part am_wall {
  in process: text
  in t: length
  in height: length
}

part manifold {
  thin = am_wall { process = "dmls", t = 0.4 mm, height = 10 mm }
}
"#;
    let (_, failed, _) = verify_loaded("thin_am_wall", body, "std/dfm_am.arql");
    assert_eq!(failed, vec!["am_dmls_wall_min"]);
}
