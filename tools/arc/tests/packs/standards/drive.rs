use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part vbelt_drive { in dd1_mm: number
  in dd2_mm: number
  in center_a_mm: number
  in belt_type: text
  in belt_speed_ms: number
  in flex_rate_hz: number }
part vbelt_pulley { in dd_mm: number
  in min_dd_for_section_mm: number }
part chain_loop { in z1: number
  in z2: number
  in wrap_deg: number
  in inclination_deg: number
  in span_mm: number
  in normal_horizontal: flag
  in slack_pct: number
  in is_power_transmission: flag
  in pitch_count: number
  in uses_offset_link: flag }
part chain_drive { in pitch: length
  in centre: length }
part hex_fastener { in accessible_by_socket: flag
  in clearance_dia_mm: number
  in socket_d1_mm: number
  in socket_d2_mm: number }
"#;

#[test]
fn drive_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  vb = vbelt_drive {{ dd1_mm = 100, dd2_mm = 200, center_a_mm = 350, belt_type = "classical", belt_speed_ms = 18, flex_rate_hz = 40 }}
  vp = vbelt_pulley {{ dd_mm = 100, min_dd_for_section_mm = 71 }}
  cd = chain_loop {{ z1 = 21, z2 = 63, wrap_deg = 145, inclination_deg = 30, span_mm = 500, normal_horizontal = true, slack_pct = 4, is_power_transmission = true, pitch_count = 102, uses_offset_link = false }}
  cr = chain_drive {{ pitch = 12.7 mm, centre = 500 mm }}
  hf = hex_fastener {{ accessible_by_socket = true, clearance_dia_mm = 26, socket_d1_mm = 24.1, socket_d2_mm = 23.1 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  vb = vbelt_drive {{ dd1_mm = 100, dd2_mm = 200, center_a_mm = 150, belt_type = "classical", belt_speed_ms = 35, flex_rate_hz = 95 }}
  vp = vbelt_pulley {{ dd_mm = 55, min_dd_for_section_mm = 71 }}
  cd = chain_loop {{ z1 = 15, z2 = 135, wrap_deg = 95, inclination_deg = 75, span_mm = 250, normal_horizontal = true, slack_pct = 0.5, is_power_transmission = true, pitch_count = 101, uses_offset_link = true }}
  cr = chain_drive {{ pitch = 12.7 mm, centre = 250 mm }}
  hf = hex_fastener {{ accessible_by_socket = true, clearance_dia_mm = 20, socket_d1_mm = 24.1, socket_d2_mm = 23.1 }}
}}"#
    );
    assert_pack(
        "drive",
        "std/drive.arql",
        &good,
        &bad,
        &[
            "vbelt_center_distance_band",
            "vbelt_speed_and_flex_limit",
            "vbelt_min_pulley_dia",
            "chain_teeth_and_ratio",
            "chain_layout_geometry",
            "chain_slack_allowance",
            "chain_no_offset_link",
            "iso2725_socket_clearance",
            "chain_max_driven_teeth",
            "chain_centre_distance",
        ],
    );
}
