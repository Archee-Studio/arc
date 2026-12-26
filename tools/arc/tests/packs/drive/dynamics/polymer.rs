use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part molded_plastic_dim { in nominal_mm: number
  in crosses_parting_line: flag
  in on_moving_core: flag
  in tol_pm_mm: number }
part molded_plastic_part { in process: text
  in material_class: text
  in tolerance_standard: text }
part molded_plastic_wall { in resin: text
  in t_wall_mm: number }
part molded_rubber_dim { in tol_class: text
  in dim_type: text
  in nominal_mm: number
  in tol_pm_mm: number }
part elastomer_part { in part_type: text
  in tolerance_standard: text }
part elastomer_seal { in seal_mode: text
  in shore_a: number }
part snap_fit_arm { in resin: text
  in duty: text
  in glass_filled: flag
  in eps_max_pct: number
  in h_root_mm: number
  in h_tip_mm: number
  in length_mm: number
  in q_factor: number
  in y_max_mm: number
  in eps_0: number
  in r_root_mm: number }
part plastic_rib { in t_wall_mm: number
  in t_rib_mm: number
  in h_rib_mm: number
  in r_root_mm: number }
part plastic_boss { in t_wall_mm: number
  in d_screw_mm: number
  in t_boss_mm: number
  in od_boss_mm: number
  in h_boss_mm: number }
part plastic_draft_face { in texture_depth_mm: number
  in draft_deg: number
  in draft_smooth_min_deg: number }
part machined_linear_dim { in nominal_mm: number
  in tol_class: text
  in tol_pm_mm: number }
part compression_spring { in d_wire_mm: number
  in d_mean_mm: number
  in l0_mm: number
  in buckling_checked_or_guided: flag }
"#;

#[test]
fn polymer_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  pd = molded_plastic_dim {{ nominal_mm = 25, crosses_parting_line = true, on_moving_core = false, tol_pm_mm = 0.31 }}
  pp = molded_plastic_part {{ process = "injection_molding", material_class = "polymer", tolerance_standard = "ISO 20457 TG6" }}
  pw = molded_plastic_wall {{ resin = "ABS", t_wall_mm = 2.5 }}
  rd = molded_rubber_dim {{ tol_class = "M3", dim_type = "C", nominal_mm = 20, tol_pm_mm = 0.8 }}
  ep = elastomer_part {{ part_type = "elastomer_oring", tolerance_standard = "ISO 3601-1 Class B" }}
  es = elastomer_seal {{ seal_mode = "dynamic", shore_a = 75 }}
  sf = snap_fit_arm {{ resin = "ABS", duty = "repeated", glass_filled = false, eps_max_pct = 2.0, h_root_mm = 2.0, h_tip_mm = 1.0, length_mm = 20.0, q_factor = 1.0, y_max_mm = 2.0, eps_0 = 0.015, r_root_mm = 1.2 }}
  pr = plastic_rib {{ t_wall_mm = 3.0, t_rib_mm = 1.65, h_rib_mm = 7.5, r_root_mm = 1.0 }}
  pb = plastic_boss {{ t_wall_mm = 3.0, d_screw_mm = 4.0, t_boss_mm = 1.65, od_boss_mm = 9.0, h_boss_mm = 20.0 }}
  df = plastic_draft_face {{ texture_depth_mm = 0.05, draft_deg = 3.0, draft_smooth_min_deg = 1.0 }}
  ml = machined_linear_dim {{ nominal_mm = 50, tol_class = "m", tol_pm_mm = 0.3 }}
  cs = compression_spring {{ d_wire_mm = 2.0, d_mean_mm = 16.0, l0_mm = 50.0, buckling_checked_or_guided = false }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  pd = molded_plastic_dim {{ nominal_mm = 25, crosses_parting_line = true, on_moving_core = false, tol_pm_mm = 0.26 }}
  pp = molded_plastic_part {{ process = "injection_molding", material_class = "polymer", tolerance_standard = "ISO 2768-1" }}
  pw = molded_plastic_wall {{ resin = "ABS", t_wall_mm = 4.5 }}
  rd = molded_rubber_dim {{ tol_class = "M3", dim_type = "C", nominal_mm = 20, tol_pm_mm = 0.5 }}
  ep = elastomer_part {{ part_type = "elastomer_oring", tolerance_standard = "ISO 3302-1" }}
  es = elastomer_seal {{ seal_mode = "dynamic", shore_a = 90 }}
  sf = snap_fit_arm {{ resin = "ABS", duty = "repeated", glass_filled = false, eps_max_pct = 4.0, h_root_mm = 2.0, h_tip_mm = 1.8, length_mm = 20.0, q_factor = 1.0, y_max_mm = 2.0, eps_0 = 0.04, r_root_mm = 0.3 }}
  pr = plastic_rib {{ t_wall_mm = 3.0, t_rib_mm = 2.4, h_rib_mm = 12.0, r_root_mm = 0.3 }}
  pb = plastic_boss {{ t_wall_mm = 3.0, d_screw_mm = 4.0, t_boss_mm = 2.4, od_boss_mm = 12.0, h_boss_mm = 40.0 }}
  df = plastic_draft_face {{ texture_depth_mm = 0.05, draft_deg = 1.5, draft_smooth_min_deg = 1.0 }}
  ml = machined_linear_dim {{ nominal_mm = 50, tol_class = "m", tol_pm_mm = 0.15 }}
  cs = compression_spring {{ d_wire_mm = 2.0, d_mean_mm = 16.0, l0_mm = 80.0, buckling_checked_or_guided = false }}
}}"#
    );
    assert_pack(
        "polymer",
        "std/polymer.arql",
        &good,
        &bad,
        &[
            "plastic_tg6_w_nw_tol",
            "plastic_forbid_iso2768",
            "plastic_wall_thickness_band",
            "rubber_iso3302_tolerance",
            "oring_requires_iso3601",
            "elastomer_shore_a_band",
            "snap_fit_allowable_strain",
            "snap_fit_taper_fillet",
            "plastic_rib_dfm_ratios",
            "plastic_boss_dfm_ratios",
            "plastic_draft_angle_min",
            "iso2768_1_machined_linear_tol",
            "compression_spring_index_buckling",
        ],
    );
}
