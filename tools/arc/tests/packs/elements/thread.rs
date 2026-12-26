use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part blind_tapped_hole { in pitch_mm: number
  in d_drill_mm: number
  in tip_angle_deg: number
  in is_roll_form: flag
  in l_thread_mm: number
  in l_drill_mm: number }
part thread_runout { in pitch_mm: number
  in runout_type: text
  in e_runout_mm: number }
part thread_undercut { in pitch_mm: number
  in undercut_type: text
  in width_g_mm: number
  in d_g_tol: text }
part thread_engagement { in d_mm: number
  in pitch_mm: number
  in host_material: text
  in l_e_mm: number }
part thread_strip_check { in a_t_mm2: number
  in k_n_max_mm: number
  in threads_per_mm: number
  in e_s_min_mm: number
  in l_e_mm: number
  in f_bolt_tensile_n: number
  in f_strip_n: number }
part bolt_protrusion { in pitch_mm: number
  in is_locknut: flag
  in protrusion_mm: number }
part dowel_pin_fit { in duty: text
  in hole_process: text
  in fit_pair: text
  in entry_chamfer_mm: number
  in entry_chamfer_deg: number }
part dowel_engagement { in d_mm: number
  in eng_base_mm: number
  in eng_mate_mm: number
  in is_blind: flag
  in blind_extra_depth_mm: number }
part dowel_layout { in d_mm: number
  in t_flange_mm: number
  in edge_dist_mm: number
  in inter_pin_mm: number
  in spread_mm: number
  in two_pin_tight: flag
  in uses_diamond_pin: flag }
part blind_dowel_vent { in is_blind: flag
  in is_press_fit: flag
  in has_flat_vent_dowel: flag
  in has_cross_vent_hole: flag
  in is_iso8735_pull_dowel: flag }
part socket_clearance { in od_socket_1_mm: number
  in od_socket_2_mm: number
  in has_neighbor: flag
  in center_to_wall_mm: number
  in center_to_center_mm: number }
part cap_screw_counterbore { in d_head_max_mm: number
  in h_head_mm: number
  in c_bore_d_mm: number
  in c_depth_mm: number }
part open_wrench_access { in across_flats_mm: number
  in jaw_offset_deg: number
  in swing_arc_deg: number
  in head_thickness_mm: number }
"#;

