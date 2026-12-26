use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part brg_hertz_stress { in kind: text
  in p0_mpa: number }
part brg_perm_deformation { in d_w_mm: number
  in delta_perm_mm: number }
part dgbb_speed_factor { in d_bore_mm: number
  in d_outer_mm: number
  in n_rpm: number
  in lube: text }
part trb_speed_factor { in d_bore_mm: number
  in d_outer_mm: number
  in n_rpm: number
  in lube: text }
part crb_speed_factor { in d_bore_mm: number
  in d_outer_mm: number
  in n_rpm: number
  in lube: text }
part special_speed_factor { in mode: text
  in d_m_mm: number
  in n_rpm: number }
part helical_mesh_force { in d_p_mm: number
  in torque_nm: number
  in beta_deg: number
  in alpha_n_deg: number
  in f_t_n: number
  in f_a_n: number
  in f_r_n: number }
part worm_mesh_force { in d2_mm: number
  in t2_nm: number
  in alpha_n_deg: number
  in f_a1_n: number
  in f_r1_n: number }
part worm_efficiency { in gamma_deg: number
  in mu: number
  in eta: number
  in safety_critical: flag
  in has_mechanical_brake: flag }
part shaft_axial_state { in l_compressed_mm: number
  in high_primary_thrust: flag
  in in_tension: flag
  in buckling_checked: flag }
part brg_friction_loss { in mu: number
  in p_n: number
  in d_mm: number
  in n_rpm: number
  in m_nmm: number
  in q_brg_w: number }
part brg_mu_screening { in kind: text
  in mu: number }
part brg_thermal_ref { in kind: text
  in c0_n: number
  in theta_r_c: number
  in theta_ar_c: number
  in p1r_n: number }
part gear_overhang { in double_helical: flag
  in l_span_mm: number
  in l_overhang_mm: number
  in f_mesh_n: number
  in f_r_near_n: number
  in f_a_net_n: number }
"#;

#[test]
fn brgphys_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  p1 = brg_hertz_stress {{ kind = "roller", p0_mpa = 3800 }}
  p2 = brg_perm_deformation {{ d_w_mm = 10, delta_perm_mm = 0.0008 }}
  p3 = dgbb_speed_factor {{ d_bore_mm = 40, d_outer_mm = 80, n_rpm = 5000, lube = "grease" }}
  p4 = trb_speed_factor {{ d_bore_mm = 40, d_outer_mm = 80, n_rpm = 4000, lube = "oil_bath" }}
  p5 = crb_speed_factor {{ d_bore_mm = 40, d_outer_mm = 80, n_rpm = 8000, lube = "oil_bath" }}
  p6 = special_speed_factor {{ mode = "srb_oil_bath", d_m_mm = 100, n_rpm = 2500 }}
  p7 = helical_mesh_force {{ d_p_mm = 100, torque_nm = 100, beta_deg = 15, alpha_n_deg = 20, f_t_n = 2000, f_a_n = 535.9, f_r_n = 753.6 }}
  p8 = worm_mesh_force {{ d2_mm = 100, t2_nm = 200, alpha_n_deg = 20, f_a1_n = 4000, f_r1_n = 1455.9 }}
  p9 = worm_efficiency {{ gamma_deg = 15, mu = 0.1, eta = 0.7087, safety_critical = false, has_mechanical_brake = false }}
  p10 = shaft_axial_state {{ l_compressed_mm = 200, high_primary_thrust = true, in_tension = true, buckling_checked = false }}
  p11 = brg_friction_loss {{ mu = 0.0015, p_n = 5000, d_mm = 50, n_rpm = 1000, m_nmm = 187.5, q_brg_w = 19.635 }}
  p12 = brg_mu_screening {{ kind = "crb", mu = 0.0011 }}
  p13 = brg_thermal_ref {{ kind = "radial", c0_n = 20000, theta_r_c = 70, theta_ar_c = 20, p1r_n = 1000 }}
  p14 = gear_overhang {{ double_helical = false, l_span_mm = 200, l_overhang_mm = 50, f_mesh_n = 1000, f_r_near_n = 1250, f_a_net_n = 0 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  p1 = brg_hertz_stress {{ kind = "roller", p0_mpa = 4500 }}
  p2 = brg_perm_deformation {{ d_w_mm = 10, delta_perm_mm = 0.002 }}
  p3 = dgbb_speed_factor {{ d_bore_mm = 40, d_outer_mm = 80, n_rpm = 9000, lube = "grease" }}
  p4 = trb_speed_factor {{ d_bore_mm = 40, d_outer_mm = 80, n_rpm = 8000, lube = "oil_bath" }}
  p5 = crb_speed_factor {{ d_bore_mm = 40, d_outer_mm = 80, n_rpm = 15000, lube = "oil_bath" }}
  p6 = special_speed_factor {{ mode = "srb_oil_bath", d_m_mm = 100, n_rpm = 5000 }}
  p7 = helical_mesh_force {{ d_p_mm = 100, torque_nm = 100, beta_deg = 15, alpha_n_deg = 20, f_t_n = 2000, f_a_n = 200, f_r_n = 500 }}
  p8 = worm_mesh_force {{ d2_mm = 100, t2_nm = 200, alpha_n_deg = 20, f_a1_n = 2000, f_r1_n = 500 }}
  p9 = worm_efficiency {{ gamma_deg = 4, mu = 0.1, eta = 0.70, safety_critical = true, has_mechanical_brake = false }}
  p10 = shaft_axial_state {{ l_compressed_mm = 200, high_primary_thrust = true, in_tension = false, buckling_checked = false }}
  p11 = brg_friction_loss {{ mu = 0.0015, p_n = 5000, d_mm = 50, n_rpm = 1000, m_nmm = 100, q_brg_w = 5 }}
  p12 = brg_mu_screening {{ kind = "crb", mu = 0.0025 }}
  p13 = brg_thermal_ref {{ kind = "radial", c0_n = 20000, theta_r_c = 90, theta_ar_c = 20, p1r_n = 2000 }}
  p14 = gear_overhang {{ double_helical = false, l_span_mm = 200, l_overhang_mm = 100, f_mesh_n = 1000, f_r_near_n = 1100, f_a_net_n = 0 }}
}}"#
    );
    assert_pack(
        "brgphys",
        "std/brgphys.arql",
        &good,
        &bad,
        &[
            "iso76_hertzian_stress_limit",
            "iso76_plastic_deformation",
            "dgbb_ndm_speed_factor",
            "trb_ndm_speed_factor",
            "crb_ndm_speed_factor",
            "acbb_srb_ndm_speed_factor",
            "helical_gear_bearing_forces",
            "worm_shaft_thrust_coupling",
            "worm_efficiency_self_lock",
            "locating_tension_buckling_guard",
            "bearing_friction_torque_heat",
            "bearing_friction_coeff_table",
            "iso15312_thermal_speed_baseline",
            "cantilevered_pinion_overhang",
        ],
    );
}
