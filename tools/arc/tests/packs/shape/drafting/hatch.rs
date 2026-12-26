use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part hatch_angle { in edge_angle_deg: number
  in theta_deg: number }
part hatch_adjacent_pair { in theta_a_deg: number
  in theta_b_deg: number }
part hatch_triple_junction { in theta_a_deg: number
  in theta_b_deg: number
  in theta_c_deg: number
  in pitch_a_mm: number
  in pitch_b_mm: number
  in pitch_c_mm: number
  in phase_ab_offset: flag
  in phase_bc_offset: flag
  in phase_ac_offset: flag }
part hatch_same_part_islands { in same_part: flag
  in theta_i_deg: number
  in theta_j_deg: number
  in pitch_i_mm: number
  in pitch_j_mm: number
  in width_i_mm: number
  in width_j_mm: number }
part hatch_line_style { in iso_line_type: text
  in d_thick_mm: number
  in d_narrow_mm: number }
part hatch_pitch_floor { in d_thick_mm: number
  in pitch_paper_mm: number }
part hatch_small_part { in span_mm: number
  in d_thick_mm: number
  in pitch_paper_mm: number }
part hatch_large_part { in span_mm: number
  in pitch_paper_mm: number
  in contour_band: flag }
part hatch_thin_section { in thickness_paper_mm: number
  in solid_black: flag }
part hatch_solid_pair { in touching_solid_parts: flag
  in white_gap_paper_mm: number }
part hatch_longitudinal_fastener { in longitudinal: flag
  in part_type: text
  in hatched: flag }
part hatch_longitudinal_element { in longitudinal: flag
  in part_type: text
  in hatched: flag }
part hatch_rib_web { in feature: text
  in longitudinal: flag
  in hatched: flag }
part hatch_break_line { in iso_line_type: text
  in d_thick_mm: number
  in width_mm: number
  in span_mm: number
  in wave_amp_mm: number
  in coincides_outline: flag
  in coincides_axis: flag }
"#;

#[test]
fn hatch_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  h1 = hatch_angle {{ edge_angle_deg = 0, theta_deg = 45 }}
  h2 = hatch_adjacent_pair {{ theta_a_deg = 45, theta_b_deg = -45 }}
  h3 = hatch_triple_junction {{ theta_a_deg = 45, theta_b_deg = -45, theta_c_deg = 45, pitch_a_mm = 2.0, pitch_b_mm = 2.0, pitch_c_mm = 3.0, phase_ab_offset = false, phase_bc_offset = false, phase_ac_offset = false }}
  h4 = hatch_same_part_islands {{ same_part = true, theta_i_deg = 45, theta_j_deg = 45, pitch_i_mm = 2.5, pitch_j_mm = 2.5, width_i_mm = 0.25, width_j_mm = 0.25 }}
  h5 = hatch_line_style {{ iso_line_type = "01.1.5", d_thick_mm = 0.5, d_narrow_mm = 0.25 }}
  h6 = hatch_pitch_floor {{ d_thick_mm = 0.5, pitch_paper_mm = 1.2 }}
  h7 = hatch_small_part {{ span_mm = 12, d_thick_mm = 0.5, pitch_paper_mm = 1.5 }}
  h8 = hatch_large_part {{ span_mm = 150, pitch_paper_mm = 5.0, contour_band = false }}
  h9 = hatch_thin_section {{ thickness_paper_mm = 1.0, solid_black = true }}
  h10 = hatch_solid_pair {{ touching_solid_parts = true, white_gap_paper_mm = 0.8 }}
  h11 = hatch_longitudinal_fastener {{ longitudinal = true, part_type = "bolt", hatched = false }}
  h12 = hatch_longitudinal_element {{ longitudinal = true, part_type = "parallel_key", hatched = false }}
  h13 = hatch_rib_web {{ feature = "rib", longitudinal = true, hatched = false }}
  h14 = hatch_break_line {{ iso_line_type = "01.1.18", d_thick_mm = 0.5, width_mm = 0.25, span_mm = 50, wave_amp_mm = 1.5, coincides_outline = false, coincides_axis = false }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  h1 = hatch_angle {{ edge_angle_deg = 45, theta_deg = 45 }}
  h2 = hatch_adjacent_pair {{ theta_a_deg = 45, theta_b_deg = 45 }}
  h3 = hatch_triple_junction {{ theta_a_deg = 45, theta_b_deg = -45, theta_c_deg = 45, pitch_a_mm = 2.0, pitch_b_mm = 2.0, pitch_c_mm = 2.0, phase_ab_offset = false, phase_bc_offset = false, phase_ac_offset = false }}
  h4 = hatch_same_part_islands {{ same_part = true, theta_i_deg = 45, theta_j_deg = -45, pitch_i_mm = 2.5, pitch_j_mm = 3.0, width_i_mm = 0.25, width_j_mm = 0.25 }}
  h5 = hatch_line_style {{ iso_line_type = "01.2", d_thick_mm = 0.5, d_narrow_mm = 0.5 }}
  h6 = hatch_pitch_floor {{ d_thick_mm = 0.7, pitch_paper_mm = 1.0 }}
  h7 = hatch_small_part {{ span_mm = 12, d_thick_mm = 0.5, pitch_paper_mm = 0.8 }}
  h8 = hatch_large_part {{ span_mm = 150, pitch_paper_mm = 2.0, contour_band = false }}
  h9 = hatch_thin_section {{ thickness_paper_mm = 1.0, solid_black = false }}
  h10 = hatch_solid_pair {{ touching_solid_parts = true, white_gap_paper_mm = 0.3 }}
  h11 = hatch_longitudinal_fastener {{ longitudinal = true, part_type = "bolt", hatched = true }}
  h12 = hatch_longitudinal_element {{ longitudinal = true, part_type = "parallel_key", hatched = true }}
  h13 = hatch_rib_web {{ feature = "rib", longitudinal = true, hatched = true }}
  h14 = hatch_break_line {{ iso_line_type = "01.1.18", d_thick_mm = 0.5, width_mm = 0.5, span_mm = 50, wave_amp_mm = 4.0, coincides_outline = true, coincides_axis = false }}
}}"#
    );
    assert_pack(
        "hatch",
        "std/hatch.arql",
        &good,
        &bad,
        &[
            "hatch_primary_angle",
            "hatch_adjacent_opposite",
            "hatch_three_part_junction",
            "hatch_disjoint_island_uniform",
            "hatch_line_weight_ratio",
            "hatch_min_pitch_floor",
            "hatch_small_part_pitch",
            "hatch_large_part_pitch",
            "hatch_thin_solid_fill",
            "hatch_solid_white_gap",
            "hatch_unsectioned_shafts_fasteners",
            "hatch_unsectioned_pins_keys_balls",
            "hatch_unsectioned_ribs_webs",
            "hatch_broken_out_boundary",
        ],
    );
}