#[test]
fn thread_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  bh = blind_tapped_hole {{ pitch_mm = 1.0, d_drill_mm = 5.0, tip_angle_deg = 118, is_roll_form = false, l_thread_mm = 12, l_drill_mm = 17.5 }}
  tr = thread_runout {{ pitch_mm = 1.5, runout_type = "normal", e_runout_mm = 4.5 }}
  tu = thread_undercut {{ pitch_mm = 1.5, undercut_type = "C", width_g_mm = 5.25, d_g_tol = "h13" }}
  te = thread_engagement {{ d_mm = 10, pitch_mm = 1.5, host_material = "aluminum", l_e_mm = 20 }}
  ts = thread_strip_check {{ a_t_mm2 = 58.0, k_n_max_mm = 8.676, threads_per_mm = 0.6667, e_s_min_mm = 8.862, l_e_mm = 10.0, f_bolt_tensile_n = 46000, f_strip_n = 55000 }}
  bp = bolt_protrusion {{ pitch_mm = 1.5, is_locknut = true, protrusion_mm = 5.0 }}
  df = dowel_pin_fit {{ duty = "permanent", hole_process = "reamed_H7", fit_pair = "H7/m6", entry_chamfer_mm = 0.3, entry_chamfer_deg = 45 }}
  de = dowel_engagement {{ d_mm = 8, eng_base_mm = 14, eng_mate_mm = 12, is_blind = true, blind_extra_depth_mm = 1.0 }}
  dl = dowel_layout {{ d_mm = 8, t_flange_mm = 15, edge_dist_mm = 16, inter_pin_mm = 30, spread_mm = 60, two_pin_tight = true, uses_diamond_pin = true }}
  dv = blind_dowel_vent {{ is_blind = true, is_press_fit = true, has_flat_vent_dowel = true, has_cross_vent_hole = false, is_iso8735_pull_dowel = false }}
  sc = socket_clearance {{ od_socket_1_mm = 24.0, od_socket_2_mm = 24.0, has_neighbor = true, center_to_wall_mm = 14.5, center_to_center_mm = 27.0 }}
  cb = cap_screw_counterbore {{ d_head_max_mm = 16.0, h_head_mm = 10.0, c_bore_d_mm = 18.0, c_depth_mm = 10.0 }}
  ow = open_wrench_access {{ across_flats_mm = 16.0, jaw_offset_deg = 15, swing_arc_deg = 30, head_thickness_mm = 10.0 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  bh = blind_tapped_hole {{ pitch_mm = 1.0, d_drill_mm = 5.0, tip_angle_deg = 118, is_roll_form = false, l_thread_mm = 12, l_drill_mm = 13.0 }}
  tr = thread_runout {{ pitch_mm = 1.5, runout_type = "normal", e_runout_mm = 2.0 }}
  tu = thread_undercut {{ pitch_mm = 1.5, undercut_type = "C", width_g_mm = 3.0, d_g_tol = "h9" }}
  te = thread_engagement {{ d_mm = 10, pitch_mm = 1.5, host_material = "aluminum", l_e_mm = 10 }}
  ts = thread_strip_check {{ a_t_mm2 = 58.0, k_n_max_mm = 8.676, threads_per_mm = 0.6667, e_s_min_mm = 8.862, l_e_mm = 5.0, f_bolt_tensile_n = 46000, f_strip_n = 30000 }}
  bp = bolt_protrusion {{ pitch_mm = 1.5, is_locknut = true, protrusion_mm = 2.0 }}
  df = dowel_pin_fit {{ duty = "permanent", hole_process = "drilled", fit_pair = "H7/h6", entry_chamfer_mm = 0.0, entry_chamfer_deg = 30 }}
  de = dowel_engagement {{ d_mm = 8, eng_base_mm = 8, eng_mate_mm = 8, is_blind = true, blind_extra_depth_mm = 0.0 }}
  dl = dowel_layout {{ d_mm = 8, t_flange_mm = 15, edge_dist_mm = 8, inter_pin_mm = 16, spread_mm = 30, two_pin_tight = true, uses_diamond_pin = false }}
  dv = blind_dowel_vent {{ is_blind = true, is_press_fit = true, has_flat_vent_dowel = false, has_cross_vent_hole = false, is_iso8735_pull_dowel = false }}
  sc = socket_clearance {{ od_socket_1_mm = 24.0, od_socket_2_mm = 24.0, has_neighbor = true, center_to_wall_mm = 10.0, center_to_center_mm = 20.0 }}
  cb = cap_screw_counterbore {{ d_head_max_mm = 16.0, h_head_mm = 10.0, c_bore_d_mm = 16.2, c_depth_mm = 8.0 }}
  ow = open_wrench_access {{ across_flats_mm = 16.0, jaw_offset_deg = 0, swing_arc_deg = 15, head_thickness_mm = 14.0 }}
}}"#
    );
    assert_pack(
        "thread",
        "std/thread.arql",
        &good,
        &bad,
        &[
            "blind_tapped_hole_depth",
            "thread_runout_din76",
            "thread_undercut_din76",
            "thread_engagement_by_material",
            "thread_stripping_safety_h28",
            "bolt_thread_protrusion",
            "dowel_pin_fit_selection",
            "dowel_pin_engagement_depth",
            "dowel_pin_layout_spacing",
            "blind_dowel_air_vent",
            "hex_socket_radial_clearance",
            "shcs_counterbore_iso4762",
            "open_end_wrench_swing",
        ],
    );
}
