use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part helical_spring { in wire_d: number
  in mean_d: number
  in kind: text
  in max_force: number
  in tau_corrected: number
  in tau_allow: number
  in guided: flag
  in free_len: number
  in min_working_len: number
  in solid_len: number
  in max_deflection: number
  in forcing_hz: number
  in surge_hz: number
  in end_type: text
  in total_coils: number
  in active_coils: number
  in is_cold_coiled: flag
  in standard_part: text }
part extension_spring { in hook_radius_r1: number
  in hook_sigma_a: number
  in hook_sigma_allow: number }
"#;

#[test]
fn spring_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  hs = helical_spring {{ wire_d = 2, mean_d = 16, kind = "compression", max_force = 100, tau_corrected = 400, tau_allow = 550, guided = false, free_len = 36, min_working_len = 22, solid_len = 16, max_deflection = 14, forcing_hz = 10, surge_hz = 150, end_type = "closed_and_ground", total_coils = 10, active_coils = 8, is_cold_coiled = true, standard_part = "EN-13906-1" }}
  es = extension_spring {{ hook_radius_r1 = 5, hook_sigma_a = 380, hook_sigma_allow = 450 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  hs = helical_spring {{ wire_d = 5, mean_d = 15, kind = "compression", max_force = 100, tau_corrected = 700, tau_allow = 550, guided = false, free_len = 60, min_working_len = 17, solid_len = 16, max_deflection = 20, forcing_hz = 10, surge_hz = 80, end_type = "closed_and_ground", total_coils = 9, active_coils = 8, is_cold_coiled = true, standard_part = "CUSTOM" }}
  es = extension_spring {{ hook_radius_r1 = 2, hook_sigma_a = 620, hook_sigma_allow = 450 }}
}}"#
    );
    assert_pack(
        "spring",
        "std/spring.arql",
        &good,
        &bad,
        &[
            "spring_index_range",
            "spring_wahl_stress_check",
            "spring_buckling_slenderness",
            "spring_clash_allowance",
            "spring_surge_separation",
            "spring_extension_hook_stress",
            "spring_closed_end_coils",
            "spring_en13906_part_check",
        ],
    );
}
