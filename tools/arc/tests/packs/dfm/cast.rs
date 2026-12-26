use crate::dfm::{assert_pack_good_and_bad, verify_loaded};

const RULES: [&str; 24] = [
    "zinc_diecast_wall_min",
    "sand_cast_wall_min",
    "sand_cast_internal_fillet_min",
    "sand_cast_external_radius",
    "cast_adjacent_wall_ratio",
    "cast_wall_transition_taper",
    "sand_cast_interior_wall_ratio",
    "cast_no_uncored_x_junction",
    "cast_t_junction_rules",
    "cast_rib_proportions",
    "sand_cast_draft_min",
    "sand_cast_core_and_pocket",
    "cast_machining_allowance_rma",
    "cast_iso8062_dctg_capable",
    "die_cast_wall_band",
    "die_cast_fillet_min",
    "die_cast_draft_min",
    "die_cast_core_pin_ld",
    "investment_cast_limits",
    "cast_boss_spotface_min",
    "cast_housing_wall_and_sump",
    "solid_heavy_disc",
    "cast_bolt_boss_ratio",
    "cast_iron_dctg_ma",
];

const SCHEMA: &str = r#"part wall {
  in process: text
  in thickness: length
}

part cast_wall {
  in process: text
  in alloy: text
  in t: length
}

part cast_fillet {
  in process: text
  in internal: flag
  in radius: length
  in wall_t: length
}

part cast_corner {
  in process: text
  in r_int: length
  in r_ext: length
  in wall_t: length
}

part cast_transition {
  in process: text
  in t_thin: length
  in t_thick: length
  in taper_length: length
  in blend_r: length
}

part cast_interior_wall {
  in process: text
  in t: length
  in exterior_wall_t: length
}

part cast_junction {
  in kind: text
  in wall_t: length
  in stagger_offset: length
  in cored_hole_d: length
}

part cast_t_junction {
  in kind: text
  in t1: length
  in t2: length
  in slope_deg: number
}

part cast_rib {
  in thickness: length
  in wall_t: length
  in spacing: length
}

part cast_face {
  in process: text
  in parallel_to_draw: flag
  in internal: flag
  in draft_deg: number
}

part cast_core {
  in process: text
  in d: length
  in wall_t: length
  in in_drag: flag
  in depth: length
  in width: length
}

part cast_machined_face {
  in process: text
  in stock: length
}

part cast_part {
  in process: text
  in dctg: number
}

part die_cast_face {
  in alloy: text
  in parallel_to_draw: flag
  in internal: flag
  in draft_deg: number
}

part die_cast_core {
  in d: length
  in depth: length
}

part cast_feature {
  in process: text
  in wall_t: length
  in fillet_r: length
  in hole_d: length
  in blind: flag
  in hole_depth: length
}

part cast_boss {
  in bolt_d: length
  in spotface_d: length
  in wrench_c1: length
  in edge_c2: length
}

part cast_housing {
  in base_wall: length
  in flange_t: length
  in rib_t: length
  in sump_clearance: length
}

part disc_blank {
  in d: length
  in width: length
  in solid: flag
  in webbed: flag
}

part cast_bolt_boss {
  in d_bolt_mm: number
  in d_boss_mm: number
  in tied_to_wall_or_rib: flag
}

part cast_iron_tolerance {
  in dctg_grade: number
  in ma_mm: number
}
"#;

