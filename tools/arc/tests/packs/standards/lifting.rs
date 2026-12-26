use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part steel_bolt_hole { in hole_d0_mm: number
  in e1_mm: number
  in e2_mm: number
  in exposed_to_weather: flag
  in plate_t_mm: number }
part steel_bolt_pattern { in hole_d0_mm: number
  in p1_mm: number
  in p2_mm: number
  in plate_t_mm: number }
part steel_bolt { in fv_ed: number
  in fv_rd: number
  in ft_ed: number
  in ft_rd: number }
part fillet_weld { in load_carrying: flag
  in throat_a_mm: number
  in eff_len_mm: number }
part butt_weld { in partial_penetration: flag
  in procedure_test_proven: flag
  in eff_throat_mm: number
  in nominal_depth_mm: number }
part lifting_eyebolt { in standard: text
  in sling_angle_from_vert_deg: number
  in load_per_eye_kg: number
  in derated_wll_kg: number }
part lifting_setup { in eyebolt_std: text
  in eye_count: number
  in sling_angle_deg: number
  in plane_misalign_deg: number
  in total_load_kg: number
  in single_wll_kg: number }
part pinned_hole { in shear_load: number
  in bearing_cap: number
  in tearout_cap: number }
"#;

#[test]
fn lifting_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  bh = steel_bolt_hole {{ hole_d0_mm = 18, e1_mm = 30, e2_mm = 30, exposed_to_weather = true, plate_t_mm = 10 }}
  bp = steel_bolt_pattern {{ hole_d0_mm = 18, p1_mm = 50, p2_mm = 50, plate_t_mm = 10 }}
  sb = steel_bolt {{ fv_ed = 20, fv_rd = 60, ft_ed = 30, ft_rd = 80 }}
  fw = fillet_weld {{ load_carrying = true, throat_a_mm = 5, eff_len_mm = 40 }}
  bw = butt_weld {{ partial_penetration = true, procedure_test_proven = false, eff_throat_mm = 8, nominal_depth_mm = 10 }}
  le = lifting_eyebolt {{ standard = "DIN-580", sling_angle_from_vert_deg = 45, load_per_eye_kg = 400, derated_wll_kg = 500 }}
  ls = lifting_setup {{ eyebolt_std = "ISO-3266", eye_count = 2, sling_angle_deg = 30, plane_misalign_deg = 3, total_load_kg = 1200, single_wll_kg = 1000 }}
  ph = pinned_hole {{ shear_load = 40, bearing_cap = 60, tearout_cap = 55 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  bh = steel_bolt_hole {{ hole_d0_mm = 18, e1_mm = 15, e2_mm = 95, exposed_to_weather = true, plate_t_mm = 10 }}
  bp = steel_bolt_pattern {{ hole_d0_mm = 18, p1_mm = 30, p2_mm = 30, plate_t_mm = 10 }}
  sb = steel_bolt {{ fv_ed = 50, fv_rd = 60, ft_ed = 60, ft_rd = 80 }}
  fw = fillet_weld {{ load_carrying = true, throat_a_mm = 2, eff_len_mm = 20 }}
  bw = butt_weld {{ partial_penetration = true, procedure_test_proven = false, eff_throat_mm = 9.5, nominal_depth_mm = 10 }}
  le = lifting_eyebolt {{ standard = "DIN-580", sling_angle_from_vert_deg = 70, load_per_eye_kg = 600, derated_wll_kg = 350 }}
  ls = lifting_setup {{ eyebolt_std = "ISO-3266", eye_count = 2, sling_angle_deg = 55, plane_misalign_deg = 12, total_load_kg = 1800, single_wll_kg = 1000 }}
  ph = pinned_hole {{ shear_load = 70, bearing_cap = 60, tearout_cap = 55 }}
}}"#
    );
    assert_pack(
        "lifting",
        "std/lifting.arql",
        &good,
        &bad,
        &[
            "ec3_bolt_edge_min",
            "ec3_bolt_edge_max",
            "ec3_bolt_pitch_limits",
            "ec3_bolt_shear_tension_interaction",
            "ec3_fillet_weld_min",
            "ec3_partial_pen_throat_deduct",
            "din580_eyebolt_angle_wll",
            "iso3266_inclined_pair_rule",
            "aisc_hole_bearing_tearout",
        ],
    );
}
