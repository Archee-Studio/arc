use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part lip_seal_shaft { in d1_mm: number
  in chamfer_angle_deg: number
  in chamfer_len_mm: number }
part lip_seal_counterface { in is_pressurized: flag
  in ra_um: number
  in rz_um: number
  in rmax_um: number
  in helical_lead_deg: number }
part lip_seal_seat { in v_sliding_m_s: number
  in is_abrasive: flag
  in is_pressurized: flag
  in hardness_hrc: number
  in case_depth_mm: number }
part lip_seal_housing { in od_type: text
  in bore_tol: text
  in ra_um: number
  in rz_um: number
  in chamfer_angle_deg: number }
part iso6149_port { in thread_size: text
  in d1_mm: number
  in boss_style: text
  in spotface_d_mm: number
  in boss_od_mm: number
  in cb_d5_mm: number
  in z_deg: number }
part bspp_port { in thread_size: text
  in port_type: text
  in spotface_d_mm: number
  in spotface_depth_mm: number
  in sealing_rz_um: number }
part oil_sump { in module_mm: number
  in c_bottom_mm: number
  in c_wall_mm: number }
part oil_sump_layout { in power_kw: number
  in floor_slope_deg: number
  in headspace_frac: number }
part breather_vent { in has_vent: flag
  in internal_baffle_gap_mm: number
  in external_cap_clearance_mm: number
  in port_location: text }
part lip_seal_install { in profile: text
  in elastomer_steel_case: flag
  in spring_centered_on_lip: flag
  in spring_faces_oil: flag }
part lip_seal_dust { in profile: text
  in dust_lip_faces_air: flag
  in dust_lip_pressure_rated: flag }
part seal_shaft_chamfer { in d2_od_mm: number
  in chamfer_deg: number
  in h1_mm: number
  in r_blend_mm: number
  in sharp_burrs: number }
part seal_shaft_tol { in tol_class: text
  in roundness_mm: number }
part seal_runout { in rpm: number
  in d_shaft_mm: number
  in runout_mm: number
  in static_offset_mm: number }
part seal_bore_chamfer { in d2_od_mm: number
  in chamfer_deg: number
  in h_bore_mm: number }
part seal_bore_depth { in seal_width_mm: number
  in bore_depth_mm: number
  in shoulder_width_mm: number }
part oil_slinger { in d_shaft_mm: number
  in c_rad_mm: number
  in c_ax_mm: number }
part labyrinth_seal { in d_shaft_mm: number
  in brg_clearance_mm: number
  in c_rad_mm: number
  in stages: number
  in misalignment_deg: number }
part cover_drain_groove { in n_grooves: number
  in pitch_mm: number
  in depth_mm: number
  in helix_opposes_rotation: flag }
part felt_seal_groove { in standard: text
  in lubrication: text
  in v_surface_m_s: number
  in compression_pct: number
  in taper_deg: number }
"#;

