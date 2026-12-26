use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part natural_fin_array { in g_m_s2: number
  in beta_per_k: number
  in dt_k: number
  in l_m: number
  in nu_m2_s: number
  in alpha_m2_s: number
  in s_opt_m: number }
part heatsink_fin { in convection: text
  in s_fin_mm: number }
part heatsink_geometry { in process: text
  in h_fin_mm: number
  in t_fin_mm: number }
part plate_fin_thermal { in h_w_m2k: number
  in perimeter_m: number
  in k_w_mk: number
  in a_c_m2: number
  in h_fin_m: number
  in t_fin_m: number }
part heatsink_base { in t_fin_mm: number
  in t_base_mm: number }
part enclosure_airflow { in p_watts: number
  in dt_c: number
  in dt_f: number
  in q_fan_rated_cfm: number
  in q_fan_rated_m3h: number }
part enclosure_vent { in a_open_mm2: number
  in a_total_mm2: number }
part fan_clearance { in d_fan_mm: number
  in clearance_mm: number }
part thermal_gap_pad { in t_nom_mm: number
  in t_gap_actual_mm: number }
part thermal_pad_blt { in t_nom_mm: number
  in strain: number
  in blt_mm: number
  in r_th_10pct: number
  in r_th_20pct: number
  in r_th_30pct: number }
part thermal_test_env { in test_env: text
  in length_m: number
  in width_m: number
  in height_m: number }
"#;

#[test]
fn thermal_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  nf = natural_fin_array {{ g_m_s2 = 9.81, beta_per_k = 0.0031, dt_k = 40, l_m = 0.1, nu_m2_s = 0.000018, alpha_m2_s = 0.000025, s_opt_m = 0.00669 }}
  fn1 = heatsink_fin {{ convection = "natural", s_fin_mm = 7.0 }}
  ff1 = heatsink_fin {{ convection = "forced", s_fin_mm = 3.0 }}
  ge = heatsink_geometry {{ process = "extruded", h_fin_mm = 18, t_fin_mm = 2.0 }}
  gs = heatsink_geometry {{ process = "skived", h_fin_mm = 10, t_fin_mm = 0.5 }}
  pf = plate_fin_thermal {{ h_w_m2k = 50, perimeter_m = 0.204, k_w_mk = 180, a_c_m2 = 0.0002, h_fin_m = 0.04, t_fin_m = 0.002 }}
  hb = heatsink_base {{ t_fin_mm = 2.0, t_base_mm = 4.0 }}
  ea = enclosure_airflow {{ p_watts = 100, dt_c = 10, dt_f = 18, q_fan_rated_cfm = 25, q_fan_rated_m3h = 42 }}
  ev = enclosure_vent {{ a_open_mm2 = 600, a_total_mm2 = 1000 }}
  fc = fan_clearance {{ d_fan_mm = 80, clearance_mm = 45 }}
  gp = thermal_gap_pad {{ t_nom_mm = 2.0, t_gap_actual_mm = 1.6 }}
  pb = thermal_pad_blt {{ t_nom_mm = 1.0, strain = 0.2, blt_mm = 0.8, r_th_10pct = 1.04, r_th_20pct = 1.0, r_th_30pct = 0.95 }}
  te = thermal_test_env {{ test_env = "JESD51-2", length_m = 0.3, width_m = 0.3, height_m = 0.3 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  nf = natural_fin_array {{ g_m_s2 = 9.81, beta_per_k = 0.0031, dt_k = 40, l_m = 0.1, nu_m2_s = 0.000018, alpha_m2_s = 0.000025, s_opt_m = 0.02 }}
  fn1 = heatsink_fin {{ convection = "natural", s_fin_mm = 2.5 }}
  ff1 = heatsink_fin {{ convection = "forced", s_fin_mm = 1.2 }}
  ge = heatsink_geometry {{ process = "extruded", h_fin_mm = 24, t_fin_mm = 1.5 }}
  gs = heatsink_geometry {{ process = "skived", h_fin_mm = 15, t_fin_mm = 0.4 }}
  pf = plate_fin_thermal {{ h_w_m2k = 150, perimeter_m = 0.204, k_w_mk = 180, a_c_m2 = 0.0002, h_fin_m = 0.08, t_fin_m = 0.002 }}
  hb = heatsink_base {{ t_fin_mm = 3.0, t_base_mm = 3.5 }}
  ea = enclosure_airflow {{ p_watts = 100, dt_c = 10, dt_f = 18, q_fan_rated_cfm = 18, q_fan_rated_m3h = 30 }}
  ev = enclosure_vent {{ a_open_mm2 = 350, a_total_mm2 = 1000 }}
  fc = fan_clearance {{ d_fan_mm = 80, clearance_mm = 25 }}
  gp = thermal_gap_pad {{ t_nom_mm = 2.0, t_gap_actual_mm = 1.9 }}
  pb = thermal_pad_blt {{ t_nom_mm = 1.0, strain = 0.2, blt_mm = 0.9, r_th_10pct = 1.04, r_th_20pct = 1.0, r_th_30pct = 1.1 }}
  te = thermal_test_env {{ test_env = "JESD51-2", length_m = 0.5, width_m = 0.5, height_m = 0.5 }}
}}"#
    );
    assert_pack(
        "thermal",
        "std/thermal.arql",
        &good,
        &bad,
        &[
            "heatsink_optimal_fin_spacing",
            "heatsink_natural_fin_spacing_min",
            "heatsink_forced_fin_spacing_window",
            "heatsink_extruded_fin_aspect",
            "heatsink_skived_fin_aspect",
            "plate_fin_thermal_efficiency",
            "heatsink_baseplate_thickness",
            "enclosure_required_airflow",
            "enclosure_vent_open_area",
            "fan_obstruction_clearance",
            "tim_gap_pad_compression",
            "tim_blt_impedance_check",
            "jedec_jesd51_2_enclosure",
        ],
    );
}

#[test]
fn thermal_pack_overcompression_and_wide_forced_gap() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  ff = heatsink_fin {{ convection = "forced", s_fin_mm = 6.5 }}
  gp = thermal_gap_pad {{ t_nom_mm = 2.0, t_gap_actual_mm = 1.1 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("thermal_alt", &body, "std/thermal.arql");
    assert!(passed.is_empty(), "thermal_alt passed: {passed:?}");
    assert_eq!(
        failed,
        vec![
            "heatsink_forced_fin_spacing_window",
            "tim_gap_pad_compression"
        ]
    );
}
