use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part iec_motor { in frame_h_mm: number
  in d_shaft_mm: number
  in shaft_tol: text }
part iec_b3_foot { in frame_h_mm: number
  in hole_pitch_a_mm: number
  in hole_pitch_b_mm: number
  in shoulder_c_mm: number
  in hole_dia_k_mm: number }
part iec_motor_keyway { in has_keyway: flag
  in keyway_width_tol: text
  in specifies_e: flag
  in specifies_f: flag
  in specifies_g: flag }
part iec_b5_flange { in frame_h_mm: number
  in pcd_m_mm: number
  in spigot_n_mm: number
  in outer_p_mm: number
  in hole_s_mm: number
  in holes: number }
part iec_b14_flange { in frame_h_mm: number
  in pcd_m_mm: number
  in spigot_n_mm: number
  in outer_p_mm: number
  in thread_s: text
  in holes: number }
part iec_flange_spigot { in spigot_n_mm: number
  in spigot_tol: text }
part iec_flange_clocking { in frame_h_mm: number
  in holes: number
  in start_angle_deg: number }
part iec_tefc_cooling { in frame_h_mm: number
  in fan_cowl_od_mm: number
  in rear_clearance_mm: number
  in internal_blade_gap_mm: number }
part jaw_misalignment { in size: number
  in atex_iic: flag
  in dkr_mm: number
  in dkw_deg: number
  in hub_gap_mm: number }
part gear_coupling { in install_angle_deg: number
  in operating_angle_deg: number
  in slide_type_gl: flag
  in static_max_deg: number }
part disc_coupling { in disc_packs: number
  in operating_angle_deg: number
  in install_angle_deg: number
  in has_parallel_offset: flag }
part rigid_coupling { in radial_tir_mm: number
  in face_runout_tir_mm: number
  in angular_mm_per_100mm: number }
"#;

const RULES: [&str; 14] = [
    "iec_motor_frame_height",
    "iec_im_b3_foot_pattern",
    "iec_motor_shaft_diameter",
    "iec_shaft_iso_tolerance",
    "iec_keyway_din6885_callout",
    "iec_im_b5_ff_flange",
    "iec_im_b14_ft_flange",
    "iec_flange_spigot_tolerance",
    "iec_flange_hole_clocking",
    "iec_ic411_fan_clearance",
    "jaw_coupling_misalignment_gap",
    "gear_coupling_misalignment",
    "disc_coupling_misalignment",
    "rigid_coupling_runout",
];