#[test]
fn cast_pack_covers_all_rules_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part housing_good {{
  zn = wall {{ process = "zinc_die_cast", thickness = 0.8 mm }}
  sand_w = cast_wall {{ process = "sand_cast", alloy = "steel", t = 8 mm }}
  die_w = cast_wall {{ process = "die_cast", alloy = "aluminum", t = 2.5 mm }}
  sand_f = cast_fillet {{ process = "sand_cast", internal = true, radius = 5 mm, wall_t = 8 mm }}
  die_f = cast_fillet {{ process = "die_cast", internal = true, radius = 3 mm, wall_t = 2.5 mm }}
  corner = cast_corner {{ process = "sand_cast", r_int = 5 mm, r_ext = 13 mm, wall_t = 8 mm }}
  trans = cast_transition {{ process = "sand_cast", t_thin = 6 mm, t_thick = 10 mm, taper_length = 20 mm, blend_r = 10 mm }}
  inner = cast_interior_wall {{ process = "sand_cast", t = 6 mm, exterior_wall_t = 8 mm }}
  xjunc = cast_junction {{ kind = "X", wall_t = 8 mm, stagger_offset = 28 mm, cored_hole_d = 0 mm }}
  tjunc = cast_t_junction {{ kind = "T", t1 = 8 mm, t2 = 14 mm, slope_deg = 12 }}
  rib = cast_rib {{ thickness = 6 mm, wall_t = 8 mm, spacing = 48 mm }}
  face = cast_face {{ process = "sand_cast", parallel_to_draw = true, internal = true, draft_deg = 2.5 }}
  core = cast_core {{ process = "sand_cast", d = 24 mm, wall_t = 8 mm, in_drag = true, depth = 30 mm, width = 25 mm }}
  mach = cast_machined_face {{ process = "sand_cast", stock = 3 mm }}
  tol = cast_part {{ process = "sand_cast", dctg = 10 }}
  dface = die_cast_face {{ alloy = "aluminum", parallel_to_draw = true, internal = false, draft_deg = 1.5 }}
  dcore = die_cast_core {{ d = 10 mm, depth = 35 mm }}
  inv = cast_feature {{ process = "investment_cast", wall_t = 2 mm, fillet_r = 1.5 mm, hole_d = 4 mm, blind = true, hole_depth = 10 mm }}
  boss = cast_boss {{ bolt_d = 10 mm, spotface_d = 25 mm, wrench_c1 = 18 mm, edge_c2 = 14 mm }}
  box = cast_housing {{ base_wall = 8 mm, flange_t = 14 mm, rib_t = 7 mm, sump_clearance = 40 mm }}
  disc = disc_blank {{ d = 320 mm, width = 80 mm, solid = false, webbed = true }}
  lug = cast_bolt_boss {{ d_bolt_mm = 12, d_boss_mm = 26, tied_to_wall_or_rib = true }}
  iron = cast_iron_tolerance {{ dctg_grade = 11, ma_mm = 4.0 }}
}}
"#
    );

    let bad = format!(
        r#"{SCHEMA}
part housing_bad {{
  zn = wall {{ process = "zinc_die_cast", thickness = 0.25 mm }}
  sand_w = cast_wall {{ process = "sand_cast", alloy = "steel", t = 4 mm }}
  die_w = cast_wall {{ process = "die_cast", alloy = "aluminum", t = 0.6 mm }}
  sand_f = cast_fillet {{ process = "sand_cast", internal = true, radius = 0 mm, wall_t = 8 mm }}
  die_f = cast_fillet {{ process = "die_cast", internal = true, radius = 1 mm, wall_t = 2.5 mm }}
  corner = cast_corner {{ process = "sand_cast", r_int = 5 mm, r_ext = 8 mm, wall_t = 8 mm }}
  trans = cast_transition {{ process = "sand_cast", t_thin = 6 mm, t_thick = 16 mm, taper_length = 10 mm, blend_r = 4 mm }}
  inner = cast_interior_wall {{ process = "sand_cast", t = 8 mm, exterior_wall_t = 8 mm }}
  xjunc = cast_junction {{ kind = "X", wall_t = 8 mm, stagger_offset = 4 mm, cored_hole_d = 10 mm }}
  tjunc = cast_t_junction {{ kind = "Y", t1 = 8 mm, t2 = 14 mm, slope_deg = 25 }}
  rib = cast_rib {{ thickness = 9 mm, wall_t = 8 mm, spacing = 20 mm }}
  face = cast_face {{ process = "sand_cast", parallel_to_draw = true, internal = true, draft_deg = 0.5 }}
  core = cast_core {{ process = "sand_cast", d = 12 mm, wall_t = 8 mm, in_drag = true, depth = 50 mm, width = 20 mm }}
  mach = cast_machined_face {{ process = "sand_cast", stock = 0.5 mm }}
  tol = cast_part {{ process = "sand_cast", dctg = 5 }}
  dface = die_cast_face {{ alloy = "aluminum", parallel_to_draw = true, internal = true, draft_deg = 1.0 }}
  dcore = die_cast_core {{ d = 10 mm, depth = 60 mm }}
  inv = cast_feature {{ process = "investment_cast", wall_t = 0.5 mm, fillet_r = 0.3 mm, hole_d = 1 mm, blind = true, hole_depth = 8 mm }}
  boss = cast_boss {{ bolt_d = 10 mm, spotface_d = 16 mm, wrench_c1 = 10 mm, edge_c2 = 8 mm }}
  box = cast_housing {{ base_wall = 5 mm, flange_t = 6 mm, rib_t = 9 mm, sump_clearance = 15 mm }}
  disc = disc_blank {{ d = 320 mm, width = 80 mm, solid = false, webbed = false }}
  lug = cast_bolt_boss {{ d_bolt_mm = 12, d_boss_mm = 20, tied_to_wall_or_rib = false }}
  iron = cast_iron_tolerance {{ dctg_grade = 15, ma_mm = 1.0 }}
}}
"#
    );

    assert_pack_good_and_bad("cast_deep", "std/dfm_cast.arql", &good, &bad, &RULES);
}

#[test]
fn sharp_ninety_degree_cast_corner_is_caught() {
    let body = r#"part cast_fillet {
  in process: text
  in internal: flag
  in radius: length
  in wall_t: length
}

part bracket {
  sharp = cast_fillet { process = "sand_cast", internal = true, radius = 0 mm, wall_t = 10 mm }
}
"#;
    let (_, failed, _) = verify_loaded("sharp_cast_corner", body, "std/dfm_cast.arql");
    assert_eq!(failed, vec!["sand_cast_internal_fillet_min"]);
}
