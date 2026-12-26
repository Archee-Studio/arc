use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part datum_frame { in is_primary_planar: flag
  in primary_contacts: number
  in primary_triangle_area_mm2: number
  in primary_dof_locked: number
  in has_secondary_datum: flag
  in secondary_contacts: number
  in secondary_point_dist_mm: number
  in dot_primary_secondary: number
  in ortho_tol: number
  in secondary_dof_locked: number
  in has_tertiary_datum: flag
  in tertiary_contacts: number
  in dot_tertiary_primary: number
  in dot_tertiary_secondary: number
  in tertiary_dof_locked: number }
part datum_target_set { in feature_span_mm: number
  in min_target_span_mm: number }
part gdt_callout { in modifier: text
  in feature_type: text
  in has_projected_zone: flag
  in h_projected_mm: number
  in t_mating_max_mm: number }
part gdt_fos_check { in modifier: text
  in feature_kind: text
  in actual_local_size_mm: number
  in mmc_size_mm: number
  in t_geom_mm: number
  in t_eff_mm: number
  in vc_mm: number }
part vc_mate_pair { in mmc_ext_mm: number
  in mmc_int_mm: number
  in t_geom_ext_mm: number
  in t_geom_int_mm: number
  in vc_ext_mm: number
  in vc_int_mm: number }
part size_spec { in standard: text
  in has_envelope_modifier: flag
  in size_operator: text
  in form_independent_of_size: flag }
part form_refinement { in usl_mm: number
  in lsl_mm: number
  in t_form_mm: number
  in precision_design: flag }
part runout_callout { in both_specified_same_datum: flag
  in t_circular_runout_mm: number
  in t_total_runout_mm: number
  in t_form_mm: number }
part composite_fcf { in is_composite_fcf: flag
  in t_lower_frtzf_mm: number
  in t_upper_pltzf_mm: number }
"#;

#[test]
fn gdt_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  df = datum_frame {{ is_primary_planar = true, primary_contacts = 3, primary_triangle_area_mm2 = 250, primary_dof_locked = 3, has_secondary_datum = true, secondary_contacts = 2, secondary_point_dist_mm = 40, dot_primary_secondary = 0.0, ortho_tol = 0.01, secondary_dof_locked = 2, has_tertiary_datum = true, tertiary_contacts = 1, dot_tertiary_primary = 0.0, dot_tertiary_secondary = 0.0, tertiary_dof_locked = 1 }}
  dt = datum_target_set {{ feature_span_mm = 100, min_target_span_mm = 65 }}
  c1 = gdt_callout {{ modifier = "M", feature_type = "cylinder", has_projected_zone = false, h_projected_mm = 0, t_mating_max_mm = 0 }}
  c2 = gdt_callout {{ modifier = "", feature_type = "tapped_hole", has_projected_zone = true, h_projected_mm = 14, t_mating_max_mm = 12 }}
  f1 = gdt_fos_check {{ modifier = "M", feature_kind = "external", actual_local_size_mm = 10.2, mmc_size_mm = 10.0, t_geom_mm = 0.0, t_eff_mm = 0.2, vc_mm = 10.0 }}
  vp = vc_mate_pair {{ mmc_ext_mm = 9.9, mmc_int_mm = 10.2, t_geom_ext_mm = 0.1, t_geom_int_mm = 0.1, vc_ext_mm = 10.0, vc_int_mm = 10.1 }}
  ss = size_spec {{ standard = "ISO", has_envelope_modifier = false, size_operator = "LP", form_independent_of_size = true }}
  fr = form_refinement {{ usl_mm = 10.05, lsl_mm = 9.95, t_form_mm = 0.04, precision_design = true }}
  ro = runout_callout {{ both_specified_same_datum = true, t_circular_runout_mm = 0.02, t_total_runout_mm = 0.05, t_form_mm = 0.01 }}
  cf = composite_fcf {{ is_composite_fcf = true, t_lower_frtzf_mm = 0.1, t_upper_pltzf_mm = 0.4 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  df = datum_frame {{ is_primary_planar = true, primary_contacts = 2, primary_triangle_area_mm2 = 0, primary_dof_locked = 2, has_secondary_datum = true, secondary_contacts = 1, secondary_point_dist_mm = 0, dot_primary_secondary = 0.2, ortho_tol = 0.01, secondary_dof_locked = 1, has_tertiary_datum = true, tertiary_contacts = 0, dot_tertiary_primary = 0.2, dot_tertiary_secondary = 0.2, tertiary_dof_locked = 0 }}
  dt = datum_target_set {{ feature_span_mm = 100, min_target_span_mm = 30 }}
  c1 = gdt_callout {{ modifier = "M", feature_type = "single_plane", has_projected_zone = false, h_projected_mm = 0, t_mating_max_mm = 0 }}
  c2 = gdt_callout {{ modifier = "", feature_type = "tapped_hole", has_projected_zone = true, h_projected_mm = 8, t_mating_max_mm = 12 }}
  f1 = gdt_fos_check {{ modifier = "M", feature_kind = "external", actual_local_size_mm = 10.2, mmc_size_mm = 10.0, t_geom_mm = 0.0, t_eff_mm = 0.5, vc_mm = 10.3 }}
  vp = vc_mate_pair {{ mmc_ext_mm = 9.9, mmc_int_mm = 10.1, t_geom_ext_mm = 0.2, t_geom_int_mm = 0.2, vc_ext_mm = 10.2, vc_int_mm = 9.8 }}
  ss = size_spec {{ standard = "ISO", has_envelope_modifier = false, size_operator = "GG", form_independent_of_size = false }}
  fr = form_refinement {{ usl_mm = 10.05, lsl_mm = 9.95, t_form_mm = 0.08, precision_design = true }}
  ro = runout_callout {{ both_specified_same_datum = true, t_circular_runout_mm = 0.08, t_total_runout_mm = 0.05, t_form_mm = 0.06 }}
  cf = composite_fcf {{ is_composite_fcf = true, t_lower_frtzf_mm = 0.4, t_upper_pltzf_mm = 0.4 }}
}}"#
    );
    assert_pack(
        "gdt",
        "std/gdt.arql",
        &good,
        &bad,
        &[
            "gdt_primary_datum_321",
            "gdt_secondary_datum_2pt",
            "gdt_tertiary_datum_1pt",
            "gdt_datum_target_spacing",
            "gdt_mmr_lmr_feature_of_size",
            "gdt_bonus_tolerance_calc",
            "gdt_virtual_condition_clearance",
            "gdt_zero_tol_at_mmc",
            "gdt_projected_tol_zone_height",
            "gdt_iso_default_lp_envelope",
            "gdt_form_bounded_by_size",
            "gdt_total_vs_circular_runout",
            "gdt_composite_fcf_refinement",
        ],
    );
}
