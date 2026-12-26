use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part cylindrical_fit { in fit_code: text
  in nominal_mm: number
  in min_clearance_um: number
  in max_clearance_um: number }
part linear_feature { in nominal_mm: number
  in it_grade: number
  in tolerance_um: number
  in d_geom_mm: number
  in unit_i_um: number }
part hole_feature { in zone: text
  in nominal_mm: number
  in es_um: number
  in ei_um: number }
part shaft_feature { in zone: text
  in nominal_mm: number
  in es_um: number
  in ei_um: number }
part toleranced_surface { in it_grade: number
  in nominal_mm: number
  in ra_um: number }
part surface_finish { in ra_um: number
  in ra_uin: number }
"#;

#[test]
fn fits_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  fc = cylindrical_fit {{ fit_code = "H7/g6", nominal_mm = 20, min_clearance_um = 7, max_clearance_um = 41 }}
  ft = cylindrical_fit {{ fit_code = "H7/k6", nominal_mm = 20, min_clearance_um = -15, max_clearance_um = 19 }}
  fi = cylindrical_fit {{ fit_code = "H7/p6", nominal_mm = 20, min_clearance_um = -35, max_clearance_um = -1 }}
  lf = linear_feature {{ nominal_mm = 25, it_grade = 7, tolerance_um = 21, d_geom_mm = 23.2379, unit_i_um = 1.31 }}
  hf = hole_feature {{ zone = "H7", nominal_mm = 25, es_um = 21, ei_um = 0 }}
  sf = shaft_feature {{ zone = "js6", nominal_mm = 25, es_um = 6.5, ei_um = -6.5 }}
  ts = toleranced_surface {{ it_grade = 6, nominal_mm = 16, ra_um = 0.8 }}
  rf = surface_finish {{ ra_um = 1.6, ra_uin = 63 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  fc = cylindrical_fit {{ fit_code = "H7/g6", nominal_mm = 20, min_clearance_um = -2, max_clearance_um = 20 }}
  ft = cylindrical_fit {{ fit_code = "H7/k6", nominal_mm = 20, min_clearance_um = 5, max_clearance_um = 25 }}
  fi = cylindrical_fit {{ fit_code = "H7/p6", nominal_mm = 20, min_clearance_um = -10, max_clearance_um = 5 }}
  lf = linear_feature {{ nominal_mm = 25, it_grade = 7, tolerance_um = 30, d_geom_mm = 23.2379, unit_i_um = 2.0 }}
  hf = hole_feature {{ zone = "H7", nominal_mm = 25, es_um = 25, ei_um = 2 }}
  sf = shaft_feature {{ zone = "js6", nominal_mm = 25, es_um = 8, ei_um = -8 }}
  ts = toleranced_surface {{ it_grade = 6, nominal_mm = 16, ra_um = 6.3 }}
  rf = surface_finish {{ ra_um = 3.2, ra_uin = 63 }}
}}"#
    );
    assert_pack(
        "fits",
        "std/fits.arql",
        &good,
        &bad,
        &[
            "iso286_clearance_fit_pos",
            "iso286_transition_fit_span",
            "iso286_interference_fit_neg",
            "iso286_it_band_um",
            "iso286_unit_i_formula",
            "iso286_hole_deviations",
            "iso286_shaft_js_deviations",
            "it_grade_ra_compatibility",
            "surface_ra_unit_conversion",
            "precision_fit_roughness_floor",
        ],
    );
}
