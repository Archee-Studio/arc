use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part tool_overhang_rigid { in d_tool_mm: number
  in l_overhang_mm: number }
part tool_overhang_chatter { in d_tool_mm: number
  in l_overhang_mm: number
  in shank: text }
part damped_tool_adapter { in d_tool_mm: number
  in l_overhang_mm: number
  in operation: text
  in body_material: text
  in use_damped_body: flag }
part overhang_hem_cut { in d_tool_mm: number
  in l_overhang_mm: number
  in a_e_mm: number }
part milled_pocket_corner { in r_cutter_mm: number
  in r_pocket_mm: number }
part milled_pocket_depth { in d_tool_mm: number
  in h_pocket_mm: number }
part milled_pocket_corner_depth { in r_corner_mm: number
  in h_pocket_mm: number }
part deep_hole_drill { in d_hole_mm: number
  in l_hole_mm: number
  in drill_type: text }
part peck_drill_cycle { in d_hole_mm: number
  in l_hole_mm: number
  in has_tsc: flag
  in pilot_depth_d: number
  in first_peck_d: number
  in min_peck_d: number }
part milled_thin_wall { in material_class: text
  in t_wall_mm: number }
part milled_thin_wall_aspect { in t_wall_mm: number
  in h_wall_mm: number }
part tool_shank_holder { in holder: text
  in shank_form: text }
part workholding_fixture { in primary_locators: number
  in secondary_locators: number
  in tertiary_locator: number
  in clamp_over_support: flag }
"#;

#[test]
fn tooling_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  t1 = tool_overhang_rigid {{ d_tool_mm = 10, l_overhang_mm = 30 }}
  t2 = tool_overhang_chatter {{ d_tool_mm = 10, l_overhang_mm = 40, shank = "steel_or_hss" }}
  t3 = damped_tool_adapter {{ d_tool_mm = 20, l_overhang_mm = 160, operation = "boring", body_material = "steel", use_damped_body = true }}
  t4 = overhang_hem_cut {{ d_tool_mm = 10, l_overhang_mm = 45, a_e_mm = 1.0 }}
  t5 = milled_pocket_corner {{ r_cutter_mm = 5.0, r_pocket_mm = 6.0 }}
  t6 = milled_pocket_depth {{ d_tool_mm = 10, h_pocket_mm = 28 }}
  t7 = milled_pocket_corner_depth {{ r_corner_mm = 6.0, h_pocket_mm = 18 }}
  t8 = deep_hole_drill {{ d_hole_mm = 8, l_hole_mm = 64, drill_type = "parabolic_or_tsc" }}
  t9 = peck_drill_cycle {{ d_hole_mm = 8, l_hole_mm = 48, has_tsc = false, pilot_depth_d = 1.8, first_peck_d = 1.0, min_peck_d = 0.5 }}
  t10 = milled_thin_wall {{ material_class = "metal", t_wall_mm = 1.0 }}
  t11 = milled_thin_wall_aspect {{ t_wall_mm = 1.5, h_wall_mm = 12 }}
  t12 = tool_shank_holder {{ holder = "weldon", shank_form = "DIN_1835_B" }}
  t13 = workholding_fixture {{ primary_locators = 3, secondary_locators = 2, tertiary_locator = 1, clamp_over_support = true }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  t1 = tool_overhang_rigid {{ d_tool_mm = 10, l_overhang_mm = 35 }}
  t2 = tool_overhang_chatter {{ d_tool_mm = 10, l_overhang_mm = 45, shank = "steel_or_hss" }}
  t3 = damped_tool_adapter {{ d_tool_mm = 20, l_overhang_mm = 160, operation = "boring", body_material = "steel", use_damped_body = false }}
  t4 = overhang_hem_cut {{ d_tool_mm = 10, l_overhang_mm = 45, a_e_mm = 2.5 }}
  t5 = milled_pocket_corner {{ r_cutter_mm = 5.0, r_pocket_mm = 5.0 }}
  t6 = milled_pocket_depth {{ d_tool_mm = 10, h_pocket_mm = 36 }}
  t7 = milled_pocket_corner_depth {{ r_corner_mm = 5.0, h_pocket_mm = 20 }}
  t8 = deep_hole_drill {{ d_hole_mm = 8, l_hole_mm = 96, drill_type = "parabolic_or_tsc" }}
  t9 = peck_drill_cycle {{ d_hole_mm = 8, l_hole_mm = 48, has_tsc = false, pilot_depth_d = 1.0, first_peck_d = 1.5, min_peck_d = 0.3 }}
  t10 = milled_thin_wall {{ material_class = "metal", t_wall_mm = 0.6 }}
  t11 = milled_thin_wall_aspect {{ t_wall_mm = 1.0, h_wall_mm = 12 }}
  t12 = tool_shank_holder {{ holder = "weldon", shank_form = "DIN_1835_E" }}
  t13 = workholding_fixture {{ primary_locators = 3, secondary_locators = 1, tertiary_locator = 1, clamp_over_support = false }}
}}"#
    );
    assert_pack(
        "tooling",
        "std/tooling.arql",
        &good,
        &bad,
        &[
            "endmill_overhang_rigid",
            "endmill_overhang_chatter",
            "damped_bar_overhang",
            "overhang_radial_engagement",
            "pocket_corner_radius_oversize",
            "pocket_depth_to_diameter",
            "pocket_depth_to_corner_radius",
            "deep_hole_drilling_regime",
            "deep_hole_peck_schedule",
            "milled_thin_wall_thickness",
            "milled_thin_wall_aspect",
            "endmill_shank_holder_fit",
            "fixture_321_locating",
        ],
    );
}

#[test]
fn tooling_pack_alternate_branches() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  c1 = tool_overhang_chatter {{ d_tool_mm = 10, l_overhang_mm = 48, shank = "solid_carbide" }}
  c2 = damped_tool_adapter {{ d_tool_mm = 20, l_overhang_mm = 260, operation = "deep_milling", body_material = "carbide", use_damped_body = true }}
  c3 = deep_hole_drill {{ d_hole_mm = 6, l_hole_mm = 600, drill_type = "gundrill" }}
  c4 = peck_drill_cycle {{ d_hole_mm = 6, l_hole_mm = 48, has_tsc = true, pilot_depth_d = 0, first_peck_d = 0, min_peck_d = 0 }}
  c5 = milled_thin_wall {{ material_class = "plastic", t_wall_mm = 1.6 }}
  c6 = tool_shank_holder {{ holder = "whistle_notch", shank_form = "DIN_1835_E" }}
  c7 = tool_shank_holder {{ holder = "shrink_fit_or_collet", shank_form = "DIN_1835_A" }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("tooling_alt", &body, "std/tooling.arql");
    assert!(failed.is_empty(), "tooling_alt failed: {failed:?}");
    assert_eq!(
        passed,
        vec![
            "damped_bar_overhang",
            "deep_hole_drilling_regime",
            "deep_hole_peck_schedule",
            "endmill_overhang_chatter",
            "endmill_shank_holder_fit",
            "milled_thin_wall_thickness",
        ]
    );
}
