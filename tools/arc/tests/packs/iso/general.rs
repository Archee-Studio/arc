use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part linear_dim { in has_individual_tol: flag
  in nominal_mm: number
  in gen_class: text
  in tol_pm_mm: number }
part edge_feature { in has_individual_tol: flag
  in nominal_mm: number
  in gen_class: text
  in tol_pm_mm: number }
part angular_dim { in has_individual_tol: flag
  in shorter_side_mm: number
  in gen_class: text
  in tol_arcmin: number }
part surface_feature { in has_individual_gdt: flag
  in nominal_len_mm: number
  in shorter_side_mm: number
  in gdt_class: text
  in flatness_mm: number
  in perp_mm: number }
part symmetric_feature { in has_individual_gdt: flag
  in nominal_len_mm: number
  in gdt_class: text
  in symmetry_mm: number }
part rotational_feature { in has_individual_gdt: flag
  in gdt_class: text
  in runout_mm: number }
part drawing_metadata { in title_block_std: text
  in has_explicit_cylindricity_profile_pos: flag }
"#;

#[test]
fn general_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  ld = linear_dim {{ has_individual_tol = false, nominal_mm = 50, gen_class = "m", tol_pm_mm = 0.3 }}
  ls = linear_dim {{ has_individual_tol = true, nominal_mm = 0.3, gen_class = "m", tol_pm_mm = 0.05 }}
  ef = edge_feature {{ has_individual_tol = false, nominal_mm = 2, gen_class = "m", tol_pm_mm = 0.2 }}
  ad = angular_dim {{ has_individual_tol = false, shorter_side_mm = 30, gen_class = "m", tol_arcmin = 30 }}
  sf = surface_feature {{ has_individual_gdt = false, nominal_len_mm = 80, shorter_side_mm = 80, gdt_class = "K", flatness_mm = 0.15, perp_mm = 0.3 }}
  sy = symmetric_feature {{ has_individual_gdt = false, nominal_len_mm = 200, gdt_class = "K", symmetry_mm = 0.5 }}
  rf = rotational_feature {{ has_individual_gdt = false, gdt_class = "K", runout_mm = 0.15 }}
  dm = drawing_metadata {{ title_block_std = "ISO 2768-2", has_explicit_cylindricity_profile_pos = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  ld = linear_dim {{ has_individual_tol = false, nominal_mm = 50, gen_class = "m", tol_pm_mm = 0.5 }}
  ls = linear_dim {{ has_individual_tol = false, nominal_mm = 0.3, gen_class = "m", tol_pm_mm = 0.1 }}
  ef = edge_feature {{ has_individual_tol = false, nominal_mm = 2, gen_class = "m", tol_pm_mm = 0.5 }}
  ad = angular_dim {{ has_individual_tol = false, shorter_side_mm = 30, gen_class = "m", tol_arcmin = 60 }}
  sf = surface_feature {{ has_individual_gdt = false, nominal_len_mm = 80, shorter_side_mm = 80, gdt_class = "K", flatness_mm = 0.35, perp_mm = 0.6 }}
  sy = symmetric_feature {{ has_individual_gdt = false, nominal_len_mm = 200, gdt_class = "K", symmetry_mm = 0.9 }}
  rf = rotational_feature {{ has_individual_gdt = false, gdt_class = "K", runout_mm = 0.4 }}
  dm = drawing_metadata {{ title_block_std = "ISO 2768-2", has_explicit_cylindricity_profile_pos = false }}
}}"#
    );
    assert_pack(
        "general",
        "std/general.arql",
        &good,
        &bad,
        &[
            "iso2768_1_linear_tol",
            "iso2768_sub_half_mm_explicit",
            "iso2768_1_broken_edges",
            "iso2768_1_angular_tol",
            "iso2768_2_flatness_tol",
            "iso2768_2_perpendicularity_tol",
            "iso2768_2_symmetry_tol",
            "iso2768_2_circular_runout",
            "iso2768_2_omitted_gdt_guard",
        ],
    );
}
