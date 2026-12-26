use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part vessel_shell_hoop { in p_mpa: number
  in r_i_mm: number
  in s_mpa: number
  in e_joint: number
  in ca_mm: number
  in t_mm: number }
part vessel_shell_longitudinal { in p_mpa: number
  in r_i_mm: number
  in s_mpa: number
  in e_circ: number
  in ca_mm: number
  in t_mm: number }
part vessel_head_hemi { in p_mpa: number
  in r_i_mm: number
  in s_mpa: number
  in e_joint: number
  in ca_mm: number
  in t_mm: number }
part vessel_head_ellip { in p_mpa: number
  in d_i_mm: number
  in h_mm: number
  in s_mpa: number
  in e_joint: number
  in ca_mm: number
  in t_mm: number }
part vessel_head_tori { in p_mpa: number
  in l_i_mm: number
  in s_mpa: number
  in e_joint: number
  in ca_mm: number
  in t_mm: number
  in r_knuckle_mm: number }
part b313_straight_pipe { in p_mpa: number
  in d_o_mm: number
  in s_mpa: number
  in e_weld: number
  in w_factor: number
  in y_coeff: number
  in t_design_mm: number }
part pipe_mill_wall { in t_design_mm: number
  in c_corr_mm: number
  in c_mech_mm: number
  in mill_tol_pct: number
  in t_nom_mm: number }
part b313_pipe_bend { in p_mpa: number
  in d_o_mm: number
  in r_bend_mm: number
  in s_mpa: number
  in e_weld: number
  in w_factor: number
  in y_coeff: number
  in t_intrados_mm: number
  in t_extrados_mm: number }
part pipe_bend_ovality { in d_nom_mm: number
  in d_max_mm: number
  in d_min_mm: number
  in service: text }
part en13480_pipe { in p_mpa: number
  in d_o_mm: number
  in d_i_mm: number
  in f_mpa: number
  in z_factor: number
  in c1_mm: number
  in c2_mm: number
  in e_ord_mm: number }
part pipe_support_span { in dn: number
  in span_m: number
  in sag_mm: number
  in bending_mpa: number }
part nozzle_weld_joint { in exempt_unreinforced: flag
  in clear_dist_mm: number
  in t_min_mm: number
  in weld_throat_mm: number }
part vessel_hydro_test { in mawp_mpa: number
  in s_test_mpa: number
  in s_design_mpa: number
  in p_test_mpa: number }
part piping_hydro_test { in code: text
  in p_design_mpa: number
  in s_test_mpa: number
  in s_design_mpa: number
  in p_test_mpa: number }
"#;

