use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part oring_gland { in application: text
  in squeeze_pct: number
  in squeeze_mm: number
  in groove_area_mm2: number
  in fill_pct: number
  in piston_or_male_gland: flag
  in stretch_pct: number
  in pressure_psi: number
  in has_backup_ring: flag
  in extrusion_gap_in: number
  in max_gap_in: number
  in has_finish_spec: flag
  in face_ra_um: number
  in groove_ra_um: number
  in machined_groove: flag
  in wall_draft_deg: number
  in edge_break_r_mm: number }
part oring_mating_edge { in ring_slides_over: flag
  in chamfer_angle_deg: number
  in chamfer_ra_um: number }
"#;

#[test]
fn oring_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  g1 = oring_gland {{ application = "static_radial", squeeze_pct = 20, squeeze_mm = 0.5, groove_area_mm2 = 10, fill_pct = 75, piston_or_male_gland = true, stretch_pct = 2.5, pressure_psi = 1000, has_backup_ring = false, extrusion_gap_in = 0.005, max_gap_in = 0.01, has_finish_spec = false, face_ra_um = 0.4, groove_ra_um = 1.2, machined_groove = true, wall_draft_deg = 2, edge_break_r_mm = 0.13 }}
  g2 = oring_gland {{ application = "dynamic_reciprocating", squeeze_pct = 12, squeeze_mm = 0.4, groove_area_mm2 = 10, fill_pct = 74, piston_or_male_gland = false, stretch_pct = 0, pressure_psi = 0, has_backup_ring = false, extrusion_gap_in = 0, max_gap_in = 0.01, has_finish_spec = false, face_ra_um = 0.2, groove_ra_um = 1.0, machined_groove = false, wall_draft_deg = 0, edge_break_r_mm = 0.13 }}
  g3 = oring_gland {{ application = "static_liquid", squeeze_pct = 0, squeeze_mm = 0, groove_area_mm2 = 0, fill_pct = 0, piston_or_male_gland = false, stretch_pct = 0, pressure_psi = 0, has_backup_ring = false, extrusion_gap_in = 0, max_gap_in = 0, has_finish_spec = true, face_ra_um = 0.6, groove_ra_um = 1.2, machined_groove = false, wall_draft_deg = 0, edge_break_r_mm = 0 }}
  me = oring_mating_edge {{ ring_slides_over = true, chamfer_angle_deg = 15, chamfer_ra_um = 1.6 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  g1 = oring_gland {{ application = "static_radial", squeeze_pct = 8, squeeze_mm = 0.1, groove_area_mm2 = 10, fill_pct = 92, piston_or_male_gland = true, stretch_pct = 8, pressure_psi = 1500, has_backup_ring = false, extrusion_gap_in = 0.02, max_gap_in = 0.006, has_finish_spec = false, face_ra_um = 2.0, groove_ra_um = 3.2, machined_groove = true, wall_draft_deg = 12, edge_break_r_mm = 0.02 }}
  g2 = oring_gland {{ application = "dynamic_reciprocating", squeeze_pct = 25, squeeze_mm = 0.4, groove_area_mm2 = 0, fill_pct = 0, piston_or_male_gland = false, stretch_pct = 0, pressure_psi = 0, has_backup_ring = false, extrusion_gap_in = 0, max_gap_in = 0, has_finish_spec = false, face_ra_um = 0, groove_ra_um = 0, machined_groove = false, wall_draft_deg = 0, edge_break_r_mm = 0 }}
  g3 = oring_gland {{ application = "static_liquid", squeeze_pct = 0, squeeze_mm = 0, groove_area_mm2 = 0, fill_pct = 0, piston_or_male_gland = false, stretch_pct = 0, pressure_psi = 0, has_backup_ring = false, extrusion_gap_in = 0, max_gap_in = 0, has_finish_spec = true, face_ra_um = 2.0, groove_ra_um = 3.2, machined_groove = false, wall_draft_deg = 0, edge_break_r_mm = 0 }}
  me = oring_mating_edge {{ ring_slides_over = true, chamfer_angle_deg = 45, chamfer_ra_um = 6.3 }}
}}"#
    );
    assert_pack(
        "oring",
        "std/oring.arql",
        &good,
        &bad,
        &[
            "oring_static_squeeze",
            "oring_dynamic_squeeze",
            "oring_gland_fill_ratio",
            "oring_install_stretch_max",
            "oring_extrusion_gap_max",
            "oring_surface_ra_max",
            "oring_lead_in_chamfer",
            "oring_groove_corner_and_draft",
        ],
    );
}
