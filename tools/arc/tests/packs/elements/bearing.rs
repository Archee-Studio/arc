use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part bearing_abutment { in r_s_min_mm: number
  in r_a_mm: number
  in r_b_mm: number
  in d_bore_mm: number
  in d_a_mm: number
  in d_a_min_mm: number
  in housing_d_a_mm: number
  in housing_d_a_max_mm: number
  in shoulder_angle_deg: number
  in r_shaft_required_mm: number
  in has_din509_undercut: flag
  in has_chamfered_spacer: flag }
part bearing_chamfer { in r_s_min_mm: number
  in dia_mm: number
  in r_1_mm: number
  in r_2_mm: number }
part bearing_seat_fit { in load_condition: text
  in load_duty: text
  in fit_class: text }
part bearing_housing_fit { in load_condition: text
  in arrangement: text
  in fit_class: text }
part bearing_hollow_seat { in d_inner_mm: number
  in d_outer_mm: number
  in interference_grade_step_up: number }
part bearing_arrangement { in span_mm: number
  in delta_t_k: number
  in tol_axial_stack_mm: number
  in locating_count: number
  in s_avail_mm: number }
part ext_retaining_ring { in d1_mm: number
  in d2_mm: number
  in m_mm: number
  in t_mm: number
  in d2_tol: text
  in m_tol: text }
part int_retaining_ring { in d1_mm: number
  in d2_mm: number
  in m_mm: number
  in t_mm: number
  in d2_tol: text
  in m_tol: text }
part retaining_ring_groove { in t_mm: number
  in s_mm: number
  in n_margin_mm: number
  in r_load_side_mm: number }
part parallel_key_seat { in d_shaft_mm: number
  in b_mm: number
  in h_mm: number
  in t1_mm: number
  in t2_mm: number
  in r_fillet_mm: number
  in shaft_bottom_mm: number
  in hub_bottom_mm: number }
part parallel_key_design { in d_shaft_mm: number
  in l_hub_mm: number
  in t1_mm: number
  in t2_mm: number
  in h_mm: number
  in key_len_mm: number
  in slot_type: text
  in key_form: text
  in key_width_tol: text
  in hub_fit: text
  in slot_tol: text }
part bearing_locknut { in km_size: text
  in shaft_thread_tol: text
  in bearing_chamfer_od_mm: number
  in inner_ring_od_mm: number
  in clamp_d1_mm: number
  in nut_width_b_mm: number
  in od_d3_mm: number }
part involute_spline { in module_mm: number
  in pressure_angle_deg: number
  in centering: text
  in od_hub_mm: number
  in d_root_hub_mm: number
  in hub_fit: text
  in shaft_fit: text }
"#;

