use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part keystd_table { in shaft_d_mm: number
 in b_mm: number
 in h_mm: number
 in t1_mm: number
 in t2_mm: number }
part keystd_end_wall { in key_form: text
 in shaft_d_mm: number
 in end_wall_mm: number }
part keystd_open_end { in key_form: text
 in hub_axially_unretained: flag }
part keystd_length_hub { in l_hub_mm: number
 in l_key_mm: number }
part keystd_length_cap { in shaft_d_mm: number
 in l_key_mm: number }
part keystd_eff_length { in key_form: text
 in l_key_mm: number
 in b_mm: number
 in l_eff_mm: number }
part keystd_crushing { in torque_nm: number
 in d_mm: number
 in l_eff_mm: number
 in h_mm: number
 in t1_mm: number
 in allow_p_mpa: number }
part keystd_shear { in torque_nm: number
 in d_mm: number
 in l_eff_mm: number
 in b_mm: number
 in allow_tau_mpa: number }
part keystd_normal_tol { in key_tol: text
 in shaft_slot_tol: text
 in hub_slot_tol: text }
part keystd_special_tol { in reversing_or_shock: flag
 in axial_sliding: flag
 in shaft_slot_tol: text
 in hub_slot_tol: text }
part keystd_dual_key { in t_allow_1key_nm: number
 in t_allow_2keys_nm: number }
part keystd_top_gap { in h_mm: number
 in t1_mm: number
 in t2_mm: number }
part keystd_corner_clear { in r2_slot_max_mm: number
 in s_key_chamfer_min_mm: number }
part keystd_inspect { in d_mm: number
 in d_big_mm: number
 in t1_mm: number
 in t2_mm: number
 in shaft_check_mm: number
 in hub_check_mm: number
 in t_smooth_nm: number
 in t_shaft_derated_nm: number }
part key_size { in d: length
 in width: length
 in height: length
 in shaft_depth: length
 in hub_depth: length }
part key { in d: length
 in length: length
 in width: length
 in height: length
 in shaft_depth: length
 in hub_depth: length
 in proud: length
 size = key_size { d = d, width = width, height = height, shaft_depth = shaft_depth, hub_depth = hub_depth } }
"#;

#[test]
fn keystd_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  k1 = keystd_table {{ shaft_d_mm = 40, b_mm = 12, h_mm = 8, t1_mm = 5.0, t2_mm = 3.3 }}
  k2 = keystd_end_wall {{ key_form = "A", shaft_d_mm = 40, end_wall_mm = 5 }}
  k3 = keystd_open_end {{ key_form = "B", hub_axially_unretained = false }}
  k4 = keystd_length_hub {{ l_hub_mm = 60, l_key_mm = 50 }}
  k5 = keystd_length_cap {{ shaft_d_mm = 40, l_key_mm = 50 }}
  k6 = keystd_eff_length {{ key_form = "A", l_key_mm = 50, b_mm = 12, l_eff_mm = 38 }}
  k7 = keystd_crushing {{ torque_nm = 100, d_mm = 40, l_eff_mm = 50, h_mm = 8, t1_mm = 5, allow_p_mpa = 100 }}
  k8 = keystd_shear {{ torque_nm = 100, d_mm = 40, l_eff_mm = 50, b_mm = 12, allow_tau_mpa = 60 }}
  k9 = keystd_normal_tol {{ key_tol = "h9", shaft_slot_tol = "N9", hub_slot_tol = "JS9" }}
  k10 = keystd_special_tol {{ reversing_or_shock = true, axial_sliding = false, shaft_slot_tol = "P9", hub_slot_tol = "P9" }}
  k11 = keystd_dual_key {{ t_allow_1key_nm = 100, t_allow_2keys_nm = 150 }}
  k12 = keystd_top_gap {{ h_mm = 8, t1_mm = 5.0, t2_mm = 3.3 }}
  k13 = keystd_corner_clear {{ r2_slot_max_mm = 0.25, s_key_chamfer_min_mm = 0.4 }}
  k14 = keystd_inspect {{ d_mm = 40, d_big_mm = 40, t1_mm = 5.0, t2_mm = 3.3, shaft_check_mm = 35.0, hub_check_mm = 43.3, t_smooth_nm = 400, t_shaft_derated_nm = 300 }}
  k15 = key {{ d = 70 mm, length = 60 mm, width = 20 mm, height = 12 mm, shaft_depth = 7.5 mm, hub_depth = 4.9 mm, proud = 4.5 mm }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  k1 = keystd_table {{ shaft_d_mm = 40, b_mm = 10, h_mm = 8, t1_mm = 5.0, t2_mm = 3.3 }}
  k2 = keystd_end_wall {{ key_form = "A", shaft_d_mm = 40, end_wall_mm = 2 }}
  k3 = keystd_open_end {{ key_form = "B", hub_axially_unretained = true }}
  k4 = keystd_length_hub {{ l_hub_mm = 60, l_key_mm = 58 }}
  k5 = keystd_length_cap {{ shaft_d_mm = 40, l_key_mm = 70 }}
  k6 = keystd_eff_length {{ key_form = "A", l_key_mm = 50, b_mm = 12, l_eff_mm = 50 }}
  k7 = keystd_crushing {{ torque_nm = 500, d_mm = 40, l_eff_mm = 50, h_mm = 8, t1_mm = 5, allow_p_mpa = 100 }}
  k8 = keystd_shear {{ torque_nm = 1000, d_mm = 40, l_eff_mm = 50, b_mm = 12, allow_tau_mpa = 60 }}
  k9 = keystd_normal_tol {{ key_tol = "h9", shaft_slot_tol = "H9", hub_slot_tol = "D10" }}
  k10 = keystd_special_tol {{ reversing_or_shock = true, axial_sliding = false, shaft_slot_tol = "N9", hub_slot_tol = "JS9" }}
  k11 = keystd_dual_key {{ t_allow_1key_nm = 100, t_allow_2keys_nm = 200 }}
  k12 = keystd_top_gap {{ h_mm = 8, t1_mm = 4.7, t2_mm = 3.3 }}
  k13 = keystd_corner_clear {{ r2_slot_max_mm = 0.5, s_key_chamfer_min_mm = 0.4 }}
  k14 = keystd_inspect {{ d_mm = 40, d_big_mm = 40, t1_mm = 5.0, t2_mm = 3.3, shaft_check_mm = 35.0, hub_check_mm = 43.3, t_smooth_nm = 400, t_shaft_derated_nm = 380 }}
  k15 = key {{ d = 70 mm, length = 60 mm, width = 28 mm, height = 16 mm, shaft_depth = 10.0 mm, hub_depth = 6.4 mm, proud = 6.0 mm }}
}}"#
    );
    assert_pack(
        "keystd",
        "std/keystd.arql",
        &good,
        &bad,
        &[
            "din6885_key_table_lookup",
            "keyway_form_a_end_wall",
            "keyway_open_end_retention",
            "key_length_hub_ratio",
            "key_length_diameter_cap",
            "key_effective_length_deduct",
            "key_flank_crushing_check",
            "key_pure_shear_check",
            "key_normal_fit_tolerances",
            "key_special_fit_selection",
            "dual_key_derating_factor",
            "key_top_radial_clearance",
            "keyway_r2_clears_chamfer",
            "keyway_inspection_derating",
            "din6885_key_size_section",
            "din6885_key_part_section",
        ],
    );
}
