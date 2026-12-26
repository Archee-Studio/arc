use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part brg_op_clearance { in delta0_um: number
  in delta_f_um: number
  in delta_t_um: number
  in delta_op_um: number }
part brg_fit_reduction { in eff_int_shaft_um: number
  in eff_int_housing_um: number
  in f_inner: number
  in f_outer: number
  in solid_steel_shaft: flag
  in delta_f_um: number }
part brg_thermal_clearance { in d_raceway_mm: number
  in dt_c: number
  in delta_t_um: number }
part brg_clearance_class { in clearance_class: text
  in delta0_cn_min_um: number
  in delta_f_um: number
  in delta_t_um: number }
part roller_misalignment { in kind: text
  in misalignment_arcmin: number }
part dgbb_misalignment { in normal_tight_load: flag
  in misalignment_arcmin: number }
part acbb_pair_misalignment { in arrangement: text
  in misalignment_arcmin: number }
part srb_misalignment { in contact_sealed: flag
  in misalignment_deg: number }
part brg_shaft_fit { in load_class: text
  in shaft_tol: text }
part brg_housing_fit { in load_state: text
  in housing_tol: text }
part brg_seat_geometry { in shaft_it_grade: number
  in shaft_shoulder_it_grade: number
  in housing_it_grade: number
  in housing_shoulder_it_grade: number
  in shaft_ra_um: number }
part brg_hoop_stress { in d_outer_mm: number
  in d_inner_mm: number
  in sigma_hoop_mpa: number
  in compliance_checked: flag }
part brg_grease_fill { in speed_regime: text
  in fill_pct: number }
part brg_oil_bath_level { in oil_level_mm: number
  in lowest_element_center_mm: number
  in tol_mm: number
  in high_speed: flag }
"#;

#[test]
fn brgmount_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  m1 = brg_op_clearance {{ delta0_um = 40, delta_f_um = 16, delta_t_um = 10, delta_op_um = 14 }}
  m2 = brg_fit_reduction {{ eff_int_shaft_um = 20, eff_int_housing_um = 0, f_inner = 0.8, f_outer = 0.7, solid_steel_shaft = true, delta_f_um = 16 }}
  m3 = brg_thermal_clearance {{ d_raceway_mm = 100, dt_c = 10, delta_t_um = 11.5 }}
  m4 = brg_clearance_class {{ clearance_class = "C3", delta0_cn_min_um = 20, delta_f_um = 15, delta_t_um = 10 }}
  m5 = roller_misalignment {{ kind = "trb", misalignment_arcmin = 2.0 }}
  m6 = dgbb_misalignment {{ normal_tight_load = true, misalignment_arcmin = 1.5 }}
  m7 = acbb_pair_misalignment {{ arrangement = "DB", misalignment_arcmin = 1.5 }}
  m8 = srb_misalignment {{ contact_sealed = false, misalignment_deg = 1.5 }}
  m9 = brg_shaft_fit {{ load_class = "normal_heavy", shaft_tol = "m6" }}
  m10 = brg_housing_fit {{ load_state = "stationary_float", housing_tol = "H7" }}
  m11 = brg_seat_geometry {{ shaft_it_grade = 6, shaft_shoulder_it_grade = 5, housing_it_grade = 7, housing_shoulder_it_grade = 6, shaft_ra_um = 0.4 }}
  m12 = brg_hoop_stress {{ d_outer_mm = 50, d_inner_mm = 20, sigma_hoop_mpa = 95, compliance_checked = false }}
  m13 = brg_grease_fill {{ speed_regime = "normal", fill_pct = 40 }}
  m14 = brg_oil_bath_level {{ oil_level_mm = 30, lowest_element_center_mm = 30, tol_mm = 1.0, high_speed = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  m1 = brg_op_clearance {{ delta0_um = 20, delta_f_um = 16, delta_t_um = 10, delta_op_um = -6 }}
  m2 = brg_fit_reduction {{ eff_int_shaft_um = 20, eff_int_housing_um = 0, f_inner = 0.5, f_outer = 0.7, solid_steel_shaft = true, delta_f_um = 10 }}
  m3 = brg_thermal_clearance {{ d_raceway_mm = 100, dt_c = 10, delta_t_um = 4.0 }}
  m4 = brg_clearance_class {{ clearance_class = "CN", delta0_cn_min_um = 20, delta_f_um = 15, delta_t_um = 10 }}
  m5 = roller_misalignment {{ kind = "trb", misalignment_arcmin = 6.0 }}
  m6 = dgbb_misalignment {{ normal_tight_load = true, misalignment_arcmin = 5.0 }}
  m7 = acbb_pair_misalignment {{ arrangement = "DB", misalignment_arcmin = 4.0 }}
  m8 = srb_misalignment {{ contact_sealed = true, misalignment_deg = 1.5 }}
  m9 = brg_shaft_fit {{ load_class = "normal_heavy", shaft_tol = "k6" }}
  m10 = brg_housing_fit {{ load_state = "rotating_heavy", housing_tol = "H7" }}
  m11 = brg_seat_geometry {{ shaft_it_grade = 8, shaft_shoulder_it_grade = 7, housing_it_grade = 9, housing_shoulder_it_grade = 8, shaft_ra_um = 1.6 }}
  m12 = brg_hoop_stress {{ d_outer_mm = 50, d_inner_mm = 30, sigma_hoop_mpa = 150, compliance_checked = false }}
  m13 = brg_grease_fill {{ speed_regime = "normal", fill_pct = 75 }}
  m14 = brg_oil_bath_level {{ oil_level_mm = 35, lowest_element_center_mm = 30, tol_mm = 1.0, high_speed = true }}
}}"#
    );
    assert_pack(
        "brgmount",
        "std/brgmount.arql",
        &good,
        &bad,
        &[
            "operating_clearance_positive",
            "fit_clearance_reduction",
            "thermal_clearance_reduction",
            "clearance_class_c3_c4",
            "rigid_roller_misalignment",
            "dgbb_misalignment_limit",
            "acbb_pair_misalignment_limit",
            "srb_misalignment_limit",
            "iso286_shaft_fit_rotating",
            "iso286_housing_fit_condition",
            "bearing_seat_it_and_finish",
            "inner_ring_hoop_stress_limit",
            "grease_housing_fill_ratio",
            "oil_bath_static_level",
        ],
    );
}
