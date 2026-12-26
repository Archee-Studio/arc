use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part brg_db_arrangement { in l_backface_mm: number
  in a_mm: number
  in h_o_mm: number }
part brg_df_arrangement { in l_frontface_mm: number
  in a_mm: number
  in h_x_mm: number }
part trb_apex_offset { in alpha_deg: number
  in t_mm: number
  in d_bore_mm: number
  in d_outer_mm: number
  in has_catalog_a: flag
  in catalog_a_mm: number
  in a_mm: number }
part brg_thermal_expansion { in l_span_mm: number
  in alpha_shaft_per_c: number
  in dt_shaft_c: number
  in alpha_housing_per_c: number
  in dt_housing_c: number
  in delta_l_mm: number }
part brg_span_arrangement { in l_span_mm: number
  in delta_l_mm: number
  in axial_clearance_mm: number
  in arrangement: text }
part brg_floating_seat { in s_float_avail_mm: number
  in delta_l_mm: number
  in bearing_type: text
  in housing_fit: text }
part acbb_thrust_orientation { in outer_high_shoulder_side: text
  in opposes_thrust_side: text
  in counterbore_carries_thrust: flag }
part trb_abutment_seat { in cone_large_rib_faces_thrust: flag
  in cup_backface_seated: flag
  in shaft_fillet_r_mm: number
  in r_max_mm: number }
part trb_induced_thrust { in f_r_n: number
  in alpha_deg: number
  in y_factor: number
  in e_factor: number
  in f_ai_n: number
  in has_opposing_bearing: flag }
part acbb_induced_thrust { in f_r_n: number
  in contact_angle_deg: number
  in f_ai_n: number
  in has_opposing_bearing: flag }
part brg_pair_equilibrium { in f_ai_a_n: number
  in f_ai_b_n: number
  in k_a_n: number
  in f_a_a_n: number
  in f_a_b_n: number }
part brg_tandem_set { in count: number
  in c_single_n: number
  in c0_single_n: number
  in c_set_n: number
  in c0_set_n: number
  in thrust_unidirectional: flag }
part brg_pair_setting { in high_rigidity_required: flag
  in mounted_setting_mm: number
  in max_gear_backlash_mm: number }
part brg_matched_clamp { in faces_matched_ground: flag
  in clamp_preload_faces: flag
  in spacer_parallelism_mm: number
  in it5_runout_mm: number }
"#;

