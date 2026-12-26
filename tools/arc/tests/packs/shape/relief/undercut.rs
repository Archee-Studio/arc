use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part din509_e_s1 { in d1_mm: number
  in r_mm: number
  in t1_mm: number
  in f_mm: number }
part din509_e_s2 { in d1_mm: number
  in r_mm: number
  in t1_mm: number
  in f_mm: number }
part din509_f { in d1_mm: number
  in series: number
  in r_mm: number
  in t1_mm: number
  in t2_mm: number
  in f_mm: number
  in g_mm: number }
part din509_angles { in form: text
  in cyl_entry_angle_deg: number
  in shoulder_face_angle_deg: number }
part din509_tol { in r_err_mm: number
  in t1_err_mm: number
  in t2_err_mm: number
  in f_err_mm: number }
part din509_load_form { in d1_mm: number
  in form: text
  in alternating_fatigue: flag
  in r_mm: number }
part din509_shoulder { in d1_mm: number
  in d_shoulder_mm: number
  in t1_mm: number }
part din509_mating_chamfer { in r_undercut_mm: number
  in a_mate_chamfer_mm: number }
part din509_hollow_shaft { in d_outer_mm: number
  in form: text
  in t_wall_remaining_mm: number }
part din509_bore_relief { in d_bore_mm: number
  in t1_mm: number
  in d_groove_mm: number
  in t_wall_after_cut_mm: number }
part din76_ext_relief { in form: text
  in pitch_mm: number
  in d3_minor_mm: number
  in d_g_mm: number
  in g2_mm: number }
part thread_relief_std { in standard: text
  in short_form: flag
  in pitch_mm: number
  in g2_mm: number
  in mixed_on_drawing: flag }
part din76_int_relief { in size: text
  in form: text
  in d_g_mm: number
  in g_exit_mm: number }
part spigot_relief { in d_spigot_mm: number
  in spigot_len_mm: number
  in has_central_relief: flag
  in recess_depth_mm: number
  in flange_relief_present: flag }
"#;

#[test]
fn undercut_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  u1 = din509_e_s1 {{ d1_mm = 40, r_mm = 0.8, t1_mm = 0.3, f_mm = 2.5 }}
  u2 = din509_e_s2 {{ d1_mm = 40, r_mm = 0.6, t1_mm = 0.3, f_mm = 2.5 }}
  u3 = din509_f {{ d1_mm = 40, series = 1, r_mm = 0.8, t1_mm = 0.3, t2_mm = 0.2, f_mm = 2.5, g_mm = 2.3 }}
  u4 = din509_angles {{ form = "F", cyl_entry_angle_deg = 15, shoulder_face_angle_deg = 8 }}
  u5 = din509_tol {{ r_err_mm = 0.05, t1_err_mm = 0.05, t2_err_mm = 0.02, f_err_mm = 0.1 }}
  u6 = din509_load_form {{ d1_mm = 40, form = "H", alternating_fatigue = true, r_mm = 1.2 }}
  u7 = din509_shoulder {{ d1_mm = 40, d_shoulder_mm = 44, t1_mm = 0.3 }}
  u8 = din509_mating_chamfer {{ r_undercut_mm = 0.8, a_mate_chamfer_mm = 1.0 }}
  u9 = din509_hollow_shaft {{ d_outer_mm = 40, form = "F", t_wall_remaining_mm = 8.0 }}
  u10 = din509_bore_relief {{ d_bore_mm = 50, t1_mm = 0.3, d_groove_mm = 50.6, t_wall_after_cut_mm = 10.0 }}
  u11 = din76_ext_relief {{ form = "A", pitch_mm = 1.5, d3_minor_mm = 8.16, d_g_mm = 7.7, g2_mm = 5.2 }}
  u12 = thread_relief_std {{ standard = "ISO4755", short_form = false, pitch_mm = 1.5, g2_mm = 4.5, mixed_on_drawing = false }}
  u13 = din76_int_relief {{ size = "M10", form = "C", d_g_mm = 10.5, g_exit_mm = 7.8 }}
  u14 = spigot_relief {{ d_spigot_mm = 60, spigot_len_mm = 40, has_central_relief = true, recess_depth_mm = 0.8, flange_relief_present = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  u1 = din509_e_s1 {{ d1_mm = 40, r_mm = 0.4, t1_mm = 0.3, f_mm = 2.5 }}
  u2 = din509_e_s2 {{ d1_mm = 40, r_mm = 0.8, t1_mm = 0.3, f_mm = 2.5 }}
  u3 = din509_f {{ d1_mm = 40, series = 1, r_mm = 0.8, t1_mm = 0.3, t2_mm = 0.1, f_mm = 2.5, g_mm = 2.0 }}
  u4 = din509_angles {{ form = "F", cyl_entry_angle_deg = 20, shoulder_face_angle_deg = 12 }}
  u5 = din509_tol {{ r_err_mm = 0.2, t1_err_mm = -0.05, t2_err_mm = 0.1, f_err_mm = 0.3 }}
  u6 = din509_load_form {{ d1_mm = 40, form = "G", alternating_fatigue = true, r_mm = 0.4 }}
  u7 = din509_shoulder {{ d1_mm = 40, d_shoulder_mm = 41, t1_mm = 0.3 }}
  u8 = din509_mating_chamfer {{ r_undercut_mm = 0.8, a_mate_chamfer_mm = 0.6 }}
  u9 = din509_hollow_shaft {{ d_outer_mm = 40, form = "F", t_wall_remaining_mm = 4.0 }}
  u10 = din509_bore_relief {{ d_bore_mm = 50, t1_mm = 0.3, d_groove_mm = 51.0, t_wall_after_cut_mm = 5.0 }}
  u11 = din76_ext_relief {{ form = "B", pitch_mm = 1.5, d3_minor_mm = 8.16, d_g_mm = 8.5, g2_mm = 4.5 }}
  u12 = thread_relief_std {{ standard = "ISO4755", short_form = false, pitch_mm = 1.5, g2_mm = 5.2, mixed_on_drawing = true }}
  u13 = din76_int_relief {{ size = "M10", form = "C", d_g_mm = 10.0, g_exit_mm = 6.0 }}
  u14 = spigot_relief {{ d_spigot_mm = 60, spigot_len_mm = 40, has_central_relief = false, recess_depth_mm = 0.2, flange_relief_present = false }}
}}"#
    );
    assert_pack(
        "undercut",
        "std/undercut.arql",
        &good,
        &bad,
        &[
            "din509_form_e_series1",
            "din509_form_e_series2",
            "din509_form_f_normal",
            "din509_flank_angles",
            "din509_tolerances",
            "din509_fatigue_load_forms",
            "din509_shoulder_step_height",
            "din509_mating_chamfer_clearance",
            "din509_hollow_shaft_guard",
            "din509_bore_relief_wall",
            "din76_external_thread_undercut",
            "iso4755_din76_interchange",
            "din76_internal_thread_undercut",
            "spigot_dual_land_relief",
        ],
    );
}
