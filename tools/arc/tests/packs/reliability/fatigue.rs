use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part steel_endurance_base { in s_ut_mpa: number
  in s_e_prime_mpa: number }
part aluminum_fatigue_limit { in s_ut_mpa: number
  in s_f_5e8_mpa: number
  in has_true_endurance_limit: flag }
part marin_endurance { in k_a: number
  in k_b: number
  in k_c: number
  in k_d: number
  in k_e: number
  in k_f: number
  in s_e_prime_mpa: number
  in s_e_mpa: number }
part marin_surface { in finish: text
  in s_ut_mpa: number
  in k_a: number }
part marin_size { in load: text
  in d_mm: number
  in k_b: number }
part marin_load { in load: text
  in k_c: number }
part marin_temperature { in t_f: number
  in k_d: number }
part marin_reliability { in reliability_pct: number
  in k_e: number }
part neuber_notch { in s_ut_mpa: number
  in r_mm: number
  in q: number }
part fatigue_notch_factor { in q: number
  in k_t: number
  in k_f: number }
part goodman_check { in k_f: number
  in sigma_a_mpa: number
  in sigma_m_mpa: number
  in s_e_mpa: number
  in s_ut_mpa: number
  in n_f_req: number }
part langer_yield_check { in k_f: number
  in sigma_a_mpa: number
  in sigma_m_mpa: number
  in s_y_mpa: number
  in n_y_req: number
  in n_f: number
  in n_gov: number }
part miner_damage_sum { in code: text
  in d_sum: number }
"#;

#[test]
fn fatigue_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  f1 = steel_endurance_base {{ s_ut_mpa = 600, s_e_prime_mpa = 300 }}
  f2 = aluminum_fatigue_limit {{ s_ut_mpa = 310, s_f_5e8_mpa = 96.5, has_true_endurance_limit = false }}
  f3 = marin_endurance {{ k_a = 0.828, k_b = 0.879, k_c = 1.0, k_d = 1.0, k_e = 0.814, k_f = 1.0, s_e_prime_mpa = 300, s_e_mpa = 177.7 }}
  f4 = marin_surface {{ finish = "machined_cold_drawn", s_ut_mpa = 600, k_a = 0.8279 }}
  f5 = marin_size {{ load = "bending", d_mm = 25, k_b = 0.8787 }}
  f6 = marin_load {{ load = "torsion", k_c = 0.59 }}
  f7 = marin_temperature {{ t_f = 500, k_d = 0.9963 }}
  f8 = marin_reliability {{ reliability_pct = 99, k_e = 0.814 }}
  f9 = neuber_notch {{ s_ut_mpa = 600, r_mm = 2.0, q = 0.7894 }}
  f10 = fatigue_notch_factor {{ q = 0.8, k_t = 2.0, k_f = 1.8 }}
  f11 = goodman_check {{ k_f = 1.5, sigma_a_mpa = 60, sigma_m_mpa = 40, s_e_mpa = 200, s_ut_mpa = 600, n_f_req = 1.5 }}
  f12 = langer_yield_check {{ k_f = 1.5, sigma_a_mpa = 60, sigma_m_mpa = 40, s_y_mpa = 400, n_y_req = 1.2, n_f = 1.818, n_gov = 1.818 }}
  f13 = miner_damage_sum {{ code = "fkm_non_welded", d_sum = 0.25 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  f1 = steel_endurance_base {{ s_ut_mpa = 600, s_e_prime_mpa = 360 }}
  f2 = aluminum_fatigue_limit {{ s_ut_mpa = 310, s_f_5e8_mpa = 150, has_true_endurance_limit = true }}
  f3 = marin_endurance {{ k_a = 0.828, k_b = 0.879, k_c = 1.0, k_d = 1.0, k_e = 0.814, k_f = 1.0, s_e_prime_mpa = 300, s_e_mpa = 240 }}
  f4 = marin_surface {{ finish = "machined_cold_drawn", s_ut_mpa = 600, k_a = 0.95 }}
  f5 = marin_size {{ load = "bending", d_mm = 25, k_b = 1.0 }}
  f6 = marin_load {{ load = "torsion", k_c = 1.0 }}
  f7 = marin_temperature {{ t_f = 1000, k_d = 0.95 }}
  f8 = marin_reliability {{ reliability_pct = 99, k_e = 1.0 }}
  f9 = neuber_notch {{ s_ut_mpa = 600, r_mm = 2.0, q = 0.50 }}
  f10 = fatigue_notch_factor {{ q = 0.8, k_t = 2.0, k_f = 2.2 }}
  f11 = goodman_check {{ k_f = 1.5, sigma_a_mpa = 100, sigma_m_mpa = 80, s_e_mpa = 200, s_ut_mpa = 600, n_f_req = 1.5 }}
  f12 = langer_yield_check {{ k_f = 1.5, sigma_a_mpa = 150, sigma_m_mpa = 100, s_y_mpa = 400, n_y_req = 1.2, n_f = 1.8, n_gov = 1.5 }}
  f13 = miner_damage_sum {{ code = "fkm_non_welded", d_sum = 0.6 }}
}}"#
    );
    assert_pack(
        "fatigue",
        "std/fatigue.arql",
        &good,
        &bad,
        &[
            "steel_uncorrected_endurance",
            "aluminum_finite_fatigue_strength",
            "marin_endurance_product",
            "marin_surface_factor",
            "marin_size_factor",
            "marin_load_factor",
            "marin_temperature_factor",
            "marin_reliability_factor",
            "neuber_notch_sensitivity",
            "fatigue_notch_factor",
            "goodman_infinite_life",
            "langer_static_yield",
            "palmgren_miner_damage",
        ],
    );
}

#[test]
fn fatigue_pack_alternate_branches() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  s1 = steel_endurance_base {{ s_ut_mpa = 1600, s_e_prime_mpa = 700 }}
  a1 = aluminum_fatigue_limit {{ s_ut_mpa = 572, s_f_5e8_mpa = 159, has_true_endurance_limit = false }}
  sf1 = marin_surface {{ finish = "ground", s_ut_mpa = 600, k_a = 0.9173 }}
  sf2 = marin_surface {{ finish = "hot_rolled", s_ut_mpa = 600, k_a = 0.5841 }}
  sf3 = marin_surface {{ finish = "as_forged", s_ut_mpa = 600, k_a = 0.4681 }}
  sz1 = marin_size {{ load = "axial", d_mm = 100, k_b = 1.0 }}
  sz2 = marin_size {{ load = "bending", d_mm = 100, k_b = 0.7328 }}
  ld1 = marin_load {{ load = "axial", k_c = 0.85 }}
  t1 = marin_temperature {{ t_f = 1000, k_d = 0.702 }}
  r1 = marin_reliability {{ reliability_pct = 99.99, k_e = 0.702 }}
  n1 = neuber_notch {{ s_ut_mpa = 1000, r_mm = 1.0, q = 0.8482 }}
  d1 = miner_damage_sum {{ code = "bs7608_welded", d_sum = 0.45 }}
  d2 = miner_damage_sum {{ code = "conservative", d_sum = 0.65 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("fatigue_alt", &body, "std/fatigue.arql");
    assert!(failed.is_empty(), "fatigue_alt failed: {failed:?}");
    assert_eq!(
        passed,
        vec![
            "aluminum_finite_fatigue_strength",
            "marin_load_factor",
            "marin_reliability_factor",
            "marin_size_factor",
            "marin_surface_factor",
            "marin_temperature_factor",
            "neuber_notch_sensitivity",
            "palmgren_miner_damage",
            "steel_uncorrected_endurance",
        ]
    );
}
