use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part manufactured_surface { in process: text
  in ra_um: number
  in is_functional_seal_or_bearing: flag }
part roughness_spec { in ra_upper_um: number
  in cutoff_lc_mm: number
  in eval_len_le_mm: number
  in standard: text
  in acceptance_rule: text
  in explicit_16pct_modifier: flag }
part shaft_center_hole { in hole_form: text
  in shaft_dia_mm: number
  in pilot_d1_mm: number
  in cone_d2_mm: number
  in protect_d3_mm: number }
part edge_callout { in standard: text
  in sign: text
  in has_size_limit: flag
  in is_mating_shaft_or_bore: flag }
part datum_reference_frame { in is_prismatic_100pct_drf: flag
  in dof_locked: number
  in b_perp_a: flag
  in c_perp_a: flag
  in c_perp_b: flag }
"#;

#[test]
fn surface_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  mc = manufactured_surface {{ process = "sand_casting", ra_um = 12.5, is_functional_seal_or_bearing = false }}
  mm = manufactured_surface {{ process = "finish_milling", ra_um = 1.6, is_functional_seal_or_bearing = false }}
  ma = manufactured_surface {{ process = "surface_grinding", ra_um = 0.4, is_functional_seal_or_bearing = true }}
  rs = roughness_spec {{ ra_upper_um = 1.6, cutoff_lc_mm = 0.8, eval_len_le_mm = 4.0, standard = "ISO 21920", acceptance_rule = "max", explicit_16pct_modifier = false }}
  ca = shaft_center_hole {{ hole_form = "A", shaft_dia_mm = 30, pilot_d1_mm = 4.0, cone_d2_mm = 8.5, protect_d3_mm = 0 }}
  cb = shaft_center_hole {{ hole_form = "B", shaft_dia_mm = 30, pilot_d1_mm = 4.0, cone_d2_mm = 8.5, protect_d3_mm = 12.5 }}
  cr = shaft_center_hole {{ hole_form = "R", shaft_dia_mm = 30, pilot_d1_mm = 4.0, cone_d2_mm = 8.5, protect_d3_mm = 0 }}
  ea = edge_callout {{ standard = "ISO 13715", sign = "±", has_size_limit = true, is_mating_shaft_or_bore = false }}
  em = edge_callout {{ standard = "ISO 13715", sign = "-", has_size_limit = true, is_mating_shaft_or_bore = true }}
  df = datum_reference_frame {{ is_prismatic_100pct_drf = true, dof_locked = 6, b_perp_a = true, c_perp_a = true, c_perp_b = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  mc = manufactured_surface {{ process = "sand_casting", ra_um = 0.4, is_functional_seal_or_bearing = false }}
  mm = manufactured_surface {{ process = "rough_milling", ra_um = 0.8, is_functional_seal_or_bearing = false }}
  ma = manufactured_surface {{ process = "surface_grinding", ra_um = 0.05, is_functional_seal_or_bearing = false }}
  rs = roughness_spec {{ ra_upper_um = 1.6, cutoff_lc_mm = 0.25, eval_len_le_mm = 1.0, standard = "ISO 21920", acceptance_rule = "16pct", explicit_16pct_modifier = false }}
  ca = shaft_center_hole {{ hole_form = "A", shaft_dia_mm = 30, pilot_d1_mm = 2.5, cone_d2_mm = 5.3, protect_d3_mm = 0 }}
  cb = shaft_center_hole {{ hole_form = "B", shaft_dia_mm = 30, pilot_d1_mm = 4.0, cone_d2_mm = 8.5, protect_d3_mm = 8.0 }}
  cr = shaft_center_hole {{ hole_form = "R", shaft_dia_mm = 30, pilot_d1_mm = 4.0, cone_d2_mm = 5.3, protect_d3_mm = 0 }}
  ea = edge_callout {{ standard = "ISO 13715", sign = "±", has_size_limit = false, is_mating_shaft_or_bore = false }}
  em = edge_callout {{ standard = "ISO 13715", sign = "±", has_size_limit = false, is_mating_shaft_or_bore = true }}
  df = datum_reference_frame {{ is_prismatic_100pct_drf = true, dof_locked = 5, b_perp_a = true, c_perp_a = false, c_perp_b = true }}
}}"#
    );
    assert_pack(
        "surface",
        "std/surface.arql",
        &good,
        &bad,
        &[
            "process_ra_casting_forming",
            "process_ra_machining_edm",
            "process_ra_abrasive",
            "ra_cost_multiplier_guard",
            "iso21920_setting_class",
            "iso21920_default_max_rule",
            "iso6411_type_a_sizing",
            "iso6411_type_b_sizing",
            "iso6411_type_r_sizing",
            "iso13715_sign_semantics",
            "mating_edge_forbids_burr",
            "iso5459_drf_321_ortho",
        ],
    );
}
