use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part keyway_fillet { in d_shaft_mm: number
  in r2_mm: number }
part keyway_fatigue_fillet { in cyclic_torque: flag
  in r2_mm: number
  in r2_max_mm: number
  in key_chamfer_clears: flag }
part keyway_runout_kt { in kind: text
  in kt_bending: number }
part keyway_shoulder_gap { in axial_gap_mm: number
  in r_fillet_mm: number }
part hob_clearance { in r_hob_mm: number
  in h_tooth_mm: number
  in b_face_mm: number
  in beta_deg: number
  in helical: flag
  in c_safety_mm: number
  in l_avail_mm: number }
part shaper_relief { in module_mm: number
  in d_root_mm: number
  in s_overrun_mm: number
  in w_groove_mm: number
  in d_groove_mm: number }
part spline_dedendum { in pressure_angle_deg: number
  in process: text
  in dedendum_factor: number
  in blind_shoulder: flag
  in has_runout_groove: flag }
part casting_rma { in l_max_mm: number
  in rmag: text
  in rma_mm: number }
part casting_pad { in large_green_sand: flag
  in pad_above_cast_mm: number
  in cleanup_depth_mm: number
  in h_cast_mm: number
  in h_finished_mm: number
  in rma_mm: number }
part casting_cope_pad { in cope_upward: flag
  in rma_cope_mm: number
  in rma_drag_mm: number }
part snap_ring_groove { in s_ring_mm: number
  in r_groove_corner_mm: number
  in deburred: flag }
part snap_ring_chamfer { in g_mate_chamfer_mm: number
  in g_max_unsupported_mm: number
  in has_din988_shim: flag }
part edge_callout { in edge_sign: text
  in has_numeric_limit: flag
  in burr_allowed: flag
  in limit_mm: number }
part leadin_chamfer { in chamfer_deg: number
  in soft_or_seal_or_heavy_fit: flag
  in steel_press_fit: flag
  in uses_c_prefix: flag }
"#;

#[test]
fn relief_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  r1 = keyway_fillet {{ d_shaft_mm = 40, r2_mm = 0.5 }}
  r2 = keyway_fatigue_fillet {{ cyclic_torque = true, r2_mm = 0.55, r2_max_mm = 0.6, key_chamfer_clears = true }}
  r3 = keyway_runout_kt {{ kind = "sled_runner", kt_bending = 1.65 }}
  r4 = keyway_shoulder_gap {{ axial_gap_mm = 4.0, r_fillet_mm = 2.0 }}
  r5 = hob_clearance {{ r_hob_mm = 40, h_tooth_mm = 6.75, b_face_mm = 20, beta_deg = 0, helical = false, c_safety_mm = 3.0, l_avail_mm = 28 }}
  r6 = shaper_relief {{ module_mm = 3.0, d_root_mm = 52.5, s_overrun_mm = 2.5, w_groove_mm = 4.0, d_groove_mm = 50.5 }}
  r7 = spline_dedendum {{ pressure_angle_deg = 30, process = "shaping", dedendum_factor = 0.65, blind_shoulder = true, has_runout_groove = true }}
  r8 = casting_rma {{ l_max_mm = 200, rmag = "G", rma_mm = 1.5 }}
  r9 = casting_pad {{ large_green_sand = false, pad_above_cast_mm = 2.5, cleanup_depth_mm = 2.0, h_cast_mm = 22.0, h_finished_mm = 20.0, rma_mm = 1.5 }}
  r10 = casting_cope_pad {{ cope_upward = true, rma_cope_mm = 2.2, rma_drag_mm = 1.5 }}
  r11 = snap_ring_groove {{ s_ring_mm = 1.75, r_groove_corner_mm = 0.15, deburred = true }}
  r12 = snap_ring_chamfer {{ g_mate_chamfer_mm = 1.2, g_max_unsupported_mm = 0.8, has_din988_shim = true }}
  r13 = edge_callout {{ edge_sign = "-", has_numeric_limit = true, burr_allowed = false, limit_mm = -0.2 }}
  r14 = leadin_chamfer {{ chamfer_deg = 15, soft_or_seal_or_heavy_fit = true, steel_press_fit = true, uses_c_prefix = false }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  r1 = keyway_fillet {{ d_shaft_mm = 40, r2_mm = 0.2 }}
  r2 = keyway_fatigue_fillet {{ cyclic_torque = true, r2_mm = 0.4, r2_max_mm = 0.6, key_chamfer_clears = false }}
  r3 = keyway_runout_kt {{ kind = "sled_runner", kt_bending = 2.4 }}
  r4 = keyway_shoulder_gap {{ axial_gap_mm = 2.0, r_fillet_mm = 2.0 }}
  r5 = hob_clearance {{ r_hob_mm = 40, h_tooth_mm = 6.75, b_face_mm = 20, beta_deg = 0, helical = false, c_safety_mm = 1.0, l_avail_mm = 15 }}
  r6 = shaper_relief {{ module_mm = 3.0, d_root_mm = 52.5, s_overrun_mm = 0.5, w_groove_mm = 2.0, d_groove_mm = 52.0 }}
  r7 = spline_dedendum {{ pressure_angle_deg = 30, process = "shaping", dedendum_factor = 0.55, blind_shoulder = true, has_runout_groove = false }}
  r8 = casting_rma {{ l_max_mm = 200, rmag = "G", rma_mm = 0.8 }}
  r9 = casting_pad {{ large_green_sand = true, pad_above_cast_mm = 2.0, cleanup_depth_mm = 1.0, h_cast_mm = 20.5, h_finished_mm = 20.0, rma_mm = 1.5 }}
  r10 = casting_cope_pad {{ cope_upward = true, rma_cope_mm = 1.7, rma_drag_mm = 1.5 }}
  r11 = snap_ring_groove {{ s_ring_mm = 1.75, r_groove_corner_mm = 0.3, deburred = false }}
  r12 = snap_ring_chamfer {{ g_mate_chamfer_mm = 1.2, g_max_unsupported_mm = 0.8, has_din988_shim = false }}
  r13 = edge_callout {{ edge_sign = "-", has_numeric_limit = true, burr_allowed = true, limit_mm = 0.1 }}
  r14 = leadin_chamfer {{ chamfer_deg = 45, soft_or_seal_or_heavy_fit = true, steel_press_fit = true, uses_c_prefix = false }}
}}"#
    );
    assert_pack(
        "relief",
        "std/relief.arql",
        &good,
        &bad,
        &[
            "din6885_keyway_fillet",
            "keyway_fatigue_fillet_target",
            "keyway_sled_runner_kt",
            "keyway_shoulder_spacing",
            "gear_hob_runout_clearance",
            "gear_shaping_relief_groove",
            "din5480_spline_clearance",
            "iso8062_casting_rma",
            "casting_raised_pad_height",
            "casting_cope_drag_allowance",
            "snap_ring_groove_corner",
            "snap_ring_backing_shim",
            "iso13715_edge_callout",
            "leadin_chamfer_and_c_notation",
        ],
    );
}
