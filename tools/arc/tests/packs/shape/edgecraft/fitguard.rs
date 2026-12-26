use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part fitg_hub_chamfer { in r_shaft_max_mm: number
 in c_bore_mm: number
 in chamfer_angle_deg: number }
part fitg_press_leadin { in fit_class: text
 in lead_in_angle_deg: number
 in axial_len_mm: number
 in thermal_shrink: flag }
part fitg_lip_shaft_chamfer { in d2_mm: number
 in angle_deg: number
 in burr_mm: number
 in c_mm: number }
part fitg_lip_counterface { in ra_um: number
 in rz_um: number
 in plunge_ground_no_lead: flag
 in hardness_hrc: number }
part fitg_lip_housing { in d2_mm: number
 in bore_angle_deg: number
 in h_bore_mm: number
 in ra_bore_um: number }
part fitg_oring_gland { in gland_edge_r_mm: number
 in burr_mm: number
 in ra_base_um: number
 in dynamic: flag }
part fitg_bearing_rs { in r_a_max_mm: number
 in r_s_min_mm: number }
part fitg_chamfer_bracket { in r_s_min_mm: number
 in r_shaft_fillet_mm: number }
part fitg_abutment_dia { in d_shoulder_mm: number
 in d_a_min_mm: number
 in d_a_max_mm: number
 in d_housing_mm: number
 in d_big_a_min_mm: number
 in d_big_a_max_mm: number }
part fitg_din509_pick { in cyl_ground_only: flag
 in cyl_and_face_ground: flag
 in undercut_type: text }
part fitg_ext_thread_end { in chamfer_angle_deg: number
 in chamfer_len_mm: number
 in pitch_mm: number
 in end_dia_mm: number
 in d_minor_mm: number }
part fitg_tap_countersink { in included_angle_deg: number
 in d_cs_mm: number
 in d_nom_mm: number }
part fitg_sheet_bend { in t_mm: number
 in k_mat: number
 in r_in_mm: number
 in relief_w_mm: number
 in relief_d_mm: number }
"#;

#[test]
fn fitguard_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  f1 = fitg_hub_chamfer {{ r_shaft_max_mm = 2.0, c_bore_mm = 2.6, chamfer_angle_deg = 45 }}
  f2 = fitg_press_leadin {{ fit_class = "H7/s6", lead_in_angle_deg = 20, axial_len_mm = 1.0, thermal_shrink = true }}
  f3 = fitg_lip_shaft_chamfer {{ d2_mm = 40, angle_deg = 20, burr_mm = 0, c_mm = 2.0 }}
  f4 = fitg_lip_counterface {{ ra_um = 0.4, rz_um = 2.5, plunge_ground_no_lead = true, hardness_hrc = 55 }}
  f5 = fitg_lip_housing {{ d2_mm = 60, bore_angle_deg = 20, h_bore_mm = 0.8, ra_bore_um = 3.2 }}
  f7 = fitg_oring_gland {{ gland_edge_r_mm = 0.2, burr_mm = 0, ra_base_um = 1.2, dynamic = true }}
  f8 = fitg_bearing_rs {{ r_a_max_mm = 1.0, r_s_min_mm = 1.1 }}
  f9 = fitg_chamfer_bracket {{ r_s_min_mm = 2.1, r_shaft_fillet_mm = 2.0 }}
  f10 = fitg_abutment_dia {{ d_shoulder_mm = 56, d_a_min_mm = 55, d_a_max_mm = 58, d_housing_mm = 82, d_big_a_min_mm = 80, d_big_a_max_mm = 85 }}
  f11 = fitg_din509_pick {{ cyl_ground_only = true, cyl_and_face_ground = false, undercut_type = "E" }}
  f12 = fitg_ext_thread_end {{ chamfer_angle_deg = 45, chamfer_len_mm = 1.5, pitch_mm = 1.5, end_dia_mm = 8.0, d_minor_mm = 8.37 }}
  f13 = fitg_tap_countersink {{ included_angle_deg = 90, d_cs_mm = 10.8, d_nom_mm = 10 }}
  f14 = fitg_sheet_bend {{ t_mm = 2, k_mat = 1.0, r_in_mm = 2.0, relief_w_mm = 2.5, relief_d_mm = 5.0 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  f1 = fitg_hub_chamfer {{ r_shaft_max_mm = 2.0, c_bore_mm = 1.8, chamfer_angle_deg = 30 }}
  f2 = fitg_press_leadin {{ fit_class = "H7/s6", lead_in_angle_deg = 45, axial_len_mm = 2.5, thermal_shrink = false }}
  f3 = fitg_lip_shaft_chamfer {{ d2_mm = 40, angle_deg = 45, burr_mm = 0.2, c_mm = 0.4 }}
  f4 = fitg_lip_counterface {{ ra_um = 1.6, rz_um = 8.0, plunge_ground_no_lead = false, hardness_hrc = 35 }}
  f5 = fitg_lip_housing {{ d2_mm = 60, bore_angle_deg = 45, h_bore_mm = 0.2, ra_bore_um = 0.8 }}
  f7 = fitg_oring_gland {{ gland_edge_r_mm = 0.0, burr_mm = 0.1, ra_base_um = 3.2, dynamic = true }}
  f8 = fitg_bearing_rs {{ r_a_max_mm = 1.5, r_s_min_mm = 1.1 }}
  f9 = fitg_chamfer_bracket {{ r_s_min_mm = 2.1, r_shaft_fillet_mm = 2.5 }}
  f10 = fitg_abutment_dia {{ d_shoulder_mm = 52, d_a_min_mm = 55, d_a_max_mm = 58, d_housing_mm = 88, d_big_a_min_mm = 80, d_big_a_max_mm = 85 }}
  f11 = fitg_din509_pick {{ cyl_ground_only = false, cyl_and_face_ground = true, undercut_type = "E" }}
  f12 = fitg_ext_thread_end {{ chamfer_angle_deg = 30, chamfer_len_mm = 0.5, pitch_mm = 1.5, end_dia_mm = 9.0, d_minor_mm = 8.37 }}
  f13 = fitg_tap_countersink {{ included_angle_deg = 60, d_cs_mm = 10.0, d_nom_mm = 10 }}
  f14 = fitg_sheet_bend {{ t_mm = 2, k_mat = 1.0, r_in_mm = 1.0, relief_w_mm = 1.0, relief_d_mm = 2.0 }}
}}"#
    );
    assert_pack(
        "fitguard",
        "std/fitguard.arql",
        &good,
        &bad,
        &[
            "hub_sleeve_chamfer_ratio",
            "heavy_press_leadin_angle",
            "lip_seal_shaft_leadin",
            "lip_seal_counterface_spec",
            "lip_seal_housing_entry",
            "oring_gland_edge_finish",
            "bearing_fillet_below_rs",
            "bearing_chamfer_bracket_cap",
            "bearing_abutment_bounds",
            "din509_undercut_form_pick",
            "ext_thread_end_chamfer",
            "tapped_hole_countersink",
            "sheet_bend_radius_relief",
        ],
    );
}
