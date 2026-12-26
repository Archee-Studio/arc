use crate::dfm::assert_pack_good_and_bad;

const RULES: [&str; 18] = [
    "molding_abs_wall_range",
    "molding_nylon_wall_range",
    "molding_pc_wall_range",
    "molding_pom_wall_range",
    "molding_general_wall_range",
    "molding_draft_min",
    "molding_rib_ratio",
    "molding_boss_wall_ratio",
    "mold_wall_uniformity_and_taper",
    "mold_rib_geometry",
    "mold_gusset_thickness",
    "mold_boss_od_and_isolation",
    "mold_corner_radii",
    "mold_depth_draft_min",
    "mold_textured_and_shutoff_draft",
    "thermoform_draw_ratio",
    "thermoform_draft_min",
    "thermoform_corner_radius_min",
];

const SCHEMA: &str = r#"part wall {
  in material: text
  in thickness: length
}

part molded_face {
  in vertical: flag
  in draft_deg: number
}

part rib {
  in thickness: length
  in wall_t: length
}

part boss {
  in wall_t: length
  in parent_wall_t: length
}

part wall_transition {
  in process: text
  in t_thin: length
  in t_thick: length
  in taper_len: length
}

part molded_rib {
  in thickness: length
  in wall_t: length
  in height: length
  in spacing: length
  in base_fillet: length
  in draft_deg: number
}

part gusset {
  in thickness: length
  in wall_t: length
  in fillet_r: length
}

part molded_boss {
  in screw_id: length
  in od: length
  in draft_out_deg: number
  in draft_in_deg: number
  in merged_with_outer_wall: flag
}

part molded_corner {
  in wall_t: length
  in r_in: length
  in r_out: length
}

part molded_draw_face {
  in vertical: flag
  in draw_depth: length
  in draft_deg: number
}

part textured_face {
  in textured: flag
  in shutoff: flag
  in texture_depth: length
  in draft_deg: number
}

part thermoform_part {
  in areal_draw_ratio: number
  in depth: length
  in min_opening_width: length
}

part thermoform_face {
  in male_mold: flag
  in draft_deg: number
}

part thermoform_corner {
  in sheet_t: length
  in radius: length
}
"#;

#[test]
fn mold_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part mold_good {{
  w_abs = wall {{ material = "ABS", thickness = 2.0 mm }}
  w_pa = wall {{ material = "PA", thickness = 1.5 mm }}
  w_pc = wall {{ material = "PC", thickness = 2.5 mm }}
  w_pom = wall {{ material = "POM", thickness = 1.8 mm }}
  w_gen = wall {{ material = "polymer", thickness = 2.5 mm }}
  side = molded_face {{ vertical = true, draft_deg = 2.0 }}
  stiff = rib {{ thickness = 1.0 mm, wall_t = 2.0 mm }}
  standoff = boss {{ wall_t = 1.0 mm, parent_wall_t = 2.0 mm }}
  step = wall_transition {{ process = "injection_mold", t_thin = 1.8 mm, t_thick = 2.5 mm, taper_len = 4.0 mm }}
  mrib = molded_rib {{ thickness = 1.0 mm, wall_t = 2.0 mm, height = 5.0 mm, spacing = 6.0 mm, base_fillet = 0.75 mm, draft_deg = 1.0 }}
  gus = gusset {{ thickness = 1.2 mm, wall_t = 2.0 mm, fillet_r = 0.5 mm }}
  mboss = molded_boss {{ screw_id = 3.0 mm, od = 6.6 mm, draft_out_deg = 1.0, draft_in_deg = 0.5, merged_with_outer_wall = false }}
  mcorn = molded_corner {{ wall_t = 2.0 mm, r_in = 1.0 mm, r_out = 3.0 mm }}
  mdraw = molded_draw_face {{ vertical = true, draw_depth = 50.8 mm, draft_deg = 2.5 }}
  mtex = textured_face {{ textured = true, shutoff = false, texture_depth = 0.050 mm, draft_deg = 3.5 }}
  tf_p = thermoform_part {{ areal_draw_ratio = 2.2, depth = 40 mm, min_opening_width = 60 mm }}
  tf_f = thermoform_face {{ male_mold = true, draft_deg = 6.0 }}
  tf_c = thermoform_corner {{ sheet_t = 2.0 mm, radius = 5.0 mm }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part mold_bad {{
  w_abs = wall {{ material = "ABS", thickness = 0.8 mm }}
  w_pa = wall {{ material = "PA", thickness = 3.5 mm }}
  w_pc = wall {{ material = "PC", thickness = 0.7 mm }}
  w_pom = wall {{ material = "POM", thickness = 4.0 mm }}
  w_gen = wall {{ material = "polymer", thickness = 5.5 mm }}
  side = molded_face {{ vertical = true, draft_deg = 0.1 }}
  stiff = rib {{ thickness = 1.8 mm, wall_t = 2.0 mm }}
  standoff = boss {{ wall_t = 1.6 mm, parent_wall_t = 2.0 mm }}
  step = wall_transition {{ process = "injection_mold", t_thin = 1.0 mm, t_thick = 3.0 mm, taper_len = 2.0 mm }}
  mrib = molded_rib {{ thickness = 1.6 mm, wall_t = 2.0 mm, height = 9.0 mm, spacing = 3.0 mm, base_fillet = 0.2 mm, draft_deg = 0.1 }}
  gus = gusset {{ thickness = 1.8 mm, wall_t = 2.0 mm, fillet_r = 0 mm }}
  mboss = molded_boss {{ screw_id = 3.0 mm, od = 9.0 mm, draft_out_deg = 0.2, draft_in_deg = 0.1, merged_with_outer_wall = true }}
  mcorn = molded_corner {{ wall_t = 2.0 mm, r_in = 0.4 mm, r_out = 1.0 mm }}
  mdraw = molded_draw_face {{ vertical = true, draw_depth = 50.8 mm, draft_deg = 1.0 }}
  mtex = textured_face {{ textured = true, shutoff = false, texture_depth = 0.050 mm, draft_deg = 2.0 }}
  tf_p = thermoform_part {{ areal_draw_ratio = 4.5, depth = 80 mm, min_opening_width = 50 mm }}
  tf_f = thermoform_face {{ male_mold = true, draft_deg = 2.0 }}
  tf_c = thermoform_corner {{ sheet_t = 2.0 mm, radius = 2.0 mm }}
}}
"#
    );

    assert_pack_good_and_bad("mold_deep", "std/dfm_mold.arql", &good, &bad, &RULES);
}
