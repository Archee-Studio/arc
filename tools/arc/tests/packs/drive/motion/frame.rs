use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part bolted_plate_edge { in d0_mm: number
  in e1_mm: number
  in e2_mm: number
  in is_slotted: flag
  in e3_mm: number
  in e4_mm: number }
part bolted_plate_spacing { in d0_mm: number
  in p1_mm: number
  in p2_mm: number }
part bolted_plate_max { in t_mm: number
  in is_compression: flag
  in is_exposed: flag
  in p1_mm: number
  in p2_mm: number
  in e1_mm: number
  in e2_mm: number }
part bolted_tension_row { in t_mm: number
  in is_tension: flag
  in is_inner_row: flag
  in p1_mm: number }
part fit_bolt_joint { in is_fit_bolt: flag
  in t_plate_mm: number
  in thread_in_shear_plane: flag
  in thread_in_bearing_mm: number }
part steel_internal_wall { in fy_mpa: number
  in c_mm: number
  in t_mm: number
  in load_mode: text
  in target_class: number }
part steel_outstand_flange { in fy_mpa: number
  in c_mm: number
  in t_mm: number
  in target_class: number }
part structural_fillet_weld { in t_min_mm: number
  in a_throat_mm: number
  in l_eff_mm: number }
part aisc_fillet_weld { in t_min_mm: number
  in w_leg_mm: number }
part gusset_plate { in d_b_mm: number
  in l_conn_mm: number
  in l_w_mm: number
  in t_member_mm: number
  in t_gusset_mm: number
  in p_r_n: number
  in phi_rn_n: number }
part corner_gusset { in b_member_mm: number
  in l_gusset_leg_mm: number }
part extrusion_beam { in l_mm: number
  in e_mpa: number
  in i_mm4: number
  in load_type: text
  in frame_class: text
  in f_n: number
  in q_n_per_mm: number }
"#;

#[test]
fn frame_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  be = bolted_plate_edge {{ d0_mm = 18, e1_mm = 25, e2_mm = 25, is_slotted = true, e3_mm = 30, e4_mm = 30 }}
  bs = bolted_plate_spacing {{ d0_mm = 18, p1_mm = 45, p2_mm = 50 }}
  bm = bolted_plate_max {{ t_mm = 10, is_compression = true, is_exposed = true, p1_mm = 120, p2_mm = 120, e1_mm = 70, e2_mm = 70 }}
  bt = bolted_tension_row {{ t_mm = 10, is_tension = true, is_inner_row = true, p1_mm = 250 }}
  fb = fit_bolt_joint {{ is_fit_bolt = true, t_plate_mm = 15, thread_in_shear_plane = false, thread_in_bearing_mm = 4 }}
  iw = steel_internal_wall {{ fy_mpa = 355, c_mm = 240, t_mm = 10, load_mode = "compression", target_class = 1 }}
  of = steel_outstand_flange {{ fy_mpa = 355, c_mm = 70, t_mm = 10, target_class = 1 }}
  fw = structural_fillet_weld {{ t_min_mm = 10, a_throat_mm = 5, l_eff_mm = 40 }}
  aw = aisc_fillet_weld {{ t_min_mm = 12, w_leg_mm = 5 }}
  gp = gusset_plate {{ d_b_mm = 100, l_conn_mm = 150, l_w_mm = 273.21, t_member_mm = 10, t_gusset_mm = 10, p_r_n = 180000, phi_rn_n = 220000 }}
  cg = corner_gusset {{ b_member_mm = 40, l_gusset_leg_mm = 90 }}
  eb = extrusion_beam {{ l_mm = 1000, e_mpa = 69000, i_mm4 = 90000, load_type = "point", frame_class = "precision", f_n = 500, q_n_per_mm = 0 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  be = bolted_plate_edge {{ d0_mm = 18, e1_mm = 18, e2_mm = 18, is_slotted = true, e3_mm = 20, e4_mm = 20 }}
  bs = bolted_plate_spacing {{ d0_mm = 18, p1_mm = 30, p2_mm = 35 }}
  bm = bolted_plate_max {{ t_mm = 10, is_compression = true, is_exposed = true, p1_mm = 180, p2_mm = 180, e1_mm = 90, e2_mm = 90 }}
  bt = bolted_tension_row {{ t_mm = 10, is_tension = true, is_inner_row = true, p1_mm = 320 }}
  fb = fit_bolt_joint {{ is_fit_bolt = true, t_plate_mm = 15, thread_in_shear_plane = true, thread_in_bearing_mm = 8 }}
  iw = steel_internal_wall {{ fy_mpa = 355, c_mm = 300, t_mm = 10, load_mode = "compression", target_class = 1 }}
  of = steel_outstand_flange {{ fy_mpa = 355, c_mm = 90, t_mm = 10, target_class = 1 }}
  fw = structural_fillet_weld {{ t_min_mm = 10, a_throat_mm = 2.5, l_eff_mm = 20 }}
  aw = aisc_fillet_weld {{ t_min_mm = 12, w_leg_mm = 3 }}
  gp = gusset_plate {{ d_b_mm = 100, l_conn_mm = 150, l_w_mm = 200, t_member_mm = 10, t_gusset_mm = 5, p_r_n = 250000, phi_rn_n = 220000 }}
  cg = corner_gusset {{ b_member_mm = 40, l_gusset_leg_mm = 60 }}
  eb = extrusion_beam {{ l_mm = 1000, e_mpa = 69000, i_mm4 = 90000, load_type = "point", frame_class = "precision", f_n = 700, q_n_per_mm = 0 }}
}}"#
    );
    assert_pack(
        "frame",
        "std/frame.arql",
        &good,
        &bad,
        &[
            "frame_bolt_edge_distance",
            "frame_bolt_min_spacing",
            "frame_bolt_max_compression_exposed",
            "frame_bolt_max_tension_spacing",
            "frame_fit_bolt_thread_exclusion",
            "frame_internal_web_slenderness",
            "frame_outstand_flange_slenderness",
            "frame_fillet_weld_throat",
            "frame_fillet_weld_min_length",
            "frame_aisc_min_weld_leg",
            "frame_gusset_whitmore_check",
            "frame_corner_gusset_leg",
            "frame_aluminum_beam_deflection",
        ],
    );
}

#[test]
fn frame_pack_udl_and_thin_weld() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  aw = aisc_fillet_weld {{ t_min_mm = 2, w_leg_mm = 2 }}
  eb = extrusion_beam {{ l_mm = 1000, e_mpa = 69000, i_mm4 = 90000, load_type = "udl", frame_class = "general", f_n = 0, q_n_per_mm = 0.5 }}
  iw = steel_internal_wall {{ fy_mpa = 235, c_mm = 1200, t_mm = 10, load_mode = "pure_bending", target_class = 3 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("frame_alt", &body, "std/frame.arql");
    assert!(failed.is_empty(), "frame_alt failed: {failed:?}");
    assert_eq!(
        passed,
        vec![
            "frame_aisc_min_weld_leg",
            "frame_aluminum_beam_deflection",
            "frame_internal_web_slenderness",
        ]
    );
}
