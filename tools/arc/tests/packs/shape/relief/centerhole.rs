use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part center_hole_a { in d1_mm: number
  in cone_angle_deg: number
  in d2_mm: number
  in t_min_mm: number }
part center_hole_b { in d1_mm: number
  in inner_cone_deg: number
  in protective_cone_deg: number
  in d2_mm: number
  in d3_mm: number
  in t_min_mm: number }
part center_hole_r { in d1_mm: number
  in d2_mm: number
  in t_min_mm: number
  in r_mm: number }
part center_hole_c { in d1_mm: number
  in d2_mm: number
  in d4_mm: number
  in d5_mm: number
  in b_mm: number
  in t_min_mm: number }
part center_hole_select { in d_end_mm: number
  in d1_mm: number }
part center_hole_symbol { in symbol_state: text
  in has_iso6411_callout: flag }
part center_hole_chamfer { in d_end_mm: number
  in c_chamfer_mm: number
  in d_outer_cone_mm: number }
part center_hole_protection { in hardness_hrc: number
  in cylindrical_ground: flag
  in form: text }
part center_hole_threaded { in d_end_mm: number
  in thread_d_mm: number }
part shaft_wrench_flat { in sw_mm: number
  in jaw_thickness_mm: number
  in sw_std_iso272: flag
  in l_flat_mm: number }
part wrench_flat_exit { in d_endmill_mm: number
  in adjacent_to_journal: flag
  in has_din509_undercut: flag
  in axial_clearance_mm: number }
part boring_bar_fit { in d_bore_mm: number
  in d_bar_mm: number }
part boring_bar_overhang { in material: text
  in d_bar_mm: number
  in l_overhang_mm: number
  in l_clamp_mm: number }
part milling_wall_access { in near_vertical_wall: flag
  in cutter_angle_deg: number
  in arbor_clears_wall: flag }
"#;

#[test]
fn centerhole_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  c1 = center_hole_a {{ d1_mm = 4.0, cone_angle_deg = 60, d2_mm = 8.5, t_min_mm = 3.5 }}
  c2 = center_hole_b {{ d1_mm = 4.0, inner_cone_deg = 60, protective_cone_deg = 120, d2_mm = 8.5, d3_mm = 12.5, t_min_mm = 3.5 }}
  c3 = center_hole_r {{ d1_mm = 6.3, d2_mm = 13.2, t_min_mm = 11.4, r_mm = 10.0 }}
  c4 = center_hole_c {{ d1_mm = 4.0, d2_mm = 8.5, d4_mm = 14.0, d5_mm = 16.0, b_mm = 1.7, t_min_mm = 7.4 }}
  c5 = center_hole_select {{ d_end_mm = 30, d1_mm = 3.15 }}
  c6 = center_hole_symbol {{ symbol_state = "required_remain", has_iso6411_callout = true }}
  c7 = center_hole_chamfer {{ d_end_mm = 25, c_chamfer_mm = 1.5, d_outer_cone_mm = 12.5 }}
  c8 = center_hole_protection {{ hardness_hrc = 58, cylindrical_ground = true, form = "B" }}
  c9 = center_hole_threaded {{ d_end_mm = 50, thread_d_mm = 16 }}
  c10 = shaft_wrench_flat {{ sw_mm = 24, jaw_thickness_mm = 10, sw_std_iso272 = true, l_flat_mm = 16 }}
  c11 = wrench_flat_exit {{ d_endmill_mm = 12, adjacent_to_journal = true, has_din509_undercut = true, axial_clearance_mm = 2 }}
  c12 = boring_bar_fit {{ d_bore_mm = 40, d_bar_mm = 25 }}
  c13 = boring_bar_overhang {{ material = "carbide", d_bar_mm = 20, l_overhang_mm = 120, l_clamp_mm = 85 }}
  c14 = milling_wall_access {{ near_vertical_wall = true, cutter_angle_deg = 90, arbor_clears_wall = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  c1 = center_hole_a {{ d1_mm = 4.0, cone_angle_deg = 90, d2_mm = 8.0, t_min_mm = 2.0 }}
  c2 = center_hole_b {{ d1_mm = 4.0, inner_cone_deg = 60, protective_cone_deg = 90, d2_mm = 8.5, d3_mm = 11.0, t_min_mm = 3.0 }}
  c3 = center_hole_r {{ d1_mm = 6.3, d2_mm = 13.0, t_min_mm = 9.0, r_mm = 8.0 }}
  c4 = center_hole_c {{ d1_mm = 4.0, d2_mm = 8.5, d4_mm = 13.0, d5_mm = 15.0, b_mm = 1.0, t_min_mm = 5.0 }}
  c5 = center_hole_select {{ d_end_mm = 30, d1_mm = 1.6 }}
  c6 = center_hole_symbol {{ symbol_state = "required_remain", has_iso6411_callout = false }}
  c7 = center_hole_chamfer {{ d_end_mm = 16, c_chamfer_mm = 2.0, d_outer_cone_mm = 12.5 }}
  c8 = center_hole_protection {{ hardness_hrc = 58, cylindrical_ground = true, form = "A" }}
  c9 = center_hole_threaded {{ d_end_mm = 50, thread_d_mm = 8 }}
  c10 = shaft_wrench_flat {{ sw_mm = 24, jaw_thickness_mm = 10, sw_std_iso272 = true, l_flat_mm = 10 }}
  c11 = wrench_flat_exit {{ d_endmill_mm = 12, adjacent_to_journal = true, has_din509_undercut = false, axial_clearance_mm = 2 }}
  c12 = boring_bar_fit {{ d_bore_mm = 40, d_bar_mm = 36 }}
  c13 = boring_bar_overhang {{ material = "steel", d_bar_mm = 20, l_overhang_mm = 120, l_clamp_mm = 50 }}
  c14 = milling_wall_access {{ near_vertical_wall = true, cutter_angle_deg = 45, arbor_clears_wall = false }}
}}"#
    );
    assert_pack(
        "centerhole",
        "std/centerhole.arql",
        &good,
        &bad,
        &[
            "din332_form_a_dims",
            "din332_form_b_dims",
            "din332_form_r_dims",
            "din332_form_c_dims",
            "din332_pilot_selection",
            "iso6411_retention_symbol",
            "shaft_end_chamfer_clearance",
            "hardened_shaft_protected_cone",
            "din332_threaded_center_hole",
            "shaft_wrench_flat_length",
            "wrench_flat_exit_clearance",
            "boring_bar_radial_clearance",
            "boring_bar_overhang_limit",
            "shoulder_milling_cutter_clearance",
        ],
    );
}
