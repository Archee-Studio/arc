use crate::judge::{verify_cli, verify_loaded};

const SCHEMA: &str = r#"
part bolted_flange { in d_bolt_mm: number
  in is_gasketed: flag
  in pitch_mm: number
  in edge_distance_mm: number
  in t_flange_mm: number }
part asme_flange { in d_bolt_mm: number
  in t_flange_mm: number
  in gasket_m: number
  in pitch_mm: number }
part interference_fit { in rz_shaft_mm: number
  in rz_hub_mm: number
  in delta_nom_mm: number
  in delta_eff_mm: number
  in d_fit_mm: number
  in d_hub_od_mm: number
  in d_shaft_id_mm: number
  in e_hub_mpa: number
  in e_shaft_mpa: number
  in nu_hub: number
  in nu_shaft: number
  in p_contact_mpa: number
  in length_mm: number
  in mu: number
  in s_r: number
  in t_design_n_mm: number
  in rp02_mpa: number
  in s_p: number }
part shrink_fit { in alpha_hub_per_k: number
  in d_fit_mm: number
  in u_max_mm: number
  in clearance_mm: number
  in delta_t_k: number
  in is_standard_bearing: flag
  in is_qt_steel_hub: flag
  in t_heat_c: number }
part thermal_shaft_housing { in l_shaft_mm: number
  in l_housing_mm: number
  in alpha_s_per_k: number
  in alpha_h_per_k: number
  in dt_s_k: number
  in dt_h_k: number
  in delta_l_net_mm: number
  in axial_float_avail_mm: number }
"#;

const RULES: [&str; 13] = [
    "flange_bolt_min_pitch",
    "flange_bolt_max_pitch",
    "flange_asme_max_bolt_spacing",
    "flange_bolt_edge_distance",
    "flange_thickness_ratio",
    "din7190_roughness_smoothing",
    "din7190_lame_contact_pressure",
    "din7190_torque_slip_capacity",
    "din7190_hub_bore_yield",
    "din7190_shrink_fit_delta_t",
    "shrink_fit_temp_cap",
    "thermal_expansion_mismatch",
    "bearing_axial_float_margin",
];

#[test]
fn flange_pack_good_and_bad() {
    let mut expected: Vec<String> = RULES.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();

    let good = format!(
        r#"{SCHEMA}
part cell {{
  bf = bolted_flange {{ d_bolt_mm = 20, is_gasketed = true, pitch_mm = 80, edge_distance_mm = 32, t_flange_mm = 28 }}
  af = asme_flange {{ d_bolt_mm = 20, t_flange_mm = 28, gasket_m = 2.0, pitch_mm = 80 }}
  if1 = interference_fit {{ rz_shaft_mm = 0.006, rz_hub_mm = 0.0065, delta_nom_mm = 0.06, delta_eff_mm = 0.05, d_fit_mm = 50, d_hub_od_mm = 100, d_shaft_id_mm = 0, e_hub_mpa = 210000, e_shaft_mpa = 210000, nu_hub = 0.3, nu_shaft = 0.3, p_contact_mpa = 78.75, length_mm = 40, mu = 0.12, s_r = 1.5, t_design_n_mm = 900000, rp02_mpa = 350, s_p = 1.2 }}
  sf = shrink_fit {{ alpha_hub_per_k = 0.000011, d_fit_mm = 50, u_max_mm = 0.06, clearance_mm = 0.04, delta_t_k = 190, is_standard_bearing = false, is_qt_steel_hub = true, t_heat_c = 210 }}
  th = thermal_shaft_housing {{ l_shaft_mm = 500, l_housing_mm = 500, alpha_s_per_k = 0.0000115, alpha_h_per_k = 0.000023, dt_s_k = 40, dt_h_k = 30, delta_l_net_mm = -0.115, axial_float_avail_mm = 0.30 }}
}}"#
    );
    let bad_tight = format!(
        r#"{SCHEMA}
part cell {{
  bf = bolted_flange {{ d_bolt_mm = 20, is_gasketed = true, pitch_mm = 45, edge_distance_mm = 22, t_flange_mm = 18 }}
  af = asme_flange {{ d_bolt_mm = 20, t_flange_mm = 20, gasket_m = 2.0, pitch_mm = 110 }}
  if1 = interference_fit {{ rz_shaft_mm = 0.006, rz_hub_mm = 0.0065, delta_nom_mm = 0.06, delta_eff_mm = 0.06, d_fit_mm = 50, d_hub_od_mm = 100, d_shaft_id_mm = 0, e_hub_mpa = 210000, e_shaft_mpa = 210000, nu_hub = 0.3, nu_shaft = 0.3, p_contact_mpa = 78.75, length_mm = 40, mu = 0.12, s_r = 1.5, t_design_n_mm = 1200000, rp02_mpa = 200, s_p = 1.2 }}
  sf = shrink_fit {{ alpha_hub_per_k = 0.000011, d_fit_mm = 50, u_max_mm = 0.06, clearance_mm = 0.04, delta_t_k = 100, is_standard_bearing = false, is_qt_steel_hub = true, t_heat_c = 280 }}
  th = thermal_shaft_housing {{ l_shaft_mm = 500, l_housing_mm = 500, alpha_s_per_k = 0.0000115, alpha_h_per_k = 0.000023, dt_s_k = 40, dt_h_k = 30, delta_l_net_mm = -0.3, axial_float_avail_mm = 0.3 }}
}}"#
    );
    let bad_wide = format!(
        r#"{SCHEMA}
part cell {{
  bf = bolted_flange {{ d_bolt_mm = 20, is_gasketed = true, pitch_mm = 140, edge_distance_mm = 32, t_flange_mm = 28 }}
}}"#
    );

    let (passed, failed, idle) = verify_loaded("flange_good", &good, "std/flange.arql");
    assert!(idle.is_empty(), "flange_good idle: {idle:?}");
    assert!(failed.is_empty(), "flange_good failed: {failed:?}");
    assert_eq!(passed, expected, "flange_good passed mismatch");

    let (code, report) = verify_cli("flange_good", &good, "std/flange.arql");
    assert_eq!(code, 0, "flange_good cli: {report}");

    let (bad_passed, bad_failed, bad_idle) =
        verify_loaded("flange_bad_tight", &bad_tight, "std/flange.arql");
    assert!(bad_idle.is_empty(), "flange_bad_tight idle: {bad_idle:?}");
    assert_eq!(bad_passed, vec!["flange_bolt_max_pitch".to_owned()]);
    let mut expected_tight: Vec<String> = expected
        .iter()
        .filter(|r| r.as_str() != "flange_bolt_max_pitch")
        .cloned()
        .collect();
    expected_tight.sort();
    assert_eq!(
        bad_failed, expected_tight,
        "flange_bad_tight failed mismatch"
    );

    let (bad_code, bad_report) = verify_cli("flange_bad_tight", &bad_tight, "std/flange.arql");
    assert_eq!(bad_code, 1, "flange_bad_tight cli: {bad_report}");

    let (_, wide_failed, _) = verify_loaded("flange_bad_wide", &bad_wide, "std/flange.arql");
    assert_eq!(wide_failed, vec!["flange_bolt_max_pitch".to_owned()]);
}
