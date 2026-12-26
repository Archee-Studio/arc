use crate::dfm::assert_pack_good_and_bad;

const RULES: [&str; 16] = [
    "weld_aws_d11_min_fillet_leg",
    "weld_aws_d11_max_edge_fillet",
    "weld_min_length",
    "weld_dihedral_angle",
    "weld_corner_end_return",
    "weld_iso2553_throat_ratio",
    "weld_stitch_max_gap",
    "weld_iso5817_toe_and_convexity",
    "weld_iso5817_fitup_limits",
    "weld_iso9692_groove_prep",
    "weld_unequal_plate_taper",
    "forge_draft_min",
    "forge_web_thickness_min",
    "forge_rib_proportions",
    "forge_radii_min",
    "forge_stock_and_parting",
];

const SCHEMA: &str = r#"part weld_fillet {
  in leg: length
  in t_thin: length
  in t_base: length
  in length: length
  in intermittent: flag
  in dihedral_deg: number
}

part weld_edge_fillet {
  in leg: length
  in t_edge: length
}

part weld_corner_return {
  in leg: length
  in end_return: length
}

part weld_throat {
  in leg: length
  in throat: length
}

part weld_stitch {
  in load: text
  in t_thin: length
  in clear_gap: length
}

part weld_profile {
  in level: text
  in butt: flag
  in toe_deg: number
}

part weld_fitup {
  in t: length
  in level: text
  in root_gap: length
  in misalignment: length
}

part weld_butt {
  in full_penetration: flag
  in t: length
  in prep: text
  in groove_deg: number
}

part weld_butt_transition {
  in t_thick: length
  in t_thin: length
  in transition_length: length
}

part forged_face {
  in alloy: text
  in parallel_to_die_motion: flag
  in internal: flag
  in draft_deg: number
}

part forged_web {
  in alloy: text
  in thickness: length
}

part forged_rib {
  in height: length
  in thickness: length
  in web_t: length
}

part forged_corner {
  in alloy: text
  in fillet_r: length
  in corner_r: length
}

part forged_part {
  in machining_stock: length
  in parting_angle_deg: number
}
"#;

#[test]
fn weld_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part weld_good {{
  fil = weld_fillet {{ leg = 6 mm, t_thin = 10 mm, t_base = 16 mm, length = 50 mm, intermittent = true, dihedral_deg = 90 }}
  edge = weld_edge_fillet {{ leg = 6 mm, t_edge = 10 mm }}
  ret = weld_corner_return {{ leg = 6 mm, end_return = 14 mm }}
  thr = weld_throat {{ leg = 6 mm, throat = 4.3 mm }}
  st = weld_stitch {{ load = "compression", t_thin = 10 mm, clear_gap = 100 mm }}
  prof = weld_profile {{ level = "B", butt = false, toe_deg = 120 }}
  fit = weld_fitup {{ t = 12 mm, level = "B", root_gap = 1.5 mm, misalignment = 1.0 mm }}
  butt = weld_butt {{ full_penetration = true, t = 10 mm, prep = "single_v", groove_deg = 60 }}
  tran = weld_butt_transition {{ t_thick = 16 mm, t_thin = 10 mm, transition_length = 18 mm }}
  ff = forged_face {{ alloy = "steel", parallel_to_die_motion = true, internal = true, draft_deg = 8 }}
  fw = forged_web {{ alloy = "steel", thickness = 5 mm }}
  fr = forged_rib {{ height = 24 mm, thickness = 5 mm, web_t = 6 mm }}
  fc = forged_corner {{ alloy = "steel", fillet_r = 8 mm, corner_r = 2.5 mm }}
  fp = forged_part {{ machining_stock = 2.0 mm, parting_angle_deg = 30 }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part weld_bad {{
  fil = weld_fillet {{ leg = 3 mm, t_thin = 10 mm, t_base = 16 mm, length = 10 mm, intermittent = true, dihedral_deg = 45 }}
  edge = weld_edge_fillet {{ leg = 9 mm, t_edge = 10 mm }}
  ret = weld_corner_return {{ leg = 6 mm, end_return = 6 mm }}
  thr = weld_throat {{ leg = 6 mm, throat = 3.5 mm }}
  st = weld_stitch {{ load = "compression", t_thin = 10 mm, clear_gap = 180 mm }}
  prof = weld_profile {{ level = "B", butt = false, toe_deg = 95 }}
  fit = weld_fitup {{ t = 12 mm, level = "B", root_gap = 3.5 mm, misalignment = 2.5 mm }}
  butt = weld_butt {{ full_penetration = true, t = 10 mm, prep = "square", groove_deg = 0 }}
  tran = weld_butt_transition {{ t_thick = 16 mm, t_thin = 10 mm, transition_length = 8 mm }}
  ff = forged_face {{ alloy = "steel", parallel_to_die_motion = true, internal = true, draft_deg = 3 }}
  fw = forged_web {{ alloy = "steel", thickness = 2 mm }}
  fr = forged_rib {{ height = 40 mm, thickness = 6 mm, web_t = 4 mm }}
  fc = forged_corner {{ alloy = "steel", fillet_r = 3 mm, corner_r = 0.8 mm }}
  fp = forged_part {{ machining_stock = 0.5 mm, parting_angle_deg = 85 }}
}}
"#
    );

    assert_pack_good_and_bad("weld_deep", "std/dfm_weld.arql", &good, &bad, &RULES);
}
