use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part hex_corners_ratio { in thread: text
  in s_nom_mm: number
  in e_nom_mm: number
  in e_min_mm: number }
part hex_three_face { in e_mm: number
  in visible_faces: number
  in w_total_mm: number
  in w_left_mm: number
  in w_center_mm: number
  in w_right_mm: number }
part hex_two_face { in s_mm: number
  in visible_faces: number
  in angle_offset_deg: number
  in w_total_mm: number
  in w_left_mm: number
  in w_right_mm: number }
part hex_crown_arc { in d_mm: number
  in r_center_mm: number
  in outer_bevel_deg: number
  in side_arc_tangent: flag }
part hex_head_iso { in thread: text
  in k_mm: number
  in s_mm: number }
part hex_bolt_thread { in d_mm: number
  in l_mm: number
  in b_mm: number }
part hex_full_thread { in a_max_mm: number
  in effective_shank_mm: number
  in thread_start_mm: number
  in grade: text }
part hex_nut_iso4032 { in thread: text
  in m_mm: number }
part hex_nut_iso4035 { in thread: text
  in m_mm: number
  in both_faces_chamfered: flag }
part fastener_end_iso4753 { in end_code: text
  in pitch_mm: number
  in u_incomplete_mm: number
  in point_chamfer_deg: number }
part set_screw_point { in din: text
  in iso: text
  in end_code: text
  in long_dog: flag
  in alloy_class: text
  in hrc: number }
part jacking_screw_pair { in screw_std: text
  in nut_std: text
  in full_thread: flag
  in screw_d_mm: number
  in nut_d_mm: number
  in screw_pitch_mm: number
  in nut_pitch_mm: number }
part washer_din_spec { in std: text
  in thread: text
  in high_tensile_8_8_plus: flag
  in h_free_mm: number
  in compressed_mm: number
  in type_a: flag
  in end_angle_deg: number
  in d1_mm: number
  in d2_mm: number
  in s_mm: number }
part km_locknut { in size: text
  in slot_count: number
  in has_shaft_keyway: flag
  in new_mb_washer: flag
  in d_mm: number
  in h_mm: number
  in mb_s_mm: number }
"#;

