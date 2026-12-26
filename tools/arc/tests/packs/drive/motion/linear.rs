use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part ballscrew_speed { in d0_mm: number
  in d1_mm: number
  in lb_mm: number
  in n_op_rpm: number
  in mounting: text
  in speed_class: text }
part ballscrew_buckling { in d1_mm: number
  in la_mm: number
  in e_mpa: number
  in mounting: text
  in f_comp_n: number }
part ballscrew_nut { in ca_n: number
  in f_preload_n: number }
part ballscrew_life { in ca_n: number
  in fm_n: number
  in fw: number
  in nm_rpm: number
  in l10_rev: number
  in l10_h: number }
part ballscrew_grade { in application: text
  in screw_type: text
  in grade: text }
part linear_rail_mount { in rail_size: text
  in preload: text
  in parallelism_error_um: number
  in surface_height_error_um: number }
part linear_rail_shoulder { in rail_size: text
  in e1_mm: number
  in e2_mm: number
  in r1_mm: number
  in r2_mm: number }
part linear_rail_torque { in rail_size: text
  in base_material: text
  in torque_ncm: number }
part linear_guide_binding { in l_arm_mm: number
  in w_span_mm: number
  in mu_static: number }
part linear_guide_life { in guide_type: text
  in p_c_n: number
  in c100_n: number
  in c50_n: number
  in l10_km: number }
"#;

#[test]
fn linear_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  bs = ballscrew_speed {{ d0_mm = 25, d1_mm = 20, lb_mm = 1000, n_op_rpm = 2200, mounting = "fixed_supported", speed_class = "standard" }}
  bb = ballscrew_buckling {{ d1_mm = 20, la_mm = 1000, e_mpa = 206000, mounting = "fixed_supported", f_comp_n = 14000 }}
  bn = ballscrew_nut {{ ca_n = 12000, f_preload_n = 600 }}
  bl = ballscrew_life {{ ca_n = 10000, fm_n = 2000, fw = 1.2, nm_rpm = 500, l10_rev = 72337963, l10_h = 2411.27 }}
  bg = ballscrew_grade {{ application = "positioning", screw_type = "P", grade = "IT5" }}
  rm = linear_rail_mount {{ rail_size = "HG25", preload = "ZA", parallelism_error_um = 20, surface_height_error_um = 80 }}
  rs = linear_rail_shoulder {{ rail_size = "HG25", e1_mm = 4.5, e2_mm = 4.5, r1_mm = 0.8, r2_mm = 0.8 }}
  rt = linear_rail_torque {{ rail_size = "HG25", base_material = "aluminum", torque_ncm = 686 }}
  lg = linear_guide_binding {{ l_arm_mm = 180, w_span_mm = 100, mu_static = 0.25 }}
  ll = linear_guide_life {{ guide_type = "ball", p_c_n = 6300, c100_n = 10000, c50_n = 12600, l10_km = 400 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  bs = ballscrew_speed {{ d0_mm = 25, d1_mm = 20, lb_mm = 1000, n_op_rpm = 3000, mounting = "fixed_supported", speed_class = "standard" }}
  bb = ballscrew_buckling {{ d1_mm = 20, la_mm = 1000, e_mpa = 206000, mounting = "fixed_supported", f_comp_n = 18000 }}
  bn = ballscrew_nut {{ ca_n = 12000, f_preload_n = 1500 }}
  bl = ballscrew_life {{ ca_n = 10000, fm_n = 2000, fw = 1.2, nm_rpm = 500, l10_rev = 80000000, l10_h = 3000 }}
  bg = ballscrew_grade {{ application = "positioning", screw_type = "T", grade = "IT10" }}
  rm = linear_rail_mount {{ rail_size = "HG25", preload = "ZA", parallelism_error_um = 28, surface_height_error_um = 100 }}
  rs = linear_rail_shoulder {{ rail_size = "HG25", e1_mm = 5.6, e2_mm = 5.5, r1_mm = 1.5, r2_mm = 1.2 }}
  rt = linear_rail_torque {{ rail_size = "HG25", base_material = "aluminum", torque_ncm = 1373 }}
  lg = linear_guide_binding {{ l_arm_mm = 250, w_span_mm = 100, mu_static = 0.25 }}
  ll = linear_guide_life {{ guide_type = "ball", p_c_n = 6300, c100_n = 10000, c50_n = 10000, l10_km = 200 }}
}}"#
    );
    assert_pack(
        "linear",
        "std/linear.arql",
        &good,
        &bad,
        &[
            "ballscrew_critical_speed",
            "ballscrew_buckling_load",
            "ballscrew_dn_speed_limit",
            "ballscrew_preload_ratio",
            "ballscrew_fatigue_life",
            "ballscrew_accuracy_grade",
            "rail_mounting_parallelism",
            "rail_mounting_height_tolerance",
            "rail_shoulder_height_clearance",
            "rail_shoulder_corner_fillet",
            "rail_bolt_tightening_torque",
            "linear_guide_stick_slip_ratio",
            "linear_guide_fatigue_life",
        ],
    );
}

#[test]
fn linear_pack_alternate_branches() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  bs = ballscrew_speed {{ d0_mm = 25, d1_mm = 20, lb_mm = 800, n_op_rpm = 3800, mounting = "fixed_fixed", speed_class = "high_speed" }}
  bg = ballscrew_grade {{ application = "transport", screw_type = "T", grade = "IT10" }}
  ll = linear_guide_life {{ guide_type = "roller", p_c_n = 10000, c100_n = 20000, c50_n = 24600, l10_km = 1007.94 }}
  rt = linear_rail_torque {{ rail_size = "HG65", base_material = "iron", torque_ncm = 19620 }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("linear_alt", &body, "std/linear.arql");
    assert!(failed.is_empty(), "linear_alt failed: {failed:?}");
    assert_eq!(
        passed,
        vec![
            "ballscrew_accuracy_grade",
            "ballscrew_critical_speed",
            "ballscrew_dn_speed_limit",
            "linear_guide_fatigue_life",
            "rail_bolt_tightening_torque",
        ]
    );
}
