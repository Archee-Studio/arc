use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part edge_shaft_fillet { in d_small_mm: number
 in r_fillet_mm: number
 in kt_bending: number }
part edge_shaft_torsion { in d_small_mm: number
 in r_fillet_mm: number
 in a_t: number
 in b_t: number
 in kts_torsion: number }
part edge_internal_stress { in internal_stress_bearing: flag
 in edge_type: text
 in a_mm: number
 in rho_mm: number
 in kt_ellipse: number }
part edge_cast_wall { in t_wall_mm: number
 in r_int_mm: number
 in r_ext_mm: number
 in structural_load: flag
 in gasket_mating_face: flag }
part edge_pocket_corner { in r_tool_mm: number
 in d_endmill_mm: number
 in r_corner_mm: number }
part edge_pocket_depth { in h_pocket_mm: number
 in r_corner_mm: number
 in d_endmill_mm: number
 in extended_reach: flag }
part edge_turned_end { in feature_role: text
 in edge_type: text
 in general_entry: flag
 in angle_deg: number }
part edge_bore_clearance { in c_bore_mm: number
 in r_shaft_fillet_max_mm: number }
part edge_flat_economy { in external_flat_edge: flag
 in fatigue_critical: flag
 in ergonomic_grip: flag
 in aero_flow: flag
 in edge_type: text }
part edge_pocket_floor { in sharp_flush_insert: flag
 in has_relief_undercut: flag
 in flat_endmill: flag
 in floor_fillet_mm: number }
part edge_burr_minus { in edge_deviation_mm: number
 in max_burr_mm: number }
part edge_nonfunc_plus { in non_functional_edge: flag
 in edge_deviation_mm: number }
part edge_drawing_std { in drawing_standard: text }
part edge_pocket_relief { in sharp_square_insert: flag
 in relief_type: text
 in relief_dia_mm: number
 in d_endmill_mm: number
 in r_corner_mm: number }
"#;

#[test]
fn edgecraft_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  e1 = edge_shaft_fillet {{ d_small_mm = 40, r_fillet_mm = 3.2, kt_bending = 1.65 }}
  e2 = edge_shaft_torsion {{ d_small_mm = 40, r_fillet_mm = 4.0, a_t = 0.9, b_t = -0.2, kts_torsion = 1.43 }}
  e3 = edge_internal_stress {{ internal_stress_bearing = true, edge_type = "fillet", a_mm = 4, rho_mm = 4, kt_ellipse = 3.0 }}
  e4 = edge_cast_wall {{ t_wall_mm = 10, r_int_mm = 4, r_ext_mm = 14, structural_load = false, gasket_mating_face = false }}
  e5 = edge_pocket_corner {{ r_tool_mm = 5, d_endmill_mm = 10, r_corner_mm = 6.0 }}
  e6 = edge_pocket_depth {{ h_pocket_mm = 20, r_corner_mm = 5, d_endmill_mm = 10, extended_reach = false }}
  e7 = edge_turned_end {{ feature_role = "shaft_end", edge_type = "chamfer", general_entry = true, angle_deg = 45 }}
  e8 = edge_bore_clearance {{ c_bore_mm = 2.0, r_shaft_fillet_max_mm = 1.5 }}
  e9 = edge_flat_economy {{ external_flat_edge = true, fatigue_critical = false, ergonomic_grip = false, aero_flow = false, edge_type = "chamfer_45deg" }}
  e10 = edge_pocket_floor {{ sharp_flush_insert = false, has_relief_undercut = false, flat_endmill = false, floor_fillet_mm = 1.0 }}
  e11 = edge_burr_minus {{ edge_deviation_mm = -0.3, max_burr_mm = 0.0 }}
  e12 = edge_nonfunc_plus {{ non_functional_edge = true, edge_deviation_mm = 0.2 }}
  e13 = edge_drawing_std {{ drawing_standard = "ISO 13715" }}
  e14 = edge_pocket_relief {{ sharp_square_insert = true, relief_type = "dog_bone", relief_dia_mm = 6, d_endmill_mm = 6, r_corner_mm = 3 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  e1 = edge_shaft_fillet {{ d_small_mm = 40, r_fillet_mm = 0.8, kt_bending = 2.4 }}
  e2 = edge_shaft_torsion {{ d_small_mm = 40, r_fillet_mm = 4.0, a_t = 0.9, b_t = -0.2, kts_torsion = 1.9 }}
  e3 = edge_internal_stress {{ internal_stress_bearing = true, edge_type = "chamfer", a_mm = 4, rho_mm = 0, kt_ellipse = 3.0 }}
  e4 = edge_cast_wall {{ t_wall_mm = 10, r_int_mm = 4, r_ext_mm = 5, structural_load = false, gasket_mating_face = true }}
  e5 = edge_pocket_corner {{ r_tool_mm = 5, d_endmill_mm = 10, r_corner_mm = 5.0 }}
  e6 = edge_pocket_depth {{ h_pocket_mm = 40, r_corner_mm = 5, d_endmill_mm = 10, extended_reach = false }}
  e7 = edge_turned_end {{ feature_role = "shaft_end", edge_type = "fillet", general_entry = true, angle_deg = 30 }}
  e8 = edge_bore_clearance {{ c_bore_mm = 1.2, r_shaft_fillet_max_mm = 1.5 }}
  e9 = edge_flat_economy {{ external_flat_edge = true, fatigue_critical = false, ergonomic_grip = false, aero_flow = false, edge_type = "fillet" }}
  e10 = edge_pocket_floor {{ sharp_flush_insert = false, has_relief_undercut = false, flat_endmill = false, floor_fillet_mm = 0.0 }}
  e11 = edge_burr_minus {{ edge_deviation_mm = -0.1, max_burr_mm = 0.1 }}
  e12 = edge_nonfunc_plus {{ non_functional_edge = true, edge_deviation_mm = 0.8 }}
  e13 = edge_drawing_std {{ drawing_standard = "DIN 6784" }}
  e14 = edge_pocket_relief {{ sharp_square_insert = false, relief_type = "none", relief_dia_mm = 0, d_endmill_mm = 6, r_corner_mm = 2.7 }}
}}"#
    );
    assert_pack(
        "edgecraft",
        "std/edgecraft.arql",
        &good,
        &bad,
        &[
            "stepped_shaft_fillet_ratio",
            "stepped_shaft_torsion_kts",
            "internal_corner_singularity",
            "cast_fillet_gasket_face",
            "pocket_corner_tool_oversize",
            "pocket_depth_slenderness",
            "external_end_chamfer_rule",
            "hub_chamfer_clears_fillet",
            "flat_face_chamfer_economy",
            "pocket_floor_bullnose",
            "iso13715_minus_edge_limit",
            "iso13715_plus_edge_limit",
            "din6784_to_iso13715",
            "pocket_relief_insert_std",
        ],
    );
}
