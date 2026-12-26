use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part enclosure_gasket { in ip_rating: number
  in compression_pct: number
  in has_compression_stop: flag }
part pcb_mount_hole { in has_metal_hardware: flag
  in keepout_dia_top_mm: number
  in washer_od_mm: number
  in keepout_dia_bot_mm: number
  in standoff_od_mm: number }
part insulation_gap { in working_vrms: number
  in creepage_mm: number
  in req_creepage_mm: number
  in reinforced: flag
  in max_altitude_m: number
  in altitude_factor_applied: flag }
part cable_route { in cable_od_mm: number
  in dynamic_flex: flag
  in min_bend_r_mm: number }
part heatsink { in fin_gap_mm: number
  in cooling: text
  in tip_bypass_gap_mm: number
  in fin_thickness_mm: number
  in process: text
  in fin_height_mm: number }
part bimetal_joint { in delta_t_c: number
  in span_len_mm: number
  in cte_a_ppm: number
  in cte_b_ppm: number
  in avail_clearance_mm: number }
"#;

#[test]
fn enclosure_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  eg = enclosure_gasket {{ ip_rating = 65, compression_pct = 35, has_compression_stop = true }}
  ph = pcb_mount_hole {{ has_metal_hardware = true, keepout_dia_top_mm = 8, washer_od_mm = 6, keepout_dia_bot_mm = 8, standoff_od_mm = 6 }}
  ig = insulation_gap {{ working_vrms = 250, creepage_mm = 5.5, req_creepage_mm = 2.5, reinforced = true, max_altitude_m = 2500, altitude_factor_applied = true }}
  cr = cable_route {{ cable_od_mm = 11, dynamic_flex = true, min_bend_r_mm = 120 }}
  hs = heatsink {{ fin_gap_mm = 8, cooling = "natural", tip_bypass_gap_mm = 0, fin_thickness_mm = 3, process = "extruded", fin_height_mm = 21 }}
  bj = bimetal_joint {{ delta_t_c = 80, span_len_mm = 200, cte_a_ppm = 90, cte_b_ppm = 12, avail_clearance_mm = 1.5 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  eg = enclosure_gasket {{ ip_rating = 65, compression_pct = 15, has_compression_stop = false }}
  ph = pcb_mount_hole {{ has_metal_hardware = true, keepout_dia_top_mm = 5, washer_od_mm = 6, keepout_dia_bot_mm = 5, standoff_od_mm = 6 }}
  ig = insulation_gap {{ working_vrms = 250, creepage_mm = 3.0, req_creepage_mm = 2.5, reinforced = true, max_altitude_m = 2500, altitude_factor_applied = false }}
  cr = cable_route {{ cable_od_mm = 11, dynamic_flex = true, min_bend_r_mm = 60 }}
  hs = heatsink {{ fin_gap_mm = 3, cooling = "natural", tip_bypass_gap_mm = 4, fin_thickness_mm = 2, process = "extruded", fin_height_mm = 24 }}
  bj = bimetal_joint {{ delta_t_c = 80, span_len_mm = 200, cte_a_ppm = 90, cte_b_ppm = 12, avail_clearance_mm = 0.5 }}
}}"#
    );
    assert_pack(
        "enclosure",
        "std/enclosure.arql",
        &good,
        &bad,
        &[
            "enclosure_gasket_compression",
            "pcb_mounting_copper_keepout",
            "iec60664_creepage_min",
            "cable_min_bend_radius",
            "heatsink_fin_spacing",
            "heatsink_fin_aspect_ratio",
            "differential_thermal_expansion",
            "iec60664_altitude_clearance_flag",
        ],
    );
}
