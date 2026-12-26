use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part robot_flange { in d1_mm: number
  in d2_mm: number
  in d3_mm: number
  in d4_thread: text
  in d5_mm: number
  in n_holes: number
  in d3_tol: text
  in mating_spigot_tol: text
  in has_outer_collar: flag
  in d2_tol: text
  in d5_tol: text
  in pin_depth_mm: number
  in aligned_axis: text
  in anti_overconstraint: flag
  in engagement_depth_d3_mm: number
  in has_center_bore: flag
  in d6_service_bore_mm: number }
part cobot_flange_mount { in flange_spec: text
  in bolt_penetration_mm: number
  in torque_nm: number
  in strength_class: text }
part cobot_contact { in region: text
  in intentional_contact_allowed: flag
  in transient_allowed: flag
  in f_qs_n: number
  in f_tr_n: number
  in p_qs_ncm2: number
  in p_tr_ncm2: number }
part cobot_edge { in is_collaborative_contact_surface: flag
  in r_edge_mm: number }
part ssm_zone { in s_h_m: number
  in s_r_m: number
  in s_s_m: number
  in c_m: number
  in z_d_m: number
  in z_r_m: number
  in s_p_m: number }
part crush_gap { in body_part: text
  in gap_min_mm: number }
part robot_safety { in is_industrial_robot: flag
  in estop_cat: number
  in has_teach_pendant_estop: flag
  in has_safety_rated_space_or_axis_limit: flag }
"#;