#[test]
fn bearing_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  ab = bearing_abutment {{ r_s_min_mm = 0.6, r_a_mm = 0.5, r_b_mm = 0.6, d_bore_mm = 10, d_a_mm = 14.2, d_a_min_mm = 14.2, housing_d_a_mm = 25, housing_d_a_max_mm = 26, shoulder_angle_deg = 90, r_shaft_required_mm = 1.0, has_din509_undercut = true, has_chamfered_spacer = false }}
  ch = bearing_chamfer {{ r_s_min_mm = 1.5, dia_mm = 100, r_1_mm = 2.0, r_2_mm = 3.5 }}
  sf = bearing_seat_fit {{ load_condition = "rotating_inner_ring", load_duty = "normal_heavy", fit_class = "k5" }}
  hf = bearing_housing_fit {{ load_condition = "stationary_outer_ring", arrangement = "non_locating", fit_class = "H7" }}
  hs = bearing_hollow_seat {{ d_inner_mm = 30, d_outer_mm = 50, interference_grade_step_up = 1 }}
  ar = bearing_arrangement {{ span_mm = 500, delta_t_k = 50, tol_axial_stack_mm = 0.2, locating_count = 1, s_avail_mm = 0.6 }}
  er = ext_retaining_ring {{ d1_mm = 35, d2_mm = 33.0, m_mm = 1.6, t_mm = 1.0, d2_tol = "h11", m_tol = "H13" }}
  ir = int_retaining_ring {{ d1_mm = 50, d2_mm = 53.0, m_mm = 2.15, t_mm = 1.5, d2_tol = "H11", m_tol = "H13" }}
  rg = retaining_ring_groove {{ t_mm = 1.0, s_mm = 1.5, n_margin_mm = 3.5, r_load_side_mm = 0.1 }}
  pk = parallel_key_seat {{ d_shaft_mm = 45, b_mm = 14, h_mm = 9, t1_mm = 5.5, t2_mm = 3.8, r_fillet_mm = 0.3, shaft_bottom_mm = 39.5, hub_bottom_mm = 48.8 }}
  kd = parallel_key_design {{ d_shaft_mm = 45, l_hub_mm = 70, t1_mm = 5.5, t2_mm = 3.8, h_mm = 9, key_len_mm = 56, slot_type = "blind_end_milled", key_form = "A", key_width_tol = "h9", hub_fit = "fixed", slot_tol = "P9" }}
  ln = bearing_locknut {{ km_size = "KM6", shaft_thread_tol = "6g", bearing_chamfer_od_mm = 34, inner_ring_od_mm = 40, clamp_d1_mm = 38, nut_width_b_mm = 7, od_d3_mm = 45 }}
  sp = involute_spline {{ module_mm = 2.0, pressure_angle_deg = 30, centering = "flank", od_hub_mm = 48, d_root_hub_mm = 40, hub_fit = "9H", shaft_fit = "8f" }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  ab = bearing_abutment {{ r_s_min_mm = 0.6, r_a_mm = 1.0, r_b_mm = 0.8, d_bore_mm = 10, d_a_mm = 11.0, d_a_min_mm = 14.2, housing_d_a_mm = 28, housing_d_a_max_mm = 26, shoulder_angle_deg = 85, r_shaft_required_mm = 1.0, has_din509_undercut = false, has_chamfered_spacer = false }}
  ch = bearing_chamfer {{ r_s_min_mm = 1.5, dia_mm = 100, r_1_mm = 2.8, r_2_mm = 4.5 }}
  sf = bearing_seat_fit {{ load_condition = "rotating_inner_ring", load_duty = "normal_heavy", fit_class = "g6" }}
  hf = bearing_housing_fit {{ load_condition = "stationary_outer_ring", arrangement = "non_locating", fit_class = "K7" }}
  hs = bearing_hollow_seat {{ d_inner_mm = 30, d_outer_mm = 50, interference_grade_step_up = 0 }}
  ar = bearing_arrangement {{ span_mm = 500, delta_t_k = 50, tol_axial_stack_mm = 0.2, locating_count = 2, s_avail_mm = 0.2 }}
  er = ext_retaining_ring {{ d1_mm = 35, d2_mm = 33.5, m_mm = 1.4, t_mm = 1.0, d2_tol = "h12", m_tol = "H12" }}
  ir = int_retaining_ring {{ d1_mm = 50, d2_mm = 55.0, m_mm = 2.15, t_mm = 1.5, d2_tol = "H11", m_tol = "H13" }}
  rg = retaining_ring_groove {{ t_mm = 1.0, s_mm = 1.5, n_margin_mm = 2.0, r_load_side_mm = 0.3 }}
  pk = parallel_key_seat {{ d_shaft_mm = 45, b_mm = 12, h_mm = 8, t1_mm = 5.0, t2_mm = 3.3, r_fillet_mm = 0.8, shaft_bottom_mm = 40.0, hub_bottom_mm = 49.0 }}
  kd = parallel_key_design {{ d_shaft_mm = 45, l_hub_mm = 50, t1_mm = 5.0, t2_mm = 3.5, h_mm = 9, key_len_mm = 55, slot_type = "blind_end_milled", key_form = "B", key_width_tol = "h11", hub_fit = "fixed", slot_tol = "JS9" }}
  ln = bearing_locknut {{ km_size = "KM6", shaft_thread_tol = "6h", bearing_chamfer_od_mm = 39, inner_ring_od_mm = 40, clamp_d1_mm = 38, nut_width_b_mm = 6, od_d3_mm = 44 }}
  sp = involute_spline {{ module_mm = 2.2, pressure_angle_deg = 20, centering = "major", od_hub_mm = 44, d_root_hub_mm = 40, hub_fit = "7H", shaft_fit = "7g" }}
}}"#
    );
    assert_pack(
        "bearing",
        "std/bearing.arql",
        &good,
        &bad,
        &[
            "bearing_abutment_fillet_max",
            "bearing_chamfer_envelope",
            "bearing_abutment_shoulder_height",
            "bearing_shoulder_squareness_relief",
            "bearing_rotating_inner_ring_fit",
            "bearing_stationary_outer_ring_fit",
            "bearing_hollow_shaft_fit_stepup",
            "bearing_non_locating_axial_float",
            "retaining_ring_ext_din471",
            "retaining_ring_int_din472",
            "retaining_ring_groove_margin",
            "parallel_key_din6885_dims",
            "parallel_key_clearance_length",
            "bearing_locknut_din981",
            "involute_spline_din5480",
        ],
    );
}