#[test]
fn hex_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  x1 = hex_corners_ratio {{ thread = "M10", s_nom_mm = 16.0, e_nom_mm = 18.475, e_min_mm = 17.77 }}
  x2 = hex_three_face {{ e_mm = 20.0, visible_faces = 3, w_total_mm = 20.0, w_left_mm = 5.0, w_center_mm = 10.0, w_right_mm = 5.0 }}
  x3 = hex_two_face {{ s_mm = 16.0, visible_faces = 2, angle_offset_deg = 90.0, w_total_mm = 16.0, w_left_mm = 8.0, w_right_mm = 8.0 }}
  x4 = hex_crown_arc {{ d_mm = 10.0, r_center_mm = 15.0, outer_bevel_deg = 30.0, side_arc_tangent = true }}
  x5 = hex_head_iso {{ thread = "M10", k_mm = 6.4, s_mm = 16.0 }}
  x6 = hex_bolt_thread {{ d_mm = 10.0, l_mm = 100.0, b_mm = 26.0 }}
  x7 = hex_full_thread {{ a_max_mm = 3.0, effective_shank_mm = 0.0, thread_start_mm = 2.0, grade = "A" }}
  x8 = hex_nut_iso4032 {{ thread = "M12", m_mm = 10.8 }}
  x9 = hex_nut_iso4035 {{ thread = "M12", m_mm = 6.0, both_faces_chamfered = true }}
  x10 = fastener_end_iso4753 {{ end_code = "CP", pitch_mm = 1.5, u_incomplete_mm = 2.5, point_chamfer_deg = 45.0 }}
  x11 = set_screw_point {{ din = "DIN915", iso = "ISO4028", end_code = "SD", long_dog = false, alloy_class = "45H", hrc = 48 }}
  x12 = jacking_screw_pair {{ screw_std = "ISO4017", nut_std = "ISO4035", full_thread = true, screw_d_mm = 12, nut_d_mm = 12, screw_pitch_mm = 1.75, nut_pitch_mm = 1.75 }}
  x13 = washer_din_spec {{ std = "DIN127", thread = "M10", high_tensile_8_8_plus = false, h_free_mm = 4.4, compressed_mm = 2.2, type_a = true, end_angle_deg = 65.0, d1_mm = 10.2, d2_mm = 18.1, s_mm = 2.2 }}
  x14 = km_locknut {{ size = "KM10", slot_count = 4, has_shaft_keyway = true, new_mb_washer = true, d_mm = 70, h_mm = 11, mb_s_mm = 1.25 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  x1 = hex_corners_ratio {{ thread = "M10", s_nom_mm = 16.0, e_nom_mm = 18.475, e_min_mm = 17.0 }}
  x2 = hex_three_face {{ e_mm = 20.0, visible_faces = 3, w_total_mm = 20.0, w_left_mm = 6.0, w_center_mm = 8.0, w_right_mm = 6.0 }}
  x3 = hex_two_face {{ s_mm = 16.0, visible_faces = 2, angle_offset_deg = 60.0, w_total_mm = 16.0, w_left_mm = 8.0, w_right_mm = 8.0 }}
  x4 = hex_crown_arc {{ d_mm = 10.0, r_center_mm = 12.0, outer_bevel_deg = 45.0, side_arc_tangent = false }}
  x5 = hex_head_iso {{ thread = "M10", k_mm = 6.4, s_mm = 17.0 }}
  x6 = hex_bolt_thread {{ d_mm = 10.0, l_mm = 100.0, b_mm = 32.0 }}
  x7 = hex_full_thread {{ a_max_mm = 3.0, effective_shank_mm = 10.0, thread_start_mm = 2.0, grade = "A" }}
  x8 = hex_nut_iso4032 {{ thread = "M12", m_mm = 9.0 }}
  x9 = hex_nut_iso4035 {{ thread = "M12", m_mm = 7.0, both_faces_chamfered = false }}
  x10 = fastener_end_iso4753 {{ end_code = "CP", pitch_mm = 1.5, u_incomplete_mm = 4.0, point_chamfer_deg = 30.0 }}
  x11 = set_screw_point {{ din = "DIN915", iso = "ISO4026", end_code = "FL", long_dog = false, alloy_class = "45H", hrc = 40 }}
  x12 = jacking_screw_pair {{ screw_std = "ISO4014", nut_std = "ISO4032", full_thread = false, screw_d_mm = 12, nut_d_mm = 12, screw_pitch_mm = 1.75, nut_pitch_mm = 1.75 }}
  x13 = washer_din_spec {{ std = "DIN127", thread = "M10", high_tensile_8_8_plus = true, h_free_mm = 3.0, compressed_mm = 2.2, type_a = true, end_angle_deg = 45.0, d1_mm = 10.2, d2_mm = 18.1, s_mm = 2.2 }}
  x14 = km_locknut {{ size = "KM10", slot_count = 6, has_shaft_keyway = false, new_mb_washer = false, d_mm = 70, h_mm = 11, mb_s_mm = 1.25 }}
}}"#
    );
    assert_pack(
        "hex",
        "std/hex.arql",
        &good,
        &bad,
        &[
            "hex_across_corners_ratio",
            "hex_three_face_projection",
            "hex_two_face_projection",
            "hex_crown_chamfer_arc",
            "hex_iso_head_wrench",
            "hex_bolt_thread_length",
            "hex_full_thread_coverage",
            "hex_nut_style1_height",
            "hex_thin_jam_nut_height",
            "fastener_end_shape_iso4753",
            "set_screw_point_iso",
            "jacking_screw_jam_nut_pair",
            "washer_din125_din127",
            "km_locknut_din981",
        ],
    );
}