#[test]
fn piping_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  p1 = vessel_shell_hoop {{ p_mpa = 1.0, r_i_mm = 500, s_mpa = 138, e_joint = 0.85, ca_mm = 1.5, t_mm = 6.5 }}
  p2 = vessel_shell_longitudinal {{ p_mpa = 1.0, r_i_mm = 500, s_mpa = 138, e_circ = 0.70, ca_mm = 1.5, t_mm = 4.5 }}
  p3 = vessel_head_hemi {{ p_mpa = 2.0, r_i_mm = 500, s_mpa = 138, e_joint = 1.0, ca_mm = 1.5, t_mm = 6.0 }}
  p4 = vessel_head_ellip {{ p_mpa = 2.0, d_i_mm = 1000, h_mm = 250, s_mpa = 138, e_joint = 1.0, ca_mm = 1.5, t_mm = 9.5 }}
  p5 = vessel_head_tori {{ p_mpa = 1.0, l_i_mm = 1000, s_mpa = 138, e_joint = 0.85, ca_mm = 1.5, t_mm = 10.0, r_knuckle_mm = 65 }}
  p6 = b313_straight_pipe {{ p_mpa = 4.0, d_o_mm = 114.3, s_mpa = 138, e_weld = 1.0, w_factor = 1.0, y_coeff = 0.4, t_design_mm = 2.0 }}
  p7 = pipe_mill_wall {{ t_design_mm = 3.0, c_corr_mm = 1.5, c_mech_mm = 0.5, mill_tol_pct = 12.5, t_nom_mm = 6.02 }}
  p8 = b313_pipe_bend {{ p_mpa = 4.0, d_o_mm = 114.3, r_bend_mm = 342.9, s_mpa = 138, e_weld = 1.0, w_factor = 1.0, y_coeff = 0.4, t_intrados_mm = 2.0, t_extrados_mm = 1.8 }}
  p9 = pipe_bend_ovality {{ d_nom_mm = 100, d_max_mm = 103, d_min_mm = 97, service = "internal" }}
  p10 = en13480_pipe {{ p_mpa = 2.0, d_o_mm = 114.3, d_i_mm = 102.3, f_mpa = 140, z_factor = 1.0, c1_mm = 1.0, c2_mm = 0.5, e_ord_mm = 3.0 }}
  p11 = pipe_support_span {{ dn = 100, span_m = 4.0, sag_mm = 2.0, bending_mpa = 12.0 }}
  p12 = nozzle_weld_joint {{ exempt_unreinforced = true, clear_dist_mm = 15.0, t_min_mm = 10.0, weld_throat_mm = 6.0 }}
  p13 = vessel_hydro_test {{ mawp_mpa = 2.0, s_test_mpa = 138, s_design_mpa = 120, p_test_mpa = 3.1 }}
  p14 = piping_hydro_test {{ code = "ASME_B31_3", p_design_mpa = 2.0, s_test_mpa = 138, s_design_mpa = 120, p_test_mpa = 3.6 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  p1 = vessel_shell_hoop {{ p_mpa = 1.0, r_i_mm = 500, s_mpa = 138, e_joint = 0.85, ca_mm = 1.5, t_mm = 5.0 }}
  p2 = vessel_shell_longitudinal {{ p_mpa = 1.0, r_i_mm = 500, s_mpa = 138, e_circ = 0.70, ca_mm = 1.5, t_mm = 3.5 }}
  p3 = vessel_head_hemi {{ p_mpa = 2.0, r_i_mm = 500, s_mpa = 138, e_joint = 1.0, ca_mm = 1.5, t_mm = 4.5 }}
  p4 = vessel_head_ellip {{ p_mpa = 2.0, d_i_mm = 1000, h_mm = 250, s_mpa = 138, e_joint = 1.0, ca_mm = 1.5, t_mm = 7.5 }}
  p5 = vessel_head_tori {{ p_mpa = 1.0, l_i_mm = 1000, s_mpa = 138, e_joint = 0.85, ca_mm = 1.5, t_mm = 8.0, r_knuckle_mm = 50 }}
  p6 = b313_straight_pipe {{ p_mpa = 4.0, d_o_mm = 114.3, s_mpa = 138, e_weld = 1.0, w_factor = 1.0, y_coeff = 0.4, t_design_mm = 1.2 }}
  p7 = pipe_mill_wall {{ t_design_mm = 3.0, c_corr_mm = 1.5, c_mech_mm = 0.5, mill_tol_pct = 12.5, t_nom_mm = 5.5 }}
  p8 = b313_pipe_bend {{ p_mpa = 4.0, d_o_mm = 114.3, r_bend_mm = 342.9, s_mpa = 138, e_weld = 1.0, w_factor = 1.0, y_coeff = 0.4, t_intrados_mm = 1.5, t_extrados_mm = 1.4 }}
  p9 = pipe_bend_ovality {{ d_nom_mm = 100, d_max_mm = 105, d_min_mm = 95, service = "internal" }}
  p10 = en13480_pipe {{ p_mpa = 2.0, d_o_mm = 114.3, d_i_mm = 102.3, f_mpa = 140, z_factor = 1.0, c1_mm = 1.0, c2_mm = 0.5, e_ord_mm = 2.0 }}
  p11 = pipe_support_span {{ dn = 100, span_m = 4.8, sag_mm = 3.0, bending_mpa = 18.0 }}
  p12 = nozzle_weld_joint {{ exempt_unreinforced = true, clear_dist_mm = 10.0, t_min_mm = 10.0, weld_throat_mm = 4.5 }}
  p13 = vessel_hydro_test {{ mawp_mpa = 2.0, s_test_mpa = 138, s_design_mpa = 120, p_test_mpa = 2.6 }}
  p14 = piping_hydro_test {{ code = "ASME_B31_3", p_design_mpa = 2.0, s_test_mpa = 138, s_design_mpa = 120, p_test_mpa = 3.0 }}
}}"#
    );
    assert_pack(
        "piping",
        "std/piping.arql",
        &good,
        &bad,
        &[
            "vessel_shell_hoop",
            "vessel_shell_longitudinal",
            "vessel_head_hemispherical",
            "vessel_head_ellipsoidal",
            "vessel_head_torispherical",
            "asme_b313_straight_pipe",
            "pipe_wall_mill_tolerance",
            "asme_b313_pipe_bend",
            "pipe_bend_ovality",
            "en13480_straight_pipe",
            "steel_pipe_support_span",
            "nozzle_weld_separation",
            "vessel_hydro_test_pressure",
            "piping_hydro_test_pressure",
        ],
    );
}
