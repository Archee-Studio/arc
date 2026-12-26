use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part gear_oil_spec { in d_mm: number
  in n_rpm: number
  in vi: number
  in iso_vg: number
  in lube_mode: text }
part worm_oil_spec { in agma_grade: text
  in active_sulfur_ep: flag
  in iso_vg: number
  in cst_40c: number
  in v_s_ms: number
  in n_worm_rpm: number }
part gearbox_sump { in p_trans_kw: number
  in v_oil_l: number }
part ehl_contact { in h_min_um: number
  in rq1_um: number
  in rq2_um: number }
part gear_scuffing { in theta_oil_c: number
  in theta_max_c: number
  in theta_sc_c: number
  in s_b_min: number
  in theta_p_int_c: number
  in theta_int_c: number
  in s_int_min: number }
part self_lube_bushing { in material: text
  in p_mpa: number
  in v_ms: number }
part cast_bronze_bushing { in alloy: text
  in p_mpa: number
  in v_ms: number
  in shaft_hardness_hb: number }
"#;

const RULES: [&str; 10] = [
    "agma9005_gear_oil_vg",
    "agma9005_worm_oil_vg",
    "worm_gear_sliding_ceiling",
    "gearbox_oil_bath_volume",
    "splash_to_jet_transition",
    "ehl_film_thickness_ratio",
    "gear_scuffing_flash_temp",
    "gear_scuffing_integral_temp",
    "self_lube_bushing_pv_limit",
    "cast_bronze_bushing_pv_hardness",
];

#[test]
fn tribology_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  go = gear_oil_spec {{ d_mm = 100, n_rpm = 1500, vi = 95, iso_vg = 150, lube_mode = "splash" }}
  wo = worm_oil_spec {{ agma_grade = "8", active_sulfur_ep = false, iso_vg = 680, cst_40c = 680, v_s_ms = 6.5, n_worm_rpm = 1500 }}
  gs = gearbox_sump {{ p_trans_kw = 20, v_oil_l = 10 }}
  ec = ehl_contact {{ h_min_um = 0.9, rq1_um = 0.3, rq2_um = 0.4 }}
  sc = gear_scuffing {{ theta_oil_c = 70, theta_max_c = 150, theta_sc_c = 230, s_b_min = 1.5, theta_p_int_c = 210, theta_int_c = 120, s_int_min = 1.4 }}
  sb = self_lube_bushing {{ material = "GGB_DU_dry", p_mpa = 1.0, v_ms = 1.2 }}
  cb = cast_bronze_bushing {{ alloy = "C93200", p_mpa = 2.0, v_ms = 1.0, shaft_hardness_hb = 340 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  go = gear_oil_spec {{ d_mm = 200, n_rpm = 1800, vi = 80, iso_vg = 320, lube_mode = "splash" }}
  wo = worm_oil_spec {{ agma_grade = "8", active_sulfur_ep = true, iso_vg = 460, cst_40c = 460, v_s_ms = 12.0, n_worm_rpm = 3000 }}
  gs = gearbox_sump {{ p_trans_kw = 20, v_oil_l = 4 }}
  ec = ehl_contact {{ h_min_um = 0.3, rq1_um = 0.3, rq2_um = 0.4 }}
  sc = gear_scuffing {{ theta_oil_c = 70, theta_max_c = 200, theta_sc_c = 210, s_b_min = 1.5, theta_p_int_c = 180, theta_int_c = 160, s_int_min = 1.4 }}
  sb = self_lube_bushing {{ material = "GGB_DU_dry", p_mpa = 2.0, v_ms = 1.2 }}
  cb = cast_bronze_bushing {{ alloy = "C93200", p_mpa = 3.0, v_ms = 1.0, shaft_hardness_hb = 220 }}
}}"#
    );
    assert_pack("tribology", "std/tribology.arql", &good, &bad, &RULES);
}
