use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part rotor_balance { in mass_kg: number
  in n_rpm: number
  in g_grade: number
  in e_per_mm: number
  in u_per_g_mm: number
  in rotor_class: text }
part machine_vibration { in machine_group: number
  in support: text
  in power_kw: number
  in zone: text
  in v_rms_mm_s: number }
part machine_foundation { in f_op_hz: number
  in f_n1_support_hz: number
  in support_class: text }
part rotor_critical_speed { in omega_cr1: number
  in amplification_factor: number
  in api610_pump: flag
  in omega_op: number }
part gearbox_thermal { in lubricant: text
  in t_sump_c: number }
part bearing_thermal { in t_bearing_ring_c: number
  in t_housing_c: number
  in mineral_lube: flag }
part hot_surface { in material: text
  in contact_s: number
  in t_surface_c: number }
"#;

#[test]
fn balance_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  r1 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 16.0, e_per_mm = 0.04, u_per_g_mm = 400, rotor_class = "drive_shaft" }}
  r2 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 6.3, e_per_mm = 0.015, u_per_g_mm = 150, rotor_class = "fan" }}
  r3 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 2.5, e_per_mm = 0.007, u_per_g_mm = 70, rotor_class = "gas_turbine" }}
  r4 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 1.0, e_per_mm = 0.002, u_per_g_mm = 20, rotor_class = "grinding_machine_drive" }}
  v1 = machine_vibration {{ machine_group = 2, support = "rigid", power_kw = 75, zone = "A", v_rms_mm_s = 1.2 }}
  v2 = machine_vibration {{ machine_group = 2, support = "flexible", power_kw = 75, zone = "B", v_rms_mm_s = 3.2 }}
  v3 = machine_vibration {{ machine_group = 1, support = "rigid", power_kw = 500, zone = "B", v_rms_mm_s = 3.8 }}
  fn1 = machine_foundation {{ f_op_hz = 50, f_n1_support_hz = 70, support_class = "rigid" }}
  cs = rotor_critical_speed {{ omega_cr1 = 100, amplification_factor = 4.0, api610_pump = false, omega_op = 65 }}
  gt = gearbox_thermal {{ lubricant = "mineral", t_sump_c = 82 }}
  bt = bearing_thermal {{ t_bearing_ring_c = 88, t_housing_c = 75, mineral_lube = true }}
  hs = hot_surface {{ material = "uncoated_metal", contact_s = 1.0, t_surface_c = 60 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  r1 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 25.0, e_per_mm = 0.2, u_per_g_mm = 2000, rotor_class = "drive_shaft" }}
  r2 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 10.0, e_per_mm = 0.2, u_per_g_mm = 2000, rotor_class = "fan" }}
  r3 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 6.3, e_per_mm = 0.2, u_per_g_mm = 2000, rotor_class = "gas_turbine" }}
  r4 = rotor_balance {{ mass_kg = 10, n_rpm = 3000, g_grade = 2.5, e_per_mm = 0.2, u_per_g_mm = 2000, rotor_class = "grinding_machine_drive" }}
  v1 = machine_vibration {{ machine_group = 2, support = "rigid", power_kw = 75, zone = "A", v_rms_mm_s = 2.0 }}
  v2 = machine_vibration {{ machine_group = 2, support = "flexible", power_kw = 75, zone = "B", v_rms_mm_s = 5.5 }}
  v3 = machine_vibration {{ machine_group = 1, support = "rigid", power_kw = 500, zone = "B", v_rms_mm_s = 6.0 }}
  fn1 = machine_foundation {{ f_op_hz = 50, f_n1_support_hz = 55, support_class = "rigid" }}
  cs = rotor_critical_speed {{ omega_cr1 = 100, amplification_factor = 4.0, api610_pump = false, omega_op = 90 }}
  gt = gearbox_thermal {{ lubricant = "mineral", t_sump_c = 105 }}
  bt = bearing_thermal {{ t_bearing_ring_c = 105, t_housing_c = 95, mineral_lube = true }}
  hs = hot_surface {{ material = "uncoated_metal", contact_s = 1.0, t_surface_c = 80 }}
}}"#
    );
    assert_pack(
        "balance",
        "std/balance.arql",
        &good,
        &bad,
        &[
            "balance_rigid_rotor_unbalance",
            "balance_grade_g16_driveshaft",
            "balance_grade_g63_industrial",
            "balance_grade_g25_turbine",
            "balance_grade_g10_grinder",
            "vibration_zone_group2_rigid",
            "vibration_zone_group2_flexible",
            "vibration_zone_group1",
            "support_foundation_class",
            "rotor_critical_speed_margin",
            "gearbox_bulk_oil_temp",
            "bearing_housing_temp_limits",
            "hot_surface_burn_threshold",
        ],
    );
}
