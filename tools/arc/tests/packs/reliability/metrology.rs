use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part uncertainty_budget { in u_c: number
  in k_factor: number
  in u_expanded: number }
part guard_band_verdict { in lsl: number
  in usl: number
  in u_expanded: number
  in y_meas: number
  in decision: text }
part calibration_tur { in lsl: number
  in usl: number
  in u95: number }
part calibration_pfa { in tur: number
  in use_guard_band: flag
  in pfa: number }
part gage_rr_variation { in pct_grr: number }
part gage_rr_variance { in pct_contrib: number }
part gage_rr_ndc { in sigma_part: number
  in sigma_grr: number }
part vda5_system { in u_ms: number
  in t_tol: number }
part vda5_process { in u_mp: number
  in t_tol: number }
part cmm_verification { in a_um: number
  in l_mm: number
  in k_divisor: number
  in tol_um: number
  in test_count: number }
part cmm_stylus { in d_ball_mm: number
  in d_hole_min_mm: number
  in ewl_mm: number
  in depth_bore_mm: number
  in d_cal_sphere_mm: number }
part cmm_arc_fit { in sweep_deg: number
  in constrained_radius_or_profile: flag }
part iso1_thermal_soak { in l_mm: number
  in alpha_per_c: number
  in t_c: number
  in delta_l_mm: number }
"#;

#[test]
fn metrology_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  m1 = uncertainty_budget {{ u_c = 0.005, k_factor = 2.0, u_expanded = 0.01 }}
  m2 = guard_band_verdict {{ lsl = 10.0, usl = 10.2, u_expanded = 0.02, y_meas = 10.10, decision = "conforms" }}
  m3 = calibration_tur {{ lsl = 9.9, usl = 10.1, u95 = 0.02 }}
  m4 = calibration_pfa {{ tur = 3.0, use_guard_band = true, pfa = 0.015 }}
  m5 = gage_rr_variation {{ pct_grr = 18.0 }}
  m6 = gage_rr_variance {{ pct_contrib = 4.0 }}
  m7 = gage_rr_ndc {{ sigma_part = 4.0, sigma_grr = 1.0 }}
  m8 = vda5_system {{ u_ms = 0.005, t_tol = 0.1 }}
  m9 = vda5_process {{ u_mp = 0.012, t_tol = 0.1 }}
  m10 = cmm_verification {{ a_um = 1.5, l_mm = 300, k_divisor = 300, tol_um = 20, test_count = 105 }}
  m11 = cmm_stylus {{ d_ball_mm = 4.0, d_hole_min_mm = 10.0, ewl_mm = 30.0, depth_bore_mm = 20.0, d_cal_sphere_mm = 12.0 }}
  m12 = cmm_arc_fit {{ sweep_deg = 120, constrained_radius_or_profile = false }}
  m13 = iso1_thermal_soak {{ l_mm = 500, alpha_per_c = 0.0000231, t_c = 20.5, delta_l_mm = 0.005775 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  m1 = uncertainty_budget {{ u_c = 0.005, k_factor = 1.5, u_expanded = 0.0075 }}
  m2 = guard_band_verdict {{ lsl = 10.0, usl = 10.2, u_expanded = 0.02, y_meas = 10.21, decision = "non_conforms" }}
  m3 = calibration_tur {{ lsl = 9.9, usl = 10.1, u95 = 0.03 }}
  m4 = calibration_pfa {{ tur = 3.0, use_guard_band = true, pfa = 0.03 }}
  m5 = gage_rr_variation {{ pct_grr = 35.0 }}
  m6 = gage_rr_variance {{ pct_contrib = 12.0 }}
  m7 = gage_rr_ndc {{ sigma_part = 3.5, sigma_grr = 1.0 }}
  m8 = vda5_system {{ u_ms = 0.01, t_tol = 0.1 }}
  m9 = vda5_process {{ u_mp = 0.02, t_tol = 0.1 }}
  m10 = cmm_verification {{ a_um = 2.5, l_mm = 300, k_divisor = 300, tol_um = 20, test_count = 90 }}
  m11 = cmm_stylus {{ d_ball_mm = 4.0, d_hole_min_mm = 10.0, ewl_mm = 18.0, depth_bore_mm = 20.0, d_cal_sphere_mm = 6.0 }}
  m12 = cmm_arc_fit {{ sweep_deg = 40, constrained_radius_or_profile = false }}
  m13 = iso1_thermal_soak {{ l_mm = 500, alpha_per_c = 0.0000231, t_c = 24.0, delta_l_mm = 0.0462 }}
}}"#
    );
    assert_pack(
        "metrology",
        "std/metrology.arql",
        &good,
        &bad,
        &[
            "expanded_uncertainty_factor",
            "iso14253_guard_band_decision",
            "test_uncertainty_ratio_min",
            "false_accept_risk_cap",
            "gage_rr_study_var_pct",
            "gage_rr_contribution_pct",
            "gage_rr_ndc_minimum",
            "vda5_system_capability",
            "vda5_process_capability",
            "cmm_iso10360_length_budget",
            "cmm_stylus_clearance",
            "cmm_arc_sweep_angle",
            "iso1_reference_temperature",
        ],
    );
}

#[test]
fn metrology_pack_alternate_branches() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  g1 = guard_band_verdict {{ lsl = 10.0, usl = 10.2, u_expanded = 0.02, y_meas = 10.25, decision = "non_conforms" }}
  g2 = guard_band_verdict {{ lsl = 10.0, usl = 10.2, u_expanded = 0.02, y_meas = 10.19, decision = "indeterminate" }}
  p1 = calibration_pfa {{ tur = 5.0, use_guard_band = true, pfa = 0.04 }}
  a1 = cmm_arc_fit {{ sweep_deg = 35, constrained_radius_or_profile = true }}
  t1 = iso1_thermal_soak {{ l_mm = 500, alpha_per_c = 0.0000115, t_c = 20.0, delta_l_mm = 0.0 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("metrology_alt", &body, "std/metrology.arql");
    assert!(failed.is_empty(), "metrology_alt failed: {failed:?}");
    assert_eq!(
        passed,
        vec![
            "cmm_arc_sweep_angle",
            "false_accept_risk_cap",
            "iso14253_guard_band_decision",
            "iso1_reference_temperature",
        ]
    );
}
