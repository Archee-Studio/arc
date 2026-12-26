use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part shaft_abutment { in d_a_max_mm: number
  in d_inner_ring_od_mm: number
  in r_fillet_mm: number
  in r_smin_mm: number }
part housing_abutment { in d_a_min_mm: number
  in d_outer_ring_bore_mm: number
  in r_fillet_mm: number
  in r_smin_mm: number }
part extractor_slots { in shoulder_overlaps_ring: flag
  in n_slots: number
  in spacing_deg: number }
part flange_jacking_holes { in press_or_gasket_flange: flag
  in n_holes: number
  in symmetric_pattern: flag
  in matches_service_bolt: flag }
part oil_injection_provision { in interference_fit: flag
  in d_seat_mm: number
  in has_oil_duct_and_groove: flag }
part oil_injection_groove { in d_seat_mm: number
  in b_a_mm: number
  in h_a_mm: number
  in r_a_mm: number }
part oil_supply_duct { in d_duct_mm: number
  in very_large_shaft: flag
  in axial_offset_mm: number
  in seat_width_mm: number }
part oil_injection_port { in port_thread: text
  in na_max_mm: number
  in gb_min_mm: number
  in gc_mm: number
  in pressure_mpa: number }
part oil_seat_finish { in ra_um: number
  in edges_deburred_rounded: flag }
part blind_dowel_vent { in is_blind: flag
  in has_air_flat: flag
  in d_vent_hole_mm: number
  in d_pin_mm: number }
part din7979_dowel { in pin_tol: text
  in hole_tol: text
  in has_internal_thread: flag
  in hardness_hrc: number }
part blind_press_vent { in blind_press_fit: flag
  in bottoms_on_shoulder: flag
  in has_vent_or_bleed: flag }
part housing_jacking_screws { in n_screws: number
  in diagonally_opposite: flag
  in standard: text
  in has_hardened_pad: flag
  in boss_thickness_mm: number
  in d_screw_mm: number }
part flange_dowel_layout { in dowel_span_mm: number
  in l_flange_mm: number
  in diagonal_asymmetric: flag
  in edge_dist_mm: number
  in d_pin_mm: number }
"#;

#[test]
fn dismount_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  d1 = shaft_abutment {{ d_a_max_mm = 42, d_inner_ring_od_mm = 45, r_fillet_mm = 0.8, r_smin_mm = 1.0 }}
  d2 = housing_abutment {{ d_a_min_mm = 78, d_outer_ring_bore_mm = 75, r_fillet_mm = 0.8, r_smin_mm = 1.0 }}
  d3 = extractor_slots {{ shoulder_overlaps_ring = true, n_slots = 3, spacing_deg = 120 }}
  d4 = flange_jacking_holes {{ press_or_gasket_flange = true, n_holes = 2, symmetric_pattern = true, matches_service_bolt = true }}
  d5 = oil_injection_provision {{ interference_fit = true, d_seat_mm = 110, has_oil_duct_and_groove = true }}
  d6 = oil_injection_groove {{ d_seat_mm = 150, b_a_mm = 4.0, h_a_mm = 0.8, r_a_mm = 3.0 }}
  d7 = oil_supply_duct {{ d_duct_mm = 3.0, very_large_shaft = false, axial_offset_mm = 20, seat_width_mm = 60 }}
  d8 = oil_injection_port {{ port_thread = "G1/4", na_max_mm = 14, gb_min_mm = 12, gc_mm = 3.0, pressure_mpa = 320 }}
  d9 = oil_seat_finish {{ ra_um = 0.8, edges_deburred_rounded = true }}
  d10 = blind_dowel_vent {{ is_blind = true, has_air_flat = false, d_vent_hole_mm = 3.0, d_pin_mm = 10 }}
  d11 = din7979_dowel {{ pin_tol = "m6", hole_tol = "H7", has_internal_thread = true, hardness_hrc = 60 }}
  d12 = blind_press_vent {{ blind_press_fit = true, bottoms_on_shoulder = true, has_vent_or_bleed = true }}
  d13 = housing_jacking_screws {{ n_screws = 2, diagonally_opposite = true, standard = "ISO 4017", has_hardened_pad = true, boss_thickness_mm = 12, d_screw_mm = 10 }}
  d14 = flange_dowel_layout {{ dowel_span_mm = 180, l_flange_mm = 300, diagonal_asymmetric = true, edge_dist_mm = 18, d_pin_mm = 10 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  d1 = shaft_abutment {{ d_a_max_mm = 48, d_inner_ring_od_mm = 45, r_fillet_mm = 1.5, r_smin_mm = 1.0 }}
  d2 = housing_abutment {{ d_a_min_mm = 70, d_outer_ring_bore_mm = 75, r_fillet_mm = 1.5, r_smin_mm = 1.0 }}
  d3 = extractor_slots {{ shoulder_overlaps_ring = true, n_slots = 3, spacing_deg = 90 }}
  d4 = flange_jacking_holes {{ press_or_gasket_flange = true, n_holes = 1, symmetric_pattern = false, matches_service_bolt = false }}
  d5 = oil_injection_provision {{ interference_fit = true, d_seat_mm = 110, has_oil_duct_and_groove = false }}
  d6 = oil_injection_groove {{ d_seat_mm = 150, b_a_mm = 3.0, h_a_mm = 0.5, r_a_mm = 2.0 }}
  d7 = oil_supply_duct {{ d_duct_mm = 5.0, very_large_shaft = false, axial_offset_mm = 30, seat_width_mm = 60 }}
  d8 = oil_injection_port {{ port_thread = "G1/4", na_max_mm = 18, gb_min_mm = 10, gc_mm = 2.0, pressure_mpa = 450 }}
  d9 = oil_seat_finish {{ ra_um = 3.2, edges_deburred_rounded = false }}
  d10 = blind_dowel_vent {{ is_blind = true, has_air_flat = false, d_vent_hole_mm = 1.0, d_pin_mm = 10 }}
  d11 = din7979_dowel {{ pin_tol = "h6", hole_tol = "H8", has_internal_thread = false, hardness_hrc = 50 }}
  d12 = blind_press_vent {{ blind_press_fit = true, bottoms_on_shoulder = true, has_vent_or_bleed = false }}
  d13 = housing_jacking_screws {{ n_screws = 1, diagonally_opposite = false, standard = "DIN 933", has_hardened_pad = false, boss_thickness_mm = 10, d_screw_mm = 10 }}
  d14 = flange_dowel_layout {{ dowel_span_mm = 100, l_flange_mm = 300, diagonal_asymmetric = false, edge_dist_mm = 10, d_pin_mm = 10 }}
}}"#
    );
    assert_pack(
        "dismount",
        "std/dismount.arql",
        &good,
        &bad,
        &[
            "shaft_shoulder_puller_access",
            "housing_shoulder_extractor_bore",
            "radial_puller_extractor_slots",
            "flange_jacking_pushoff_holes",
            "oil_injection_large_seat",
            "oil_injection_groove_dims",
            "oil_supply_duct_sizing",
            "oil_injection_port_thread",
            "oil_seat_surface_finish",
            "blind_dowel_venting",
            "din7979_extractable_dowel",
            "blind_press_fit_vent",
            "diagonal_jacking_screws",
            "flange_dowel_layout",
        ],
    );
}
