use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part brg_l10_rev { in c_n: number
  in p_n: number
  in kind: text
  in l10_mrev: number }
part brg_l10_hours { in c_n: number
  in p_n: number
  in n_rpm: number
  in kind: text
  in duty: text
  in l10h: number }
part dgbb_eq_load { in f_r_n: number
  in f_a_n: number
  in e_factor: number
  in y_factor: number
  in p_n: number }
part acbb_single_eq_load { in f_r_n: number
  in f_a_n: number
  in contact_angle_deg: number
  in p_n: number }
part trb_single_eq_load { in f_r_n: number
  in f_a_n: number
  in alpha_deg: number
  in p_n: number }
part acbb_pair_eq_load { in f_r_n: number
  in f_a_n: number
  in contact_angle_deg: number
  in p_n: number }
part brg_modified_life { in l10_mrev: number
  in reliability_pct: number
  in a1: number
  in a_iso: number
  in l_nm: number }
part brg_viscosity_ratio { in nu_actual_cst: number
  in nu1_ref_cst: number
  in kappa: number
  in kappa_credit: number }
part brg_contamination { in cleanliness: text
  in d_m_mm: number
  in eta_c: number }
part brg_a_iso { in p_n: number
  in p_u_n: number
  in eta_c: number
  in has_catalog_pu: flag
  in a_iso: number }
part brg_static_eq_load { in kind: text
  in f_r_n: number
  in f_a_n: number
  in alpha_deg: number
  in p0_n: number }
part brg_static_safety { in c0_n: number
  in p0_n: number
  in duty: text
  in s0: number }
part brg_min_radial_load { in c_n: number
  in kind: text
  in f_rm_n: number }
part thrust_ball_min_load { in a_catalog: number
  in n_rpm: number
  in f_am_kn: number }
"#;

#[test]
fn brglife_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  l1 = brg_l10_rev {{ c_n = 20000, p_n = 10000, kind = "ball", l10_mrev = 8.0 }}
  l2 = brg_l10_hours {{ c_n = 50000, p_n = 5000, n_rpm = 1000, kind = "roller", duty = "industrial", l10h = 35907.2 }}
  l3 = dgbb_eq_load {{ f_r_n = 4000, f_a_n = 2000, e_factor = 0.31, y_factor = 1.4, p_n = 5040 }}
  l4 = acbb_single_eq_load {{ f_r_n = 4000, f_a_n = 6000, contact_angle_deg = 40, p_n = 4820 }}
  l5 = trb_single_eq_load {{ f_r_n = 10000, f_a_n = 5000, alpha_deg = 15, p_n = 11464 }}
  l6 = acbb_pair_eq_load {{ f_r_n = 4000, f_a_n = 3000, contact_angle_deg = 40, p_n = 5650 }}
  l7 = brg_modified_life {{ l10_mrev = 100, reliability_pct = 95, a1 = 0.64, a_iso = 2.0, l_nm = 128 }}
  l8 = brg_viscosity_ratio {{ nu_actual_cst = 40, nu1_ref_cst = 20, kappa = 2.0, kappa_credit = 2.0 }}
  l9 = brg_contamination {{ cleanliness = "high", d_m_mm = 80, eta_c = 0.7 }}
  l10 = brg_a_iso {{ p_n = 5000, p_u_n = 1000, eta_c = 0.7, has_catalog_pu = true, a_iso = 4.5 }}
  l11 = brg_static_eq_load {{ kind = "dgbb", f_r_n = 4000, f_a_n = 5000, alpha_deg = 0, p0_n = 4900 }}
  l12 = brg_static_safety {{ c0_n = 20000, p0_n = 8000, duty = "quiet", s0 = 2.5 }}
  l13 = brg_min_radial_load {{ c_n = 50000, kind = "roller", f_rm_n = 1200 }}
  l14 = thrust_ball_min_load {{ a_catalog = 0.1, n_rpm = 2000, f_am_kn = 0.5 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  l1 = brg_l10_rev {{ c_n = 20000, p_n = 10000, kind = "ball", l10_mrev = 5.0 }}
  l2 = brg_l10_hours {{ c_n = 50000, p_n = 5000, n_rpm = 1000, kind = "roller", duty = "critical_24x7", l10h = 35907.2 }}
  l3 = dgbb_eq_load {{ f_r_n = 4000, f_a_n = 2000, e_factor = 0.31, y_factor = 1.4, p_n = 4000 }}
  l4 = acbb_single_eq_load {{ f_r_n = 4000, f_a_n = 6000, contact_angle_deg = 40, p_n = 4000 }}
  l5 = trb_single_eq_load {{ f_r_n = 10000, f_a_n = 5000, alpha_deg = 15, p_n = 9000 }}
  l6 = acbb_pair_eq_load {{ f_r_n = 4000, f_a_n = 3000, contact_angle_deg = 40, p_n = 4000 }}
  l7 = brg_modified_life {{ l10_mrev = 100, reliability_pct = 95, a1 = 0.80, a_iso = 2.0, l_nm = 160 }}
  l8 = brg_viscosity_ratio {{ nu_actual_cst = 10, nu1_ref_cst = 20, kappa = 0.5, kappa_credit = 5.0 }}
  l9 = brg_contamination {{ cleanliness = "high", d_m_mm = 80, eta_c = 0.95 }}
  l10 = brg_a_iso {{ p_n = 5000, p_u_n = 1000, eta_c = 0.7, has_catalog_pu = false, a_iso = 60.0 }}
  l11 = brg_static_eq_load {{ kind = "dgbb", f_r_n = 4000, f_a_n = 5000, alpha_deg = 0, p0_n = 4000 }}
  l12 = brg_static_safety {{ c0_n = 20000, p0_n = 16000, duty = "quiet", s0 = 1.25 }}
  l13 = brg_min_radial_load {{ c_n = 50000, kind = "roller", f_rm_n = 500 }}
  l14 = thrust_ball_min_load {{ a_catalog = 0.1, n_rpm = 2000, f_am_kn = 0.2 }}
}}"#
    );
    assert_pack(
        "brglife",
        "std/brglife.arql",
        &good,
        &bad,
        &[
            "iso281_basic_rating_life",
            "iso281_life_hours_duty",
            "dgbb_equivalent_dynamic_load",
            "acbb_single_equivalent_load",
            "trb_single_equivalent_load",
            "acbb_pair_equivalent_load",
            "iso281_modified_life_a1",
            "lube_viscosity_ratio_kappa",
            "contamination_factor_eta_c",
            "iso281_a_iso_cap",
            "iso76_static_eq_load",
            "iso76_static_safety_factor",
            "requisite_min_radial_load",
            "thrust_ball_min_axial_load",
        ],
    );
}