#[test]
fn motor_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  m = iec_motor {{ frame_h_mm = 132, d_shaft_mm = 38, shaft_tol = "k6" }}
  ft = iec_b3_foot {{ frame_h_mm = 132, hole_pitch_a_mm = 216, hole_pitch_b_mm = 178, shoulder_c_mm = 89, hole_dia_k_mm = 12.0 }}
  kw = iec_motor_keyway {{ has_keyway = true, keyway_width_tol = "N9", specifies_e = true, specifies_f = true, specifies_g = true }}
  b5 = iec_b5_flange {{ frame_h_mm = 132, pcd_m_mm = 265, spigot_n_mm = 230, outer_p_mm = 300, hole_s_mm = 15, holes = 4 }}
  b14 = iec_b14_flange {{ frame_h_mm = 132, pcd_m_mm = 165, spigot_n_mm = 130, outer_p_mm = 200, thread_s = "M10", holes = 4 }}
  sp = iec_flange_spigot {{ spigot_n_mm = 230, spigot_tol = "j6" }}
  cl = iec_flange_clocking {{ frame_h_mm = 132, holes = 4, start_angle_deg = 45.0 }}
  cool = iec_tefc_cooling {{ frame_h_mm = 132, fan_cowl_od_mm = 240, rear_clearance_mm = 65, internal_blade_gap_mm = 20 }}
  jc = jaw_misalignment {{ size = 42, atex_iic = false, dkr_mm = 0.16, dkw_deg = 0.4, hub_gap_mm = 26.5 }}
  gc = gear_coupling {{ install_angle_deg = 0.10, operating_angle_deg = 0.30, slide_type_gl = false, static_max_deg = 1.0 }}
  dc = disc_coupling {{ disc_packs = 2, operating_angle_deg = 0.25, install_angle_deg = 0.10, has_parallel_offset = true }}
  rc = rigid_coupling {{ radial_tir_mm = 0.02, face_runout_tir_mm = 0.04, angular_mm_per_100mm = 0.015 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  m = iec_motor {{ frame_h_mm = 120, d_shaft_mm = 32, shaft_tol = "j6" }}
  ft = iec_b3_foot {{ frame_h_mm = 132, hole_pitch_a_mm = 200, hole_pitch_b_mm = 150, shoulder_c_mm = 80, hole_dia_k_mm = 10.0 }}
  kw = iec_motor_keyway {{ has_keyway = true, keyway_width_tol = "H7", specifies_e = true, specifies_f = false, specifies_g = true }}
  b5 = iec_b5_flange {{ frame_h_mm = 132, pcd_m_mm = 250, spigot_n_mm = 230, outer_p_mm = 300, hole_s_mm = 15, holes = 4 }}
  b14 = iec_b14_flange {{ frame_h_mm = 132, pcd_m_mm = 165, spigot_n_mm = 130, outer_p_mm = 200, thread_s = "M8", holes = 4 }}
  sp = iec_flange_spigot {{ spigot_n_mm = 350, spigot_tol = "j6" }}
  cl = iec_flange_clocking {{ frame_h_mm = 225, holes = 4, start_angle_deg = 45.0 }}
  cool = iec_tefc_cooling {{ frame_h_mm = 132, fan_cowl_od_mm = 240, rear_clearance_mm = 30, internal_blade_gap_mm = 10 }}
  jc = jaw_misalignment {{ size = 42, atex_iic = true, dkr_mm = 0.16, dkw_deg = 0.4, hub_gap_mm = 24.0 }}
  gc = gear_coupling {{ install_angle_deg = 0.20, operating_angle_deg = 0.30, slide_type_gl = true, static_max_deg = 1.8 }}
  dc = disc_coupling {{ disc_packs = 1, operating_angle_deg = 0.40, install_angle_deg = 0.15, has_parallel_offset = true }}
  rc = rigid_coupling {{ radial_tir_mm = 0.05, face_runout_tir_mm = 0.08, angular_mm_per_100mm = 0.04 }}
}}"#
    );
    assert_pack("motor", "std/motor.arql", &good, &bad, &RULES);
}

#[test]
fn motor_large_frames_and_rotex_sizes() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  f280 = iec_b3_foot {{ frame_h_mm = 280, hole_pitch_a_mm = 457, hole_pitch_b_mm = 419, shoulder_c_mm = 190, hole_dia_k_mm = 24.0 }}
  f315 = iec_b3_foot {{ frame_h_mm = 315, hole_pitch_a_mm = 508, hole_pitch_b_mm = 457, shoulder_c_mm = 216, hole_dia_k_mm = 28.0 }}
  j65 = jaw_misalignment {{ size = 65, atex_iic = false, dkr_mm = 0.2, dkw_deg = 0.5, hub_gap_mm = 35.0 }}
  j100 = jaw_misalignment {{ size = 100, atex_iic = false, dkr_mm = 0.2, dkw_deg = 0.5, hub_gap_mm = 50.0 }}
  j180 = jaw_misalignment {{ size = 180, atex_iic = false, dkr_mm = 0.3, dkw_deg = 0.8, hub_gap_mm = 85.0 }}
  c225 = iec_flange_clocking {{ frame_h_mm = 225, holes = 8, start_angle_deg = 22.5 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("motor_large_frames", &body, "std/motor.arql");
    assert!(failed.is_empty(), "failed: {failed:?}");
    assert!(passed.contains(&"iec_im_b3_foot_pattern".to_owned()));
    assert!(passed.contains(&"jaw_coupling_misalignment_gap".to_owned()));
    assert!(passed.contains(&"iec_flange_hole_clocking".to_owned()));
}
