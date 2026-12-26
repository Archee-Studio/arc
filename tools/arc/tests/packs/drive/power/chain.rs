use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part roller_chain_spec { in pitch_mm: number
  in z1: number
  in z2: number
  in speed_class: text
  in slow_smooth: flag
  in delta_v_ratio: number }
part roller_chain_layout { in pitch_mm: number
  in d_o_small_mm: number
  in d_o_large_mm: number
  in radial_clearance_mm: number
  in center_mm: number
  in steady_load: flag
  in application: text
  in wrap_deg: number
  in sag_mm: number }
part narrow_vbelt_drive { in section: text
  in d_small_mm: number
  in d_large_mm: number
  in center_mm: number
  in belt_type: text
  in v_ms: number
  in f_flex_hz: number
  in pulley_balance: text
  in belt_length_mm: number
  in c_min_install_mm: number
  in c_max_tension_mm: number }
part timing_belt_drive { in d_small_mm: number
  in center_mm: number
  in teeth_in_mesh: number
  in flanged_pulleys: number }
"#;

const RULES: [&str; 13] = [
    "iso606_b_series_pitch",
    "roller_chain_min_pinion_teeth",
    "roller_chain_max_driven_teeth",
    "roller_chain_chordal_variation",
    "roller_chain_center_distance",
    "roller_chain_wrap_angle",
    "roller_chain_max_ratio",
    "roller_chain_sag_allowance",
    "vbelt_min_datum_diameter",
    "vbelt_min_wrap_angle",
    "vbelt_speed_flex_balance",
    "vbelt_center_adjustment",
    "timing_belt_teeth_and_flanges",
];

#[test]
fn chain_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  cs = roller_chain_spec {{ pitch_mm = 12.7, z1 = 19, z2 = 95, speed_class = "high", slow_smooth = false, delta_v_ratio = 0.01364 }}
  cl = roller_chain_layout {{ pitch_mm = 12.7, d_o_small_mm = 82, d_o_large_mm = 390, radial_clearance_mm = 10, center_mm = 508, steady_load = true, application = "drive", wrap_deg = 145, sag_mm = 7.5 }}
  vb = narrow_vbelt_drive {{ section = "SPB", d_small_mm = 160, d_large_mm = 320, center_mm = 600, belt_type = "wrapped", v_ms = 25, f_flex_hz = 40, pulley_balance = "G16", belt_length_mm = 1960, c_min_install_mm = 560, c_max_tension_mm = 645 }}
  tb = timing_belt_drive {{ d_small_mm = 60, center_mm = 500, teeth_in_mesh = 8, flanged_pulleys = 2 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  cs = roller_chain_spec {{ pitch_mm = 14.0, z1 = 13, z2 = 130, speed_class = "high", slow_smooth = false, delta_v_ratio = 0.02906 }}
  cl = roller_chain_layout {{ pitch_mm = 12.7, d_o_small_mm = 82, d_o_large_mm = 390, radial_clearance_mm = 10, center_mm = 300, steady_load = true, application = "drive", wrap_deg = 110, sag_mm = 10 }}
  vb = narrow_vbelt_drive {{ section = "SPB", d_small_mm = 125, d_large_mm = 425, center_mm = 250, belt_type = "wrapped", v_ms = 35, f_flex_hz = 110, pulley_balance = "G16", belt_length_mm = 1400, c_min_install_mm = 240, c_max_tension_mm = 260 }}
  tb = timing_belt_drive {{ d_small_mm = 60, center_mm = 500, teeth_in_mesh = 5, flanged_pulleys = 1 }}
}}"#
    );
    assert_pack("chain", "std/chain.arql", &good, &bad, &RULES);
}
