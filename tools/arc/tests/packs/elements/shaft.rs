use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part shaft_undercut_e { in series: text
  in r_mm: number
  in t1_mm: number
  in f_mm: number }
part shaft_undercut_f { in series: text
  in r_mm: number
  in t1_mm: number
  in t2_mm: number
  in f_mm: number
  in g_mm: number }
part shaft_step_fillet { in d_mm: number
  in r_mm: number }
part shaft_keyway_notch { in d_mm: number
  in t1_mm: number
  in d_eff_mm: number
  in k_t: number
  in q: number
  in k_f: number }
part din743_fatigue { in s_d: number
  in high_reliability: flag }
part shaft_bearing_slope { in bearing_type: text
  in heavy_duty: flag
  in theta_rad: number }
part shaft_gear_mesh { in module_mm: number
  in y_gear_mm: number
  in theta_gear_rad: number }
part fillet_weld_geom { in leg_z_mm: number
  in dihedral_deg: number
  in throat_a_mm: number }
part fillet_weld_size { in t_thick_mm: number
  in t_thin_mm: number
  in cyclic_loaded: flag
  in leg_z_mm: number }
part fillet_weld_joint { in dihedral_deg: number
  in leg_adjusted: flag
  in z_loss_deducted: flag }
part fillet_weld_stitch { in leg_z_mm: number
  in l_seg_mm: number
  in is_framing: flag
  in l_end_return_mm: number }
part fillet_weld_quality { in level: text
  in throat_a_mm: number
  in undersize_mm: number
  in oversize_mm: number
  in asymmetry_mm: number }
"#;

#[test]
fn shaft_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  ue = shaft_undercut_e {{ series = "18-80_preferred", r_mm = 0.8, t1_mm = 0.3, f_mm = 2.5 }}
  uf = shaft_undercut_f {{ series = "18-80_preferred", r_mm = 0.8, t1_mm = 0.3, t2_mm = 0.2, f_mm = 2.5, g_mm = 2.3 }}
  sf = shaft_step_fillet {{ d_mm = 40, r_mm = 3.0 }}
  kn = shaft_keyway_notch {{ d_mm = 45, t1_mm = 5.5, d_eff_mm = 39.5, k_t = 3.0, q = 0.8, k_f = 2.6 }}
  ft = din743_fatigue {{ s_d = 1.6, high_reliability = true }}
  sb = shaft_bearing_slope {{ bearing_type = "ball", heavy_duty = false, theta_rad = 0.0012 }}
  sr = shaft_bearing_slope {{ bearing_type = "roller", heavy_duty = false, theta_rad = 0.0008 }}
  gm = shaft_gear_mesh {{ module_mm = 4.0, y_gear_mm = 0.03, theta_gear_rad = 0.0003 }}
  wg = fillet_weld_geom {{ leg_z_mm = 10, dihedral_deg = 90, throat_a_mm = 7.07 }}
  ws = fillet_weld_size {{ t_thick_mm = 25, t_thin_mm = 20, cyclic_loaded = false, leg_z_mm = 8 }}
  wj = fillet_weld_joint {{ dihedral_deg = 45, leg_adjusted = false, z_loss_deducted = true }}
  wt = fillet_weld_stitch {{ leg_z_mm = 8, l_seg_mm = 40, is_framing = false, l_end_return_mm = 16 }}
  wq = fillet_weld_quality {{ level = "C", throat_a_mm = 5.0, undersize_mm = 0.5, oversize_mm = 1.5, asymmetry_mm = 1.8 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  ue = shaft_undercut_e {{ series = "18-80_preferred", r_mm = 1.2, t1_mm = 0.1, f_mm = 2.0 }}
  uf = shaft_undercut_f {{ series = "18-80_preferred", r_mm = 0.8, t1_mm = 0.3, t2_mm = 0.4, f_mm = 2.5, g_mm = 1.8 }}
  sf = shaft_step_fillet {{ d_mm = 40, r_mm = 1.0 }}
  kn = shaft_keyway_notch {{ d_mm = 45, t1_mm = 5.5, d_eff_mm = 41.0, k_t = 3.0, q = 0.8, k_f = 1.5 }}
  ft = din743_fatigue {{ s_d = 1.3, high_reliability = true }}
  sb = shaft_bearing_slope {{ bearing_type = "ball", heavy_duty = false, theta_rad = 0.004 }}
  sr = shaft_bearing_slope {{ bearing_type = "roller", heavy_duty = false, theta_rad = 0.002 }}
  gm = shaft_gear_mesh {{ module_mm = 4.0, y_gear_mm = 0.10, theta_gear_rad = 0.001 }}
  wg = fillet_weld_geom {{ leg_z_mm = 10, dihedral_deg = 90, throat_a_mm = 10.0 }}
  ws = fillet_weld_size {{ t_thick_mm = 25, t_thin_mm = 20, cyclic_loaded = false, leg_z_mm = 5 }}
  wj = fillet_weld_joint {{ dihedral_deg = 25, leg_adjusted = false, z_loss_deducted = false }}
  wt = fillet_weld_stitch {{ leg_z_mm = 8, l_seg_mm = 20, is_framing = false, l_end_return_mm = 8 }}
  wq = fillet_weld_quality {{ level = "B", throat_a_mm = 5.0, undersize_mm = 0.3, oversize_mm = 3.0, asymmetry_mm = 0.5 }}
}}"#
    );
    assert_pack(
        "shaft",
        "std/shaft.arql",
        &good,
        &bad,
        &[
            "shaft_undercut_din509_e",
            "shaft_undercut_din509_f",
            "shaft_fillet_ratio",
            "shaft_keyway_fatigue_notch",
            "shaft_fatigue_safety_din743",
            "shaft_slope_ball_bearing",
            "shaft_slope_roller_bearing",
            "shaft_gear_mesh_deflection",
            "fillet_weld_throat_ratio",
            "fillet_weld_min_leg_aws",
            "fillet_weld_dihedral_access",
            "fillet_weld_intermittent_return",
            "fillet_weld_iso5817_limits",
        ],
    );
}
