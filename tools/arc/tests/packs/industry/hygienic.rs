use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part hygienic_surface { in product_contact: flag
  in ra_um: number }
part bpe_sf1_surface { in product_contact: flag
  in ra_um: number }
part bpe_sf4_surface { in product_contact: flag
  in ra_um: number
  in electropolished: flag }
part hygienic_corner { in standard: text
  in internal_angle_deg: number
  in r_fillet_mm: number }
part hygienic_corner_cip { in standard: text
  in r_fillet_mm: number }
part hygienic_dead_leg { in l_dead_mm: number
  in d_branch_mm: number }
part hygienic_dead_leg_strict { in l_dead_mm: number
  in d_branch_mm: number }
part hygienic_pipe_run { in standard: text
  in slope_pct: number
  in counter_slopes: number }
part hygienic_floor_slope { in drain_slope_deg: number }
part hygienic_fastener_zone { in product_contact: flag
  in exposed_threads: number }
part hygienic_oring_seal { in squeeze_pct: number
  in has_metal_stop: flag }
part hygienic_gasket_fit { in recession_mm: number
  in protrusion_mm: number }
part hygienic_weld_joint { in product_contact: flag
  in full_penetration_butt: flag
  in lap_welds: number
  in intermittent_welds: number }
part hygienic_weld_finish { in grade: text
  in ra_weld_id_um: number }
"#;

#[test]
fn hygienic_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  h1 = hygienic_surface {{ product_contact = true, ra_um = 0.6 }}
  h2 = bpe_sf1_surface {{ product_contact = true, ra_um = 0.45 }}
  h3 = bpe_sf4_surface {{ product_contact = true, ra_um = 0.35, electropolished = true }}
  h4 = hygienic_corner {{ standard = "3A", internal_angle_deg = 90, r_fillet_mm = 3.5 }}
  h5 = hygienic_corner_cip {{ standard = "EHEDG", r_fillet_mm = 6.0 }}
  h6 = hygienic_dead_leg {{ l_dead_mm = 40, d_branch_mm = 25 }}
  h7 = hygienic_dead_leg_strict {{ l_dead_mm = 30, d_branch_mm = 25 }}
  h8 = hygienic_pipe_run {{ standard = "3A", slope_pct = 2.0, counter_slopes = 0 }}
  h9 = hygienic_floor_slope {{ drain_slope_deg = 3.5 }}
  h10 = hygienic_fastener_zone {{ product_contact = true, exposed_threads = 0 }}
  h11 = hygienic_oring_seal {{ squeeze_pct = 20.0, has_metal_stop = true }}
  h12 = hygienic_gasket_fit {{ recession_mm = 0.0, protrusion_mm = 0.5 }}
  h13 = hygienic_weld_joint {{ product_contact = true, full_penetration_butt = true, lap_welds = 0, intermittent_welds = 0 }}
  h14 = hygienic_weld_finish {{ grade = "SF4", ra_weld_id_um = 0.32 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  h1 = hygienic_surface {{ product_contact = true, ra_um = 1.6 }}
  h2 = bpe_sf1_surface {{ product_contact = true, ra_um = 0.8 }}
  h3 = bpe_sf4_surface {{ product_contact = true, ra_um = 0.35, electropolished = false }}
  h4 = hygienic_corner {{ standard = "3A", internal_angle_deg = 90, r_fillet_mm = 2.0 }}
  h5 = hygienic_corner_cip {{ standard = "EHEDG", r_fillet_mm = 4.0 }}
  h6 = hygienic_dead_leg {{ l_dead_mm = 60, d_branch_mm = 25 }}
  h7 = hygienic_dead_leg_strict {{ l_dead_mm = 45, d_branch_mm = 25 }}
  h8 = hygienic_pipe_run {{ standard = "3A", slope_pct = 1.0, counter_slopes = 1 }}
  h9 = hygienic_floor_slope {{ drain_slope_deg = 1.5 }}
  h10 = hygienic_fastener_zone {{ product_contact = true, exposed_threads = 2 }}
  h11 = hygienic_oring_seal {{ squeeze_pct = 30.0, has_metal_stop = false }}
  h12 = hygienic_gasket_fit {{ recession_mm = 0.5, protrusion_mm = 3.0 }}
  h13 = hygienic_weld_joint {{ product_contact = true, full_penetration_butt = false, lap_welds = 1, intermittent_welds = 0 }}
  h14 = hygienic_weld_finish {{ grade = "SF4", ra_weld_id_um = 0.55 }}
}}"#
    );
    assert_pack(
        "hygienic",
        "std/hygienic.arql",
        &good,
        &bad,
        &[
            "hygienic_product_finish",
            "asme_bpe_sf1_finish",
            "asme_bpe_sf4_finish",
            "hygienic_corner_radius_min",
            "hygienic_corner_radius_preferred",
            "hygienic_dead_leg_max",
            "hygienic_dead_leg_ehedg",
            "hygienic_pipe_slope",
            "hygienic_surface_drain_slope",
            "hygienic_no_exposed_threads",
            "hygienic_oring_squeeze",
            "hygienic_flush_gasket",
            "hygienic_full_pen_butt_weld",
            "hygienic_weld_id_finish",
        ],
    );
}