#[test]
fn robot_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  rf = robot_flange {{ d1_mm = 50, d2_mm = 63, d3_mm = 31.5, d4_thread = "M6", d5_mm = 6, n_holes = 4, d3_tol = "H7", mating_spigot_tol = "h7", has_outer_collar = true, d2_tol = "h8", d5_tol = "H7", pin_depth_mm = 8, aligned_axis = "+Xm", anti_overconstraint = true, engagement_depth_d3_mm = 7, has_center_bore = true, d6_service_bore_mm = 25 }}
  cm = cobot_flange_mount {{ flange_spec = "UR_ISO_50_4_M6", bolt_penetration_mm = 7.5, torque_nm = 8.0, strength_class = "8.8" }}
  ch = cobot_contact {{ region = "forehead", intentional_contact_allowed = false, transient_allowed = false, f_qs_n = 100, f_tr_n = 0, p_qs_ncm2 = 100, p_tr_ncm2 = 0 }}
  cc = cobot_contact {{ region = "sternum", intentional_contact_allowed = false, transient_allowed = true, f_qs_n = 120, f_tr_n = 240, p_qs_ncm2 = 100, p_tr_ncm2 = 200 }}
  cf = cobot_contact {{ region = "forearm_muscle", intentional_contact_allowed = false, transient_allowed = true, f_qs_n = 140, f_tr_n = 280, p_qs_ncm2 = 160, p_tr_ncm2 = 320 }}
  cg = cobot_contact {{ region = "back_of_hand_ND", intentional_contact_allowed = false, transient_allowed = true, f_qs_n = 120, f_tr_n = 240, p_qs_ncm2 = 180, p_tr_ncm2 = 360 }}
  ce = cobot_edge {{ is_collaborative_contact_surface = true, r_edge_mm = 5.0 }}
  sz = ssm_zone {{ s_h_m = 0.8, s_r_m = 0.2, s_s_m = 0.3, c_m = 0.15, z_d_m = 0.05, z_r_m = 0.05, s_p_m = 1.6 }}
  gp = crush_gap {{ body_part = "hand_wrist_fist", gap_min_mm = 110 }}
  rs = robot_safety {{ is_industrial_robot = true, estop_cat = 1, has_teach_pendant_estop = true, has_safety_rated_space_or_axis_limit = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  rf = robot_flange {{ d1_mm = 50, d2_mm = 65, d3_mm = 31.5, d4_thread = "M6", d5_mm = 6, n_holes = 4, d3_tol = "H8", mating_spigot_tol = "f7", has_outer_collar = true, d2_tol = "h9", d5_tol = "H8", pin_depth_mm = 4, aligned_axis = "+Ym", anti_overconstraint = false, engagement_depth_d3_mm = 4, has_center_bore = true, d6_service_bore_mm = 35 }}
  cm = cobot_flange_mount {{ flange_spec = "UR_ISO_50_4_M6", bolt_penetration_mm = 10.0, torque_nm = 12.0, strength_class = "4.8" }}
  ch = cobot_contact {{ region = "forehead", intentional_contact_allowed = true, transient_allowed = true, f_qs_n = 150, f_tr_n = 200, p_qs_ncm2 = 150, p_tr_ncm2 = 200 }}
  cc = cobot_contact {{ region = "sternum", intentional_contact_allowed = false, transient_allowed = true, f_qs_n = 150, f_tr_n = 300, p_qs_ncm2 = 130, p_tr_ncm2 = 260 }}
  cf = cobot_contact {{ region = "forearm_muscle", intentional_contact_allowed = false, transient_allowed = true, f_qs_n = 180, f_tr_n = 350, p_qs_ncm2 = 200, p_tr_ncm2 = 400 }}
  cg = cobot_contact {{ region = "back_of_hand_ND", intentional_contact_allowed = false, transient_allowed = true, f_qs_n = 150, f_tr_n = 300, p_qs_ncm2 = 210, p_tr_ncm2 = 420 }}
  ce = cobot_edge {{ is_collaborative_contact_surface = true, r_edge_mm = 0.5 }}
  sz = ssm_zone {{ s_h_m = 0.8, s_r_m = 0.2, s_s_m = 0.3, c_m = 0.15, z_d_m = 0.05, z_r_m = 0.05, s_p_m = 1.2 }}
  gp = crush_gap {{ body_part = "hand_wrist_fist", gap_min_mm = 60 }}
  rs = robot_safety {{ is_industrial_robot = true, estop_cat = 2, has_teach_pendant_estop = false, has_safety_rated_space_or_axis_limit = false }}
}}"#
    );
    assert_pack(
        "robot",
        "std/robot.arql",
        &good,
        &bad,
        &[
            "robot_flange_bolt_pattern",
            "robot_flange_centering_fit",
            "robot_flange_dowel_datum",
            "robot_flange_spigot_engagement",
            "cobot_flange_bolt_penetration",
            "cobot_limit_head_face",
            "cobot_limit_chest",
            "cobot_limit_forearm",
            "cobot_limit_hand_finger",
            "cobot_edge_rounding",
            "ssm_protective_distance",
            "crush_gap_minimum",
            "robot_estop_safety_limits",
        ],
    );
}

#[test]
fn robot_pack_iso160_and_jaw() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  rf = robot_flange {{ d1_mm = 160, d2_mm = 200, d3_mm = 100, d4_thread = "M10", d5_mm = 10, n_holes = 6, d3_tol = "H7", mating_spigot_tol = "g6", has_outer_collar = false, d2_tol = "", d5_tol = "H7", pin_depth_mm = 10, aligned_axis = "+Xm", anti_overconstraint = true, engagement_depth_d3_mm = 8, has_center_bore = false, d6_service_bore_mm = 0 }}
  cj = cobot_contact {{ region = "face_jaw", intentional_contact_allowed = false, transient_allowed = false, f_qs_n = 70, f_tr_n = 0, p_qs_ncm2 = 90, p_tr_ncm2 = 0 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("robot_alt", &body, "std/robot.arql");
    assert_eq!(failed, vec!["cobot_limit_head_face"]);
    assert_eq!(
        passed,
        vec![
            "robot_flange_bolt_pattern",
            "robot_flange_centering_fit",
            "robot_flange_dowel_datum",
            "robot_flange_spigot_engagement",
        ]
    );
}