#[test]
fn brgorient_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  o1 = brg_db_arrangement {{ l_backface_mm = 100, a_mm = 18, h_o_mm = 136 }}
  o2 = brg_df_arrangement {{ l_frontface_mm = 100, a_mm = 18, h_x_mm = 64 }}
  o3 = trb_apex_offset {{ alpha_deg = 15, t_mm = 20, d_bore_mm = 40, d_outer_mm = 80, has_catalog_a = true, catalog_a_mm = 18.5, a_mm = 18.5 }}
  o4 = brg_thermal_expansion {{ l_span_mm = 400, alpha_shaft_per_c = 0.0000115, dt_shaft_c = 20, alpha_housing_per_c = 0.0000105, dt_housing_c = 10, delta_l_mm = 0.05 }}
  o5 = brg_span_arrangement {{ l_span_mm = 450, delta_l_mm = 0.12, axial_clearance_mm = 0.08, arrangement = "locating_non_locating" }}
  o6 = brg_floating_seat {{ s_float_avail_mm = 1.5, delta_l_mm = 0.25, bearing_type = "NU", housing_fit = "K7" }}
  o7 = acbb_thrust_orientation {{ outer_high_shoulder_side = "left", opposes_thrust_side = "left", counterbore_carries_thrust = false }}
  o8 = trb_abutment_seat {{ cone_large_rib_faces_thrust = true, cup_backface_seated = true, shaft_fillet_r_mm = 1.0, r_max_mm = 1.5 }}
  o9 = trb_induced_thrust {{ f_r_n = 10000, alpha_deg = 15, y_factor = 1.49, e_factor = 0.40, f_ai_n = 3356, has_opposing_bearing = true }}
  o10 = acbb_induced_thrust {{ f_r_n = 5000, contact_angle_deg = 40, f_ai_n = 5700, has_opposing_bearing = true }}
  o11 = brg_pair_equilibrium {{ f_ai_a_n = 2000, f_ai_b_n = 3000, k_a_n = 2500, f_a_a_n = 2000, f_a_b_n = 4500 }}
  o12 = brg_tandem_set {{ count = 2, c_single_n = 50000, c0_single_n = 30000, c_set_n = 81000, c0_set_n = 60000, thrust_unidirectional = true }}
  o13 = brg_pair_setting {{ high_rigidity_required = true, mounted_setting_mm = -0.02, max_gear_backlash_mm = 0.10 }}
  o14 = brg_matched_clamp {{ faces_matched_ground = true, clamp_preload_faces = true, spacer_parallelism_mm = 0.006, it5_runout_mm = 0.011 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  o1 = brg_db_arrangement {{ l_backface_mm = 100, a_mm = 18, h_o_mm = 100 }}
  o2 = brg_df_arrangement {{ l_frontface_mm = 30, a_mm = 18, h_x_mm = -6 }}
  o3 = trb_apex_offset {{ alpha_deg = 15, t_mm = 20, d_bore_mm = 40, d_outer_mm = 80, has_catalog_a = true, catalog_a_mm = 18.5, a_mm = 15.0 }}
  o4 = brg_thermal_expansion {{ l_span_mm = 400, alpha_shaft_per_c = 0.0000115, dt_shaft_c = 20, alpha_housing_per_c = 0.0000105, dt_housing_c = 10, delta_l_mm = 0.25 }}
  o5 = brg_span_arrangement {{ l_span_mm = 450, delta_l_mm = 0.12, axial_clearance_mm = 0.08, arrangement = "cross_located" }}
  o6 = brg_floating_seat {{ s_float_avail_mm = 0.3, delta_l_mm = 0.25, bearing_type = "DGBB", housing_fit = "K7" }}
  o7 = acbb_thrust_orientation {{ outer_high_shoulder_side = "left", opposes_thrust_side = "right", counterbore_carries_thrust = true }}
  o8 = trb_abutment_seat {{ cone_large_rib_faces_thrust = false, cup_backface_seated = false, shaft_fillet_r_mm = 2.5, r_max_mm = 1.5 }}
  o9 = trb_induced_thrust {{ f_r_n = 10000, alpha_deg = 15, y_factor = 1.49, e_factor = 0.40, f_ai_n = 1000, has_opposing_bearing = false }}
  o10 = acbb_induced_thrust {{ f_r_n = 5000, contact_angle_deg = 40, f_ai_n = 3000, has_opposing_bearing = false }}
  o11 = brg_pair_equilibrium {{ f_ai_a_n = 2000, f_ai_b_n = 3000, k_a_n = 2500, f_a_a_n = 1500, f_a_b_n = 3000 }}
  o12 = brg_tandem_set {{ count = 2, c_single_n = 50000, c0_single_n = 30000, c_set_n = 100000, c0_set_n = 60000, thrust_unidirectional = false }}
  o13 = brg_pair_setting {{ high_rigidity_required = true, mounted_setting_mm = 0.05, max_gear_backlash_mm = 0.10 }}
  o14 = brg_matched_clamp {{ faces_matched_ground = false, clamp_preload_faces = false, spacer_parallelism_mm = 0.03, it5_runout_mm = 0.011 }}
}}"#
    );
    assert_pack(
        "brgorient",
        "std/brgorient.arql",
        &good,
        &bad,
        &[
            "brg_db_effective_spread",
            "brg_df_effective_spread",
            "trb_pressure_center_offset",
            "thermal_axial_expansion_diff",
            "locating_floating_split_req",
            "floating_bearing_axial_travel",
            "acbb_outer_shoulder_load_path",
            "trb_cone_cup_abutment",
            "trb_induced_axial_load",
            "acbb_induced_axial_load",
            "paired_axial_equilibrium",
            "tandem_dt_load_sharing",
            "db_worm_preload_or_endplay",
            "matched_pair_clamping",
        ],
    );
}