#[test]
fn seal_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  ls = lip_seal_shaft {{ d1_mm = 35, chamfer_angle_deg = 20, chamfer_len_mm = 3.5 }}
  c1 = lip_seal_counterface {{ is_pressurized = false, ra_um = 0.4, rz_um = 2.5, rmax_um = 5.0, helical_lead_deg = 0 }}
  c2 = lip_seal_counterface {{ is_pressurized = true, ra_um = 0.3, rz_um = 1.8, rmax_um = 3.2, helical_lead_deg = 0 }}
  ss = lip_seal_seat {{ v_sliding_m_s = 6.0, is_abrasive = false, is_pressurized = false, hardness_hrc = 58, case_depth_mm = 0.5 }}
  lh = lip_seal_housing {{ od_type = "metal", bore_tol = "H8", ra_um = 2.4, rz_um = 9.0, chamfer_angle_deg = 20 }}
  ip = iso6149_port {{ thread_size = "M14x1.5", d1_mm = 14, boss_style = "narrow", spotface_d_mm = 20.0, boss_od_mm = 22.0, cb_d5_mm = 16.0, z_deg = 15.0 }}
  bp = bspp_port {{ thread_size = "G1/2", port_type = "N", spotface_d_mm = 29.0, spotface_depth_mm = 2.0, sealing_rz_um = 4.0 }}
  os = oil_sump {{ module_mm = 4.0, c_bottom_mm = 30, c_wall_mm = 18 }}
  ol = oil_sump_layout {{ power_kw = 15, floor_slope_deg = 12, headspace_frac = 0.2 }}
  bv = breather_vent {{ has_vent = true, internal_baffle_gap_mm = 15, external_cap_clearance_mm = 5, port_location = "highest_zone_non_splash" }}
  l1 = lip_seal_install {{ profile = "AS", elastomer_steel_case = true, spring_centered_on_lip = true, spring_faces_oil = true }}
  l2 = lip_seal_dust {{ profile = "AS", dust_lip_faces_air = true, dust_lip_pressure_rated = false }}
  l3 = seal_shaft_chamfer {{ d2_od_mm = 40, chamfer_deg = 20, h1_mm = 0.6, r_blend_mm = 0.6, sharp_burrs = 0 }}
  l6 = seal_shaft_tol {{ tol_class = "h11", roundness_mm = 0.004 }}
  l7 = seal_runout {{ rpm = 1500, d_shaft_mm = 40, runout_mm = 0.12, static_offset_mm = 0.2 }}
  l9 = seal_bore_chamfer {{ d2_od_mm = 60, chamfer_deg = 20, h_bore_mm = 0.8 }}
  l10 = seal_bore_depth {{ seal_width_mm = 10, bore_depth_mm = 10.5, shoulder_width_mm = 6 }}
  l11 = oil_slinger {{ d_shaft_mm = 40, c_rad_mm = 0.3, c_ax_mm = 1.5 }}
  l12 = labyrinth_seal {{ d_shaft_mm = 60, brg_clearance_mm = 0.04, c_rad_mm = 0.1, stages = 3, misalignment_deg = 0.2 }}
  l13 = cover_drain_groove {{ n_grooves = 3, pitch_mm = 2.5, depth_mm = 1.2, helix_opposes_rotation = true }}
  l14 = felt_seal_groove {{ standard = "DIN5419", lubrication = "grease", v_surface_m_s = 3.0, compression_pct = 12, taper_deg = 12.8 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  ls = lip_seal_shaft {{ d1_mm = 35, chamfer_angle_deg = 45, chamfer_len_mm = 1.5 }}
  c1 = lip_seal_counterface {{ is_pressurized = false, ra_um = 1.2, rz_um = 6.0, rmax_um = 8.0, helical_lead_deg = 2.0 }}
  c2 = lip_seal_counterface {{ is_pressurized = true, ra_um = 0.6, rz_um = 3.5, rmax_um = 5.0, helical_lead_deg = 1.0 }}
  ss = lip_seal_seat {{ v_sliding_m_s = 6.0, is_abrasive = false, is_pressurized = false, hardness_hrc = 48, case_depth_mm = 0.15 }}
  lh = lip_seal_housing {{ od_type = "metal", bore_tol = "H7", ra_um = 5.0, rz_um = 16.0, chamfer_angle_deg = 45 }}
  ip = iso6149_port {{ thread_size = "M14x1.5", d1_mm = 14, boss_style = "narrow", spotface_d_mm = 17.0, boss_od_mm = 19.0, cb_d5_mm = 17.0, z_deg = 20.0 }}
  bp = bspp_port {{ thread_size = "G1/2", port_type = "N", spotface_d_mm = 25.0, spotface_depth_mm = 4.0, sealing_rz_um = 10.0 }}
  os = oil_sump {{ module_mm = 4.0, c_bottom_mm = 15, c_wall_mm = 5 }}
  ol = oil_sump_layout {{ power_kw = 15, floor_slope_deg = 2, headspace_frac = 0.05 }}
  bv = breather_vent {{ has_vent = true, internal_baffle_gap_mm = 5, external_cap_clearance_mm = 1, port_location = "splash_zone" }}
  l1 = lip_seal_install {{ profile = "AS", elastomer_steel_case = true, spring_centered_on_lip = true, spring_faces_oil = false }}
  l2 = lip_seal_dust {{ profile = "AS", dust_lip_faces_air = false, dust_lip_pressure_rated = true }}
  l3 = seal_shaft_chamfer {{ d2_od_mm = 40, chamfer_deg = 45, h1_mm = 0.2, r_blend_mm = 0.2, sharp_burrs = 1 }}
  l6 = seal_shaft_tol {{ tol_class = "f7", roundness_mm = 0.02 }}
  l7 = seal_runout {{ rpm = 1500, d_shaft_mm = 40, runout_mm = 0.3, static_offset_mm = 0.5 }}
  l9 = seal_bore_chamfer {{ d2_od_mm = 60, chamfer_deg = 45, h_bore_mm = 0.4 }}
  l10 = seal_bore_depth {{ seal_width_mm = 10, bore_depth_mm = 10.0, shoulder_width_mm = 3 }}
  l11 = oil_slinger {{ d_shaft_mm = 40, c_rad_mm = 0.8, c_ax_mm = 4.0 }}
  l12 = labyrinth_seal {{ d_shaft_mm = 60, brg_clearance_mm = 0.08, c_rad_mm = 0.05, stages = 2, misalignment_deg = 0.5 }}
  l13 = cover_drain_groove {{ n_grooves = 1, pitch_mm = 4.0, depth_mm = 0.5, helix_opposes_rotation = false }}
  l14 = felt_seal_groove {{ standard = "DIN5419", lubrication = "oil", v_surface_m_s = 6.0, compression_pct = 20, taper_deg = 16.0 }}
}}"#
    );
    assert_pack(
        "seal",
        "std/seal.arql",
        &good,
        &bad,
        &[
            "lip_seal_shaft_lead_chamfer",
            "lip_seal_finish_standard",
            "lip_seal_finish_pressurized",
            "lip_seal_seat_hardness_fit",
            "lip_seal_housing_bore",
            "iso6149_port_dimensions",
            "iso6149_port_chamfer_angle",
            "bspp_port_din3852_dims",
            "oil_sump_clearances",
            "sump_slope_headspace_volume",
            "gearbox_breather_vent",
            "lip_seal_spring_orientation",
            "lip_seal_dust_lip",
            "lip_seal_shaft_chamfer",
            "lip_seal_shaft_tolerance",
            "lip_seal_dynamic_runout",
            "lip_seal_bore_chamfer",
            "lip_seal_bore_depth",
            "oil_slinger_clearance",
            "labyrinth_seal_clearance",
            "cover_oil_drain_grooves",
            "felt_seal_din5419_taper",
        ],
    );
}
