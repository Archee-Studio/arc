use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part gear_blank_view { in standard_view: flag
  in omit_individual_teeth: flag
  in bounded_by_tip_surface: flag }
part gear_tip_circle { in line_type: text
  in weight_mm: number }
part gear_pitch_circle { in present: flag
  in line_type: text
  in extends_beyond_contour: flag
  in drawn_in_section: flag }
part gear_root_circle { in view: text
  in line_type: text }
part gear_axial_section { in axial_cut: flag
  in opposed_teeth: number
  in teeth_hatched: flag }
part gear_section_body { in axial_cut: flag
  in rim_hatched: flag
  in hub_hatched: flag
  in longitudinal_rib_hatched: flag
  in spoke_hatched: flag }
part helical_tooth_symbol { in helical: flag
  in line_count: number
  in line_type: text
  in centered: flag
  in hand: text }
part herringbone_symbol { in double_helical: flag
  in line_count: number
  in shape: text
  in line_type: text }
part spiral_bevel_symbol { in curved_tooth: flag
  in line_count: number
  in shape: text
  in line_type: text }
part gear_pair_symbol { in in_mesh: flag
  in annotated_gears: number }
part worm_shaft_view { in unsectioned: flag
  in tip_line_type: text
  in pitch_line_type: text
  in root_omitted_unsectioned: flag }
part worm_wheel_throat { in module_mm: number
  in d_a1_mm: number
  in d_1_mm: number
  in d_2_mm: number
  in c_factor: number
  in r_throat_mm: number
  in center_dist_mm: number }
part worm_wheel_midplane { in present: flag
  in midplane_line_type: text
  in through_throat_midplane: flag
  in median_pitch_normal_to_axis: flag }
part gear_pair_mesh { in d_1_mm: number
  in d_2_mm: number
  in center_dist_mm: number
  in parallel_neither_hidden: flag
  in obscured_tip: text }
"#;

#[test]
fn geardraft_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  g1 = gear_blank_view {{ standard_view = true, omit_individual_teeth = true, bounded_by_tip_surface = true }}
  g2 = gear_tip_circle {{ line_type = "continuous_thick", weight_mm = 0.5 }}
  g3 = gear_pitch_circle {{ present = true, line_type = "thin_long_dash_dot", extends_beyond_contour = true, drawn_in_section = true }}
  g4 = gear_root_circle {{ view = "axial_section", line_type = "continuous_thick" }}
  g5 = gear_axial_section {{ axial_cut = true, opposed_teeth = 2, teeth_hatched = false }}
  g6 = gear_section_body {{ axial_cut = true, rim_hatched = true, hub_hatched = true, longitudinal_rib_hatched = false, spoke_hatched = false }}
  g7 = helical_tooth_symbol {{ helical = true, line_count = 3, line_type = "continuous_thin", centered = true, hand = "RH" }}
  g8 = herringbone_symbol {{ double_helical = true, line_count = 3, shape = "chevron_V", line_type = "continuous_thin" }}
  g9 = spiral_bevel_symbol {{ curved_tooth = true, line_count = 3, shape = "curved_arc", line_type = "continuous_thin" }}
  g10 = gear_pair_symbol {{ in_mesh = true, annotated_gears = 1 }}
  g11 = worm_shaft_view {{ unsectioned = true, tip_line_type = "continuous_thick", pitch_line_type = "thin_long_dash_dot", root_omitted_unsectioned = true }}
  g12 = worm_wheel_throat {{ module_mm = 4.0, d_a1_mm = 48.0, d_1_mm = 40.0, d_2_mm = 120.0, c_factor = 0.2, r_throat_mm = 24.8, center_dist_mm = 80.0 }}
  g13 = worm_wheel_midplane {{ present = true, midplane_line_type = "thin_long_dash_dot", through_throat_midplane = true, median_pitch_normal_to_axis = true }}
  g14 = gear_pair_mesh {{ d_1_mm = 60.0, d_2_mm = 120.0, center_dist_mm = 90.0, parallel_neither_hidden = true, obscured_tip = "dashed" }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  g1 = gear_blank_view {{ standard_view = true, omit_individual_teeth = false, bounded_by_tip_surface = false }}
  g2 = gear_tip_circle {{ line_type = "continuous_thin", weight_mm = 0.25 }}
  g3 = gear_pitch_circle {{ present = true, line_type = "continuous_thin", extends_beyond_contour = false, drawn_in_section = false }}
  g4 = gear_root_circle {{ view = "axial_section", line_type = "dashed_thin" }}
  g5 = gear_axial_section {{ axial_cut = true, opposed_teeth = 1, teeth_hatched = true }}
  g6 = gear_section_body {{ axial_cut = true, rim_hatched = true, hub_hatched = true, longitudinal_rib_hatched = true, spoke_hatched = true }}
  g7 = helical_tooth_symbol {{ helical = true, line_count = 2, line_type = "continuous_thick", centered = false, hand = "RH" }}
  g8 = herringbone_symbol {{ double_helical = true, line_count = 2, shape = "straight", line_type = "continuous_thin" }}
  g9 = spiral_bevel_symbol {{ curved_tooth = true, line_count = 2, shape = "straight", line_type = "continuous_thin" }}
  g10 = gear_pair_symbol {{ in_mesh = true, annotated_gears = 2 }}
  g11 = worm_shaft_view {{ unsectioned = true, tip_line_type = "continuous_thin", pitch_line_type = "continuous_thin", root_omitted_unsectioned = false }}
  g12 = worm_wheel_throat {{ module_mm = 4.0, d_a1_mm = 48.0, d_1_mm = 40.0, d_2_mm = 120.0, c_factor = 0.1, r_throat_mm = 20.0, center_dist_mm = 82.0 }}
  g13 = worm_wheel_midplane {{ present = true, midplane_line_type = "continuous_thin", through_throat_midplane = false, median_pitch_normal_to_axis = false }}
  g14 = gear_pair_mesh {{ d_1_mm = 60.0, d_2_mm = 120.0, center_dist_mm = 92.0, parallel_neither_hidden = false, obscured_tip = "continuous" }}
}}"#
    );
    assert_pack(
        "geardraft",
        "std/geardraft.arql",
        &good,
        &bad,
        &[
            "gear_blank_omit_teeth",
            "gear_tip_circle_line",
            "gear_pitch_circle_chain",
            "gear_root_circle_line",
            "gear_axial_opposed_teeth",
            "gear_section_parts_hatched",
            "helical_tooth_direction_lines",
            "herringbone_chevron_lines",
            "spiral_bevel_direction_arcs",
            "gear_pair_single_annotation",
            "worm_shaft_representation",
            "worm_wheel_throat_radius",
            "worm_wheel_midplane_line",
            "gear_pair_mesh_tangency",
        ],
    );
}
