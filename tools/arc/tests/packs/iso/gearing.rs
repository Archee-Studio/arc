use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part cylindrical_gear { in iso_grade: number
  in ref_dia_mm: number
  in module_mm: number
  in facewidth_mm: number
  in f_alpha_um: number
  in f_beta_um: number
  in accuracy_std: text
  in accuracy_grade: number
  in backlash_std: text
  in allowance_class: text
  in asne_um: number
  in tol_series: number
  in tsn_um: number }
part gear_housing { in center_distance_mm: number
  in gear_grade: number
  in center_distance_tol_um: number
  in standard: text
  in tol_zone_letter: text
  in tol_zone_grade: number
  in facewidth_mm: number
  in bearing_span_mm: number
  in fx_um: number
  in fx_prime_um: number
  in fy_um: number
  in fy_prime_um: number }
part gear_mesh { in center_distance_mm: number
  in module_mm: number
  in min_backlash_mm: number }
"#;

#[test]
fn gearing_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  g = cylindrical_gear {{ iso_grade = 6, ref_dia_mm = 16, module_mm = 1.5, facewidth_mm = 8, f_alpha_um = 6.0, f_beta_um = 8.0, accuracy_std = "ISO 1328-1", accuracy_grade = 6, backlash_std = "DIN 3967", allowance_class = "e", asne_um = -30, tol_series = 25, tsn_um = 30 }}
  h = gear_housing {{ center_distance_mm = 80, gear_grade = 7, center_distance_tol_um = 28, standard = "DIN 3964", tol_zone_letter = "js", tol_zone_grade = 6, facewidth_mm = 8, bearing_span_mm = 16, fx_um = 15, fx_prime_um = 12, fy_um = 15, fy_prime_um = 12 }}
  m = gear_mesh {{ center_distance_mm = 100, module_mm = 2, min_backlash_mm = 0.20 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  g = cylindrical_gear {{ iso_grade = 6, ref_dia_mm = 16, module_mm = 1.5, facewidth_mm = 8, f_alpha_um = 12.0, f_beta_um = 15.0, accuracy_std = "ISO 1328-1", accuracy_grade = 14, backlash_std = "DIN 3967", allowance_class = "e", asne_um = -10, tol_series = 25, tsn_um = 50 }}
  h = gear_housing {{ center_distance_mm = 80, gear_grade = 7, center_distance_tol_um = 48, standard = "DIN 3964", tol_zone_letter = "h", tol_zone_grade = 12, facewidth_mm = 8, bearing_span_mm = 16, fx_um = 30, fx_prime_um = 12, fy_um = 30, fy_prime_um = 12 }}
  m = gear_mesh {{ center_distance_mm = 100, module_mm = 2, min_backlash_mm = 0.10 }}
}}"#
    );
    assert_pack(
        "gearing",
        "std/gearing.arql",
        &good,
        &bad,
        &[
            "gear_profile_falpha_limit",
            "gear_helix_fbeta_limit",
            "gear_accuracy_standard_numbering",
            "gear_housing_center_distance_tol",
            "gear_center_distance_zone_js",
            "gear_axis_parallelism_fx",
            "gear_axis_skew_fy",
            "din3967_allowance_asne",
            "din3967_tolerance_tsn",
            "gear_min_backlash_check",
        ],
    );
}
