use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part taper_apex { in apex_cup_z_mm: number
  in apex_cone_z_mm: number
  in apex_roller_z_mm: number
  in tol_mm: number
  in d_roller_large_mm: number
  in d_roller_small_mm: number }
part taper_series { in alpha_deg: number
  in series_digit: number }
part taper_cone_rib { in t_width_mm: number
  in c_cup_mm: number
  in b_cone_mm: number
  in rib_large_mm: number
  in has_small_front_rib: flag }
part taper_db_spread { in span_mm: number
  in a_mm: number
  in l_eff_mm: number }
part taper_df_spread { in span_mm: number
  in a_mm: number
  in l_eff_mm: number }
part taper_thermal_pair { in t_shaft_c: number
  in t_housing_c: number
  in arrangement: text }
part taper_endplay { in endplay_mm: number }
part taper_seating { in revs_cw: number
  in revs_ccw: number
  in drag_torque_verified: flag }
part taper_shim_pack { in shim_step_mm: number
  in flat_unwrinkled: flag }
part bearing_cartridge_wall { in t_wall_mm: number }
part bearing_cartridge_fit { in bore_tol: text
  in spigot_fit: text
  in entry_chamfer_deg: number }
part cartridge_flange_pcd { in d_barrel_od_mm: number
  in d_bolt_mm: number
  in pcd_mm: number }
part end_cover_flange { in d_bolt_mm: number
  in t_flange_mm: number }
part end_cover_bolts { in n_bolts: number
  in spacing_deg: number }
"#;

#[test]
fn taper_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  t1 = taper_apex {{ apex_cup_z_mm = 120.0, apex_cone_z_mm = 120.0, apex_roller_z_mm = 120.01, tol_mm = 0.05, d_roller_large_mm = 10.0, d_roller_small_mm = 8.2 }}
  t2 = taper_series {{ alpha_deg = 15.0, series_digit = 3 }}
  t3 = taper_cone_rib {{ t_width_mm = 20, c_cup_mm = 16, b_cone_mm = 18, rib_large_mm = 4.2, has_small_front_rib = true }}
  t4 = taper_db_spread {{ span_mm = 100, a_mm = 18, l_eff_mm = 136 }}
  t5 = taper_df_spread {{ span_mm = 100, a_mm = 18, l_eff_mm = 64 }}
  t6 = taper_thermal_pair {{ t_shaft_c = 80, t_housing_c = 60, arrangement = "DB" }}
  t7 = taper_endplay {{ endplay_mm = 0.05 }}
  t8 = taper_seating {{ revs_cw = 5, revs_ccw = 5, drag_torque_verified = true }}
  t9 = taper_shim_pack {{ shim_step_mm = 0.10, flat_unwrinkled = true }}
  t10 = bearing_cartridge_wall {{ t_wall_mm = 8.0 }}
  t11 = bearing_cartridge_fit {{ bore_tol = "H7", spigot_fit = "H7/h7", entry_chamfer_deg = 30 }}
  t12 = cartridge_flange_pcd {{ d_barrel_od_mm = 100, d_bolt_mm = 10, pcd_mm = 125 }}
  t13 = end_cover_flange {{ d_bolt_mm = 10, t_flange_mm = 12 }}
  t14 = end_cover_bolts {{ n_bolts = 6, spacing_deg = 60 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  t1 = taper_apex {{ apex_cup_z_mm = 120.0, apex_cone_z_mm = 125.0, apex_roller_z_mm = 122.0, tol_mm = 0.05, d_roller_large_mm = 8.0, d_roller_small_mm = 8.0 }}
  t2 = taper_series {{ alpha_deg = 35.0, series_digit = 9 }}
  t3 = taper_cone_rib {{ t_width_mm = 20, c_cup_mm = 16, b_cone_mm = 18, rib_large_mm = 2.0, has_small_front_rib = false }}
  t4 = taper_db_spread {{ span_mm = 100, a_mm = 18, l_eff_mm = 100 }}
  t5 = taper_df_spread {{ span_mm = 100, a_mm = 18, l_eff_mm = 100 }}
  t6 = taper_thermal_pair {{ t_shaft_c = 80, t_housing_c = 60, arrangement = "DF" }}
  t7 = taper_endplay {{ endplay_mm = 0.25 }}
  t8 = taper_seating {{ revs_cw = 1, revs_ccw = 0, drag_torque_verified = false }}
  t9 = taper_shim_pack {{ shim_step_mm = 0.15, flat_unwrinkled = false }}
  t10 = bearing_cartridge_wall {{ t_wall_mm = 4.0 }}
  t11 = bearing_cartridge_fit {{ bore_tol = "H8", spigot_fit = "H8/f7", entry_chamfer_deg = 60 }}
  t12 = cartridge_flange_pcd {{ d_barrel_od_mm = 100, d_bolt_mm = 10, pcd_mm = 115 }}
  t13 = end_cover_flange {{ d_bolt_mm = 10, t_flange_mm = 8 }}
  t14 = end_cover_bolts {{ n_bolts = 5, spacing_deg = 72 }}
}}"#
    );
    assert_pack(
        "taper",
        "std/taper.arql",
        &good,
        &bad,
        &[
            "taper_common_apex",
            "taper_contact_angle_series",
            "taper_cone_guide_rib",
            "taper_db_effective_span",
            "taper_df_effective_span",
            "taper_thermal_arrangement",
            "taper_cold_endplay_window",
            "taper_seating_rotation",
            "taper_peel_shim_step",
            "bearing_cartridge_wall",
            "bearing_cartridge_fits",
            "cartridge_flange_bolt_pcd",
            "end_cover_flange_thickness",
            "end_cover_bolt_layout",
        ],
    );
}
