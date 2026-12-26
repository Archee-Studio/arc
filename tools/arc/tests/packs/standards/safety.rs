use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part guard_opening { in opening_e_mm: number
  in shape: text
  in slot_len_mm: number
  in hazard_dist_mm: number }
part moving_gap { in crushing_hazard: flag
  in body_part: text
  in min_gap_mm: number }
part fixed_guard { in removable_for_service: flag
  in requires_tool: flag
  in captive_fasteners: flag }
part touchable_surface { in material_group: text
  in unprotected_touch: flag
  in contact_s: number
  in temp_c: number
  in child_accessible: flag
  in assumed_contact_s: number }
part guard { in requires_tool: flag
  in has_interlock: flag
  in protects_hazard: flag
  in has_hazard_id: flag
  in protects_ejection: flag }
"#;

#[test]
fn safety_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  g1 = guard_opening {{ opening_e_mm = 6, shape = "slot", slot_len_mm = 40, hazard_dist_mm = 15 }}
  g2 = guard_opening {{ opening_e_mm = 25, shape = "slot", slot_len_mm = 50, hazard_dist_mm = 250 }}
  mg = moving_gap {{ crushing_hazard = true, body_part = "finger", min_gap_mm = 28 }}
  fg = fixed_guard {{ removable_for_service = true, requires_tool = true, captive_fasteners = true }}
  t1 = touchable_surface {{ material_group = "bare_metal", unprotected_touch = true, contact_s = 1, temp_c = 60, child_accessible = true, assumed_contact_s = 4 }}
  t2 = touchable_surface {{ material_group = "plastic", unprotected_touch = true, contact_s = 4, temp_c = 70, child_accessible = false, assumed_contact_s = 4 }}
  gd = guard {{ requires_tool = false, has_interlock = true, protects_hazard = true, has_hazard_id = true, protects_ejection = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  g1 = guard_opening {{ opening_e_mm = 6, shape = "slot", slot_len_mm = 40, hazard_dist_mm = 5 }}
  g2 = guard_opening {{ opening_e_mm = 50, shape = "square", slot_len_mm = 50, hazard_dist_mm = 400 }}
  mg = moving_gap {{ crushing_hazard = true, body_part = "finger", min_gap_mm = 18 }}
  fg = fixed_guard {{ removable_for_service = true, requires_tool = false, captive_fasteners = false }}
  t1 = touchable_surface {{ material_group = "bare_metal", unprotected_touch = true, contact_s = 2, temp_c = 70, child_accessible = true, assumed_contact_s = 1 }}
  t2 = touchable_surface {{ material_group = "plastic", unprotected_touch = true, contact_s = 4, temp_c = 85, child_accessible = false, assumed_contact_s = 4 }}
  gd = guard {{ requires_tool = false, has_interlock = false, protects_hazard = true, has_hazard_id = false, protects_ejection = false }}
}}"#
    );
    assert_pack(
        "safety",
        "std/safety.arql",
        &good,
        &bad,
        &[
            "iso13857_small_opening_sr",
            "iso13857_arm_opening_sr",
            "iso13854_crushing_gap_min",
            "iso14120_captive_guard_fasteners",
            "iso13732_bare_metal_burn",
            "iso13732_nonmetal_burn",
            "iso13732_child_touch_4s",
            "iso14120_movable_interlock",
            "iso12100_guard_risk_trace",
        ],
    );
}
