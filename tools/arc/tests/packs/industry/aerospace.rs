use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part aero_metal_edge { in d_mm: number
  in e_mm: number
  in flush_head: flag }
part aero_bearing_edge { in d_mm: number
  in e_mm: number
  in bearing_reduced: flag }
part aero_cfrp_edge { in d_mm: number
  in e_mm: number }
part aero_rivet_pitch { in d_mm: number
  in pitch_mm: number
  in pressurized: flag }
part aero_rivet_gauge { in d_mm: number
  in pitch_mm: number
  in gauge_mm: number }
part aero_cfrp_spacing { in d_mm: number
  in spacing_mm: number
  in width_mm: number }
part aero_rivet_sheet { in d_rivet_mm: number
  in t_min_mm: number }
part aero_countersink_sheet { in t_top_mm: number
  in h_head_mm: number
  in use_dimple: flag }
part aero_locking_feature { in spaceflight_joint: flag
  in has_independent_lock: flag
  in jam_nut_alone: flag }
part aero_thread_engage { in d_mm: number
  in engagement_mm: number
  in protrusion_pitches: number
  in substrate: text }
part aero_insert_edge { in d_head_mm: number
  in e_mm: number }
part aero_insert_depth { in core_depth_mm: number
  in insert_len_mm: number }
part aero_galvanic_contact { in cfrp_al_contact: flag
  in has_gfrp_ply: flag
  in has_faying_sealant: flag }
part aero_hybrid_fastener { in pierces_cfrp_al: flag
  in wet_install: flag
  in insulating_sleeve: flag
  in material: text }
"#;

#[test]
fn aerospace_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  a1 = aero_metal_edge {{ d_mm = 4.0, e_mm = 10.0, flush_head = true }}
  a2 = aero_bearing_edge {{ d_mm = 5.0, e_mm = 8.0, bearing_reduced = true }}
  a3 = aero_cfrp_edge {{ d_mm = 6.0, e_mm = 18.0 }}
  a4 = aero_rivet_pitch {{ d_mm = 4.0, pitch_mm = 20.0, pressurized = true }}
  a5 = aero_rivet_gauge {{ d_mm = 4.0, pitch_mm = 20.0, gauge_mm = 15.0 }}
  a6 = aero_cfrp_spacing {{ d_mm = 6.0, spacing_mm = 30.0, width_mm = 24.0 }}
  a7 = aero_rivet_sheet {{ d_rivet_mm = 3.2, t_min_mm = 1.2 }}
  a8 = aero_countersink_sheet {{ t_top_mm = 1.6, h_head_mm = 1.0, use_dimple = false }}
  a9 = aero_locking_feature {{ spaceflight_joint = true, has_independent_lock = true, jam_nut_alone = false }}
  a10 = aero_thread_engage {{ d_mm = 6.0, engagement_mm = 9.0, protrusion_pitches = 2.5, substrate = "aluminum" }}
  a11 = aero_insert_edge {{ d_head_mm = 12.0, e_mm = 24.0 }}
  a12 = aero_insert_depth {{ core_depth_mm = 12.0, insert_len_mm = 10.5 }}
  a13 = aero_galvanic_contact {{ cfrp_al_contact = true, has_gfrp_ply = true, has_faying_sealant = true }}
  a14 = aero_hybrid_fastener {{ pierces_cfrp_al = true, wet_install = true, insulating_sleeve = false, material = "Ti" }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  a1 = aero_metal_edge {{ d_mm = 4.0, e_mm = 8.0, flush_head = true }}
  a2 = aero_bearing_edge {{ d_mm = 5.0, e_mm = 8.0, bearing_reduced = false }}
  a3 = aero_cfrp_edge {{ d_mm = 6.0, e_mm = 12.0 }}
  a4 = aero_rivet_pitch {{ d_mm = 4.0, pitch_mm = 30.0, pressurized = true }}
  a5 = aero_rivet_gauge {{ d_mm = 4.0, pitch_mm = 20.0, gauge_mm = 10.0 }}
  a6 = aero_cfrp_spacing {{ d_mm = 6.0, spacing_mm = 18.0, width_mm = 20.0 }}
  a7 = aero_rivet_sheet {{ d_rivet_mm = 4.8, t_min_mm = 1.2 }}
  a8 = aero_countersink_sheet {{ t_top_mm = 1.2, h_head_mm = 1.0, use_dimple = false }}
  a9 = aero_locking_feature {{ spaceflight_joint = true, has_independent_lock = false, jam_nut_alone = true }}
  a10 = aero_thread_engage {{ d_mm = 6.0, engagement_mm = 6.0, protrusion_pitches = 1.0, substrate = "aluminum" }}
  a11 = aero_insert_edge {{ d_head_mm = 12.0, e_mm = 18.0 }}
  a12 = aero_insert_depth {{ core_depth_mm = 12.0, insert_len_mm = 11.5 }}
  a13 = aero_galvanic_contact {{ cfrp_al_contact = true, has_gfrp_ply = false, has_faying_sealant = true }}
  a14 = aero_hybrid_fastener {{ pierces_cfrp_al = true, wet_install = false, insulating_sleeve = false, material = "Al" }}
}}"#
    );
    assert_pack(
        "aerospace",
        "std/aerospace.arql",
        &good,
        &bad,
        &[
            "aero_metal_edge_distance",
            "aero_bearing_reduced_edge",
            "aero_cfrp_edge_distance",
            "aero_rivet_pitch",
            "aero_staggered_rivet_gauge",
            "aero_cfrp_spacing_width",
            "aero_rivet_3t_rule",
            "aero_countersink_sheet_thickness",
            "aero_positive_locking",
            "aero_thread_engagement_protrusion",
            "aero_potted_insert_edge",
            "aero_potted_insert_clearance",
            "aero_galvanic_cfrp_al",
            "aero_wet_install_hybrid",
        ],
    );
}
