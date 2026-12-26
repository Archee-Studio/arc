use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part breather_vents { in n_holes: number
  in d_vent_mm: number
  in off_silhouette_deg: number }
part breather_baffle { in d_vent_mm: number
  in baffle_overlap_mm: number
  in direct_line_of_sight: flag
  in has_drain_return_hole: flag }
part breather_cap { in cap_overhang_mm: number
  in delta_p_bar: number }
part breather_port { in oil_volume_l: number
  in port_thread: text }
part din7603_ring { in form: text
  in thread_od_mm: number
  in single_use: flag
  in ring_id_mm: number
  in ring_od_mm: number
  in collar_od_mm: number
  in s_mm: number }
part plug_thread_relief { in form: text
  in pitch_mm: number
  in ring_s_mm: number
  in g2_mm: number
  in neck_drop_mm: number }
part oil_dipstick_mount { in angle_deg: number
  in boss_normal_to_stick: flag
  in has_seal_washer: flag }
part oil_level_band { in z_min_mm: number
  in z_max_mm: number
  in z_sump_floor_mm: number
  in z_lowest_ball_center_mm: number }
part sight_glass_mount { in din3852_match: flag
  in has_radial_oring_groove: flag
  in temp_c: number
  in wall_mm: number
  in has_locknut_gn7430: flag }
part drain_plug_din908 { in thread: text
  in d2_mm: number
  in thread_len_mm: number
  in s_mm: number
  in wrench_swing_mm: number }
part sump_floor_drain { in slope_deg: number
  in drain_at_lowest: flag }
part drain_plug_boss { in material: text
  in d_thread_mm: number
  in washer_od_mm: number
  in d_boss_mm: number
  in face_perp_deg: number
  in thread_depth_mm: number }
part magnetic_drain_plug { in tip_clearance_mm: number }
part inspection_opening { in center_dist_mm: number
  in opening_span_mm: number
  in gasket_mm: number
  in d_bolt_mm: number
  in bolt_pitch_mm: number
  in breather_at_highest_point: flag }
"#;

#[test]
fn breather_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  b1 = breather_vents {{ n_holes = 4, d_vent_mm = 2.5, off_silhouette_deg = 30 }}
  b2 = breather_baffle {{ d_vent_mm = 2.5, baffle_overlap_mm = 4.5, direct_line_of_sight = false, has_drain_return_hole = true }}
  b3 = breather_cap {{ cap_overhang_mm = 3.0, delta_p_bar = 0.15 }}
  b4 = breather_port {{ oil_volume_l = 20, port_thread = "G3/8" }}
  b5 = din7603_ring {{ form = "A", thread_od_mm = 16, single_use = true, ring_id_mm = 16.3, ring_od_mm = 20, collar_od_mm = 21, s_mm = 1.5 }}
  b6 = plug_thread_relief {{ form = "B", pitch_mm = 1.5, ring_s_mm = 1.5, g2_mm = 3.5, neck_drop_mm = 1.0 }}
  b7 = oil_dipstick_mount {{ angle_deg = 35, boss_normal_to_stick = true, has_seal_washer = true }}
  b8 = oil_level_band {{ z_min_mm = 20, z_max_mm = 35, z_sump_floor_mm = 0, z_lowest_ball_center_mm = 40 }}
  b9 = sight_glass_mount {{ din3852_match = true, has_radial_oring_groove = true, temp_c = 85, wall_mm = 6, has_locknut_gn7430 = false }}
  b10 = drain_plug_din908 {{ thread = "M16x1.5", d2_mm = 21, thread_len_mm = 12, s_mm = 8, wrench_swing_mm = 12 }}
  b11 = sump_floor_drain {{ slope_deg = 2.0, drain_at_lowest = true }}
  b12 = drain_plug_boss {{ material = "iron", d_thread_mm = 16, washer_od_mm = 20, d_boss_mm = 26, face_perp_deg = 0.05, thread_depth_mm = 18 }}
  b13 = magnetic_drain_plug {{ tip_clearance_mm = 18 }}
  b14 = inspection_opening {{ center_dist_mm = 200, opening_span_mm = 60, gasket_mm = 1.5, d_bolt_mm = 8, bolt_pitch_mm = 45, breather_at_highest_point = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  b1 = breather_vents {{ n_holes = 1, d_vent_mm = 5.0, off_silhouette_deg = 5 }}
  b2 = breather_baffle {{ d_vent_mm = 2.5, baffle_overlap_mm = 2.0, direct_line_of_sight = true, has_drain_return_hole = false }}
  b3 = breather_cap {{ cap_overhang_mm = 1.0, delta_p_bar = 0.35 }}
  b4 = breather_port {{ oil_volume_l = 20, port_thread = "G1/8" }}
  b5 = din7603_ring {{ form = "A", thread_od_mm = 16, single_use = false, ring_id_mm = 16.0, ring_od_mm = 22, collar_od_mm = 21, s_mm = 1.0 }}
  b6 = plug_thread_relief {{ form = "B", pitch_mm = 1.5, ring_s_mm = 1.5, g2_mm = 4.5, neck_drop_mm = 1.4 }}
  b7 = oil_dipstick_mount {{ angle_deg = 60, boss_normal_to_stick = false, has_seal_washer = false }}
  b8 = oil_level_band {{ z_min_mm = 10, z_max_mm = 45, z_sump_floor_mm = 0, z_lowest_ball_center_mm = 40 }}
  b9 = sight_glass_mount {{ din3852_match = true, has_radial_oring_groove = false, temp_c = 120, wall_mm = 3, has_locknut_gn7430 = false }}
  b10 = drain_plug_din908 {{ thread = "M16x1.5", d2_mm = 20, thread_len_mm = 10, s_mm = 8, wrench_swing_mm = 8 }}
  b11 = sump_floor_drain {{ slope_deg = 0.2, drain_at_lowest = false }}
  b12 = drain_plug_boss {{ material = "Al", d_thread_mm = 16, washer_od_mm = 20, d_boss_mm = 22, face_perp_deg = 0.3, thread_depth_mm = 18 }}
  b13 = magnetic_drain_plug {{ tip_clearance_mm = 8 }}
  b14 = inspection_opening {{ center_dist_mm = 200, opening_span_mm = 35, gasket_mm = 3.0, d_bolt_mm = 8, bolt_pitch_mm = 60, breather_at_highest_point = false }}
}}"#
    );
    assert_pack(
        "breather",
        "std/breather.arql",
        &good,
        &bad,
        &[
            "breather_vent_pinholes",
            "breather_baffle_overlap",
            "breather_cap_pressure",
            "breather_port_sizing",
            "din7603_sealing_ring",
            "din76_plug_undercut_flush",
            "dipstick_mount_angle",
            "dipstick_oil_level_band",
            "sight_glass_gn743",
            "drain_plug_din908_910",
            "sump_floor_slope",
            "drain_boss_geometry",
            "magnetic_plug_clearance",
            "inspection_cover_design",
        ],
    );
}
