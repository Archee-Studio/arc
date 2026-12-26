use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part creepage_pd2 { in v_rms: number
  in cti_group: text
  in reinforced: flag
  in creepage_mm: number }
part creepage_pd3 { in v_rms: number
  in cti_group: text
  in reinforced: flag
  in creepage_mm: number }
part air_clearance_uimp { in u_imp_kv: number
  in reinforced: flag
  in pd: number
  in clearance_mm: number
  in creepage_mm: number }
part altitude_clearance { in altitude_m: number
  in clearance_2000m_mm: number
  in clearance_mm: number }
part ul508a_spacing { in v_rms: number
  in air_mm: number
  in surface_mm: number
  in to_enclosure_mm: number }
part ipc2221_spacing { in v_peak: number
  in layer_class: text
  in spacing_mm: number }
part busbar_density { in material: text
  in current_a: number
  in area_mm2: number
  in enclosed: flag
  in derating: number }
part busbar_parallel { in bar_count: number
  in i_single_a: number
  in i_total_a: number
  in thickness_mm: number
  in inter_bar_gap_mm: number }
part switchgear_thermal { in delta_t_terminal_k: number
  in t_terminal_c: number
  in delta_t_bare_cu_k: number
  in t_bare_cu_c: number }
part busbar_bend { in material: text
  in thickness_mm: number
  in r_in_mm: number }
part busbar_overlap { in width_mm: number
  in thickness_mm: number
  in overlap_mm: number }
part cable_bend { in duty: text
  in od_mm: number
  in r_bend_mm: number }
part panel_passthrough { in through_metal_cutout: flag
  in has_grommet_or_bushing: flag
  in washdown_nema: flag
  in has_sealed_gland: flag }
part emc_aperture { in lambda_mm: number
  in l_slot_mm: number
  in se_target_db: number }
"#;

#[test]
fn electromech_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  e1 = creepage_pd2 {{ v_rms = 400, cti_group = "III", reinforced = false, creepage_mm = 4.0 }}
  e2 = creepage_pd3 {{ v_rms = 400, cti_group = "II", reinforced = false, creepage_mm = 5.6 }}
  e3 = air_clearance_uimp {{ u_imp_kv = 4.0, reinforced = false, pd = 2, clearance_mm = 3.0, creepage_mm = 4.0 }}
  e4 = altitude_clearance {{ altitude_m = 4000, clearance_2000m_mm = 3.0, clearance_mm = 3.87 }}
  e5 = ul508a_spacing {{ v_rms = 480, air_mm = 9.5, surface_mm = 12.7, to_enclosure_mm = 12.7 }}
  e6 = ipc2221_spacing {{ v_peak = 200, layer_class = "B2", spacing_mm = 1.25 }}
  e7 = busbar_density {{ material = "Cu", current_a = 800, area_mm2 = 500, enclosed = true, derating = 0.75 }}
  e8 = busbar_parallel {{ bar_count = 2, i_single_a = 500, i_total_a = 850, thickness_mm = 10, inter_bar_gap_mm = 10 }}
  e9 = switchgear_thermal {{ delta_t_terminal_k = 65, t_terminal_c = 100, delta_t_bare_cu_k = 95, t_bare_cu_c = 130 }}
  e10 = busbar_bend {{ material = "Cu", thickness_mm = 12, r_in_mm = 18 }}
  e11 = busbar_overlap {{ width_mm = 60, thickness_mm = 10, overlap_mm = 60 }}
  e12 = cable_bend {{ duty = "dynamic", od_mm = 10, r_bend_mm = 125 }}
  e13 = panel_passthrough {{ through_metal_cutout = true, has_grommet_or_bushing = true, washdown_nema = true, has_sealed_gland = true }}
  e14 = emc_aperture {{ lambda_mm = 300, l_slot_mm = 12, se_target_db = 20 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  e1 = creepage_pd2 {{ v_rms = 400, cti_group = "III", reinforced = false, creepage_mm = 2.5 }}
  e2 = creepage_pd3 {{ v_rms = 1000, cti_group = "IIIb", reinforced = false, creepage_mm = 20.0 }}
  e3 = air_clearance_uimp {{ u_imp_kv = 4.0, reinforced = true, pd = 2, clearance_mm = 3.0, creepage_mm = 4.0 }}
  e4 = altitude_clearance {{ altitude_m = 4000, clearance_2000m_mm = 3.0, clearance_mm = 3.2 }}
  e5 = ul508a_spacing {{ v_rms = 480, air_mm = 6.4, surface_mm = 12.7, to_enclosure_mm = 10.0 }}
  e6 = ipc2221_spacing {{ v_peak = 200, layer_class = "B2", spacing_mm = 0.8 }}
  e7 = busbar_density {{ material = "Cu", current_a = 1200, area_mm2 = 500, enclosed = true, derating = 0.9 }}
  e8 = busbar_parallel {{ bar_count = 2, i_single_a = 500, i_total_a = 950, thickness_mm = 10, inter_bar_gap_mm = 6 }}
  e9 = switchgear_thermal {{ delta_t_terminal_k = 75, t_terminal_c = 110, delta_t_bare_cu_k = 95, t_bare_cu_c = 130 }}
  e10 = busbar_bend {{ material = "Cu", thickness_mm = 12, r_in_mm = 12 }}
  e11 = busbar_overlap {{ width_mm = 60, thickness_mm = 10, overlap_mm = 40 }}
  e12 = cable_bend {{ duty = "dynamic", od_mm = 10, r_bend_mm = 80 }}
  e13 = panel_passthrough {{ through_metal_cutout = true, has_grommet_or_bushing = true, washdown_nema = true, has_sealed_gland = false }}
  e14 = emc_aperture {{ lambda_mm = 300, l_slot_mm = 20, se_target_db = 20 }}
}}"#
    );
    assert_pack(
        "electromech",
        "std/electromech.arql",
        &good,
        &bad,
        &[
            "iec_creepage_pd2",
            "iec_creepage_pd3",
            "iec_air_clearance",
            "iec_altitude_clearance",
            "ul508a_panel_spacing",
            "ipc2221_pcb_spacing",
            "busbar_current_density",
            "busbar_parallel_ampacity",
            "switchgear_temp_rise",
            "busbar_bend_radius",
            "busbar_overlap_joint",
            "cable_bend_radius",
            "panel_passthrough_protection",
            "emc_aperture_shielding",
        ],
    );
}
