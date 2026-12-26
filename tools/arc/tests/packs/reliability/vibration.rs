use crate::judge::{assert_pack, verify_loaded};

const SCHEMA: &str = r#"
part isolator_static_deflection { in delta_st_mm: number
  in f_n_hz: number }
part isolator_transmissibility { in f_drive_hz: number
  in f_n_hz: number
  in zeta: number
  in transmissibility: number
  in isolation_pct: number }
part isolator_frequency_ratio { in f_drive_hz: number
  in f_n_hz: number }
part isolator_target_ratio { in f_drive_hz: number
  in f_n_hz: number
  in tier: text }
part elastomer_mount { in mode: text
  in strain_static: number }
part isolation_spec { in is_resilient_mount: flag
  in has_source_spectrum: flag
  in has_mass_and_cog: flag
  in has_static_dynamic_stiffness: flag
  in has_natural_freq_and_zeta: flag
  in has_env_conditions: flag }
part isolated_machine_clearance { in disp_dynamic_mm: number
  in sway_clearance_mm: number }
part flexible_pipe_bellows { in thermal_growth_mm: number
  in dynamic_sway_mm: number
  in bellows_rated_travel_mm: number }
part machine_vibration_g1 { in mounting: text
  in zone_limit: text
  in v_rms_mm_s: number }
part machine_vibration_g2 { in mounting: text
  in zone_limit: text
  in v_rms_mm_s: number }
part vibrating_bolt_joint { in d_mm: number
  in l_k_mm: number
  in has_positive_locking_device: flag }
part eu_workplace_noise { in l_ex_8h_dba: number
  in l_pc_peak_dbc: number
  in l_ex_8h_with_ppe_dba: number
  in l_pc_peak_with_ppe_dbc: number
  in ppe_available: flag
  in ppe_mandatory: flag }
part osha_workplace_noise { in twa_8h_dba: number
  in max_level_dba: number
  in has_hearing_conservation_program: flag
  in emission_test: text }
"#;

#[test]
fn vibration_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  v1 = isolator_static_deflection {{ delta_st_mm = 25, f_n_hz = 3.152 }}
  v2 = isolator_transmissibility {{ f_drive_hz = 30, f_n_hz = 10, zeta = 0.1, transmissibility = 0.14537, isolation_pct = 85.46 }}
  v3 = isolator_frequency_ratio {{ f_drive_hz = 30, f_n_hz = 10 }}
  v4 = isolator_target_ratio {{ f_drive_hz = 30, f_n_hz = 10, tier = "standard" }}
  v5 = elastomer_mount {{ mode = "compression", strain_static = 0.12 }}
  v6 = isolation_spec {{ is_resilient_mount = true, has_source_spectrum = true, has_mass_and_cog = true, has_static_dynamic_stiffness = true, has_natural_freq_and_zeta = true, has_env_conditions = true }}
  v7 = isolated_machine_clearance {{ disp_dynamic_mm = 3.0, sway_clearance_mm = 15.0 }}
  v8 = flexible_pipe_bellows {{ thermal_growth_mm = -8.0, dynamic_sway_mm = 6.0, bellows_rated_travel_mm = 25.0 }}
  v9 = machine_vibration_g1 {{ mounting = "rigid", zone_limit = "B", v_rms_mm_s = 3.8 }}
  v10 = machine_vibration_g2 {{ mounting = "rigid", zone_limit = "A", v_rms_mm_s = 1.2 }}
  v11 = vibrating_bolt_joint {{ d_mm = 12, l_k_mm = 24, has_positive_locking_device = true }}
  v12 = eu_workplace_noise {{ l_ex_8h_dba = 88, l_pc_peak_dbc = 132, l_ex_8h_with_ppe_dba = 82, l_pc_peak_with_ppe_dbc = 126, ppe_available = true, ppe_mandatory = true }}
  v13 = osha_workplace_noise {{ twa_8h_dba = 87, max_level_dba = 102, has_hearing_conservation_program = true, emission_test = "ISO_11201" }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  v1 = isolator_static_deflection {{ delta_st_mm = 25, f_n_hz = 5.0 }}
  v2 = isolator_transmissibility {{ f_drive_hz = 30, f_n_hz = 10, zeta = 0.1, transmissibility = 0.05, isolation_pct = 95.0 }}
  v3 = isolator_frequency_ratio {{ f_drive_hz = 12, f_n_hz = 10 }}
  v4 = isolator_target_ratio {{ f_drive_hz = 20, f_n_hz = 10, tier = "standard" }}
  v5 = elastomer_mount {{ mode = "compression", strain_static = 0.22 }}
  v6 = isolation_spec {{ is_resilient_mount = true, has_source_spectrum = true, has_mass_and_cog = false, has_static_dynamic_stiffness = true, has_natural_freq_and_zeta = true, has_env_conditions = true }}
  v7 = isolated_machine_clearance {{ disp_dynamic_mm = 5.0, sway_clearance_mm = 12.0 }}
  v8 = flexible_pipe_bellows {{ thermal_growth_mm = -8.0, dynamic_sway_mm = 6.0, bellows_rated_travel_mm = 12.0 }}
  v9 = machine_vibration_g1 {{ mounting = "rigid", zone_limit = "B", v_rms_mm_s = 5.0 }}
  v10 = machine_vibration_g2 {{ mounting = "rigid", zone_limit = "A", v_rms_mm_s = 2.0 }}
  v11 = vibrating_bolt_joint {{ d_mm = 12, l_k_mm = 24, has_positive_locking_device = false }}
  v12 = eu_workplace_noise {{ l_ex_8h_dba = 88, l_pc_peak_dbc = 132, l_ex_8h_with_ppe_dba = 88, l_pc_peak_with_ppe_dbc = 126, ppe_available = true, ppe_mandatory = false }}
  v13 = osha_workplace_noise {{ twa_8h_dba = 92, max_level_dba = 102, has_hearing_conservation_program = false, emission_test = "ISO_3744" }}
}}"#
    );
    assert_pack(
        "vibration",
        "std/vibration.arql",
        &good,
        &bad,
        &[
            "isolator_natural_frequency",
            "isolator_mount_transmissibility",
            "isolator_crossover_exclusion",
            "isolator_efficiency_target",
            "elastomeric_static_strain_cap",
            "iso2017_spec_completeness",
            "isolator_sway_clearance",
            "flexible_bellows_travel",
            "iso20816_group1_severity",
            "iso20816_group2_severity",
            "bolt_clamp_ratio_locking",
            "eu_noise_exposure_limit",
            "osha_noise_twa_limit",
        ],
    );
}

#[test]
fn vibration_pack_alternate_branches() {
    let body = format!(
        r#"{SCHEMA}
part cell {{
  t1 = isolator_target_ratio {{ f_drive_hz = 36, f_n_hz = 10, tier = "high_perf" }}
  e1 = elastomer_mount {{ mode = "shear", strain_static = 0.35 }}
  g1 = machine_vibration_g1 {{ mounting = "flexible", zone_limit = "C", v_rms_mm_s = 10.5 }}
  g2 = machine_vibration_g2 {{ mounting = "flexible", zone_limit = "B", v_rms_mm_s = 4.2 }}
  b1 = vibrating_bolt_joint {{ d_mm = 10, l_k_mm = 40, has_positive_locking_device = false }}
  n1 = eu_workplace_noise {{ l_ex_8h_dba = 76, l_pc_peak_dbc = 128, l_ex_8h_with_ppe_dba = 76, l_pc_peak_with_ppe_dbc = 128, ppe_available = false, ppe_mandatory = false }}
  o1 = osha_workplace_noise {{ twa_8h_dba = 82, max_level_dba = 100, has_hearing_conservation_program = false, emission_test = "ISO_11201" }}
}}"#
    );
    let (passed, failed, _) = verify_loaded("vibration_alt", &body, "std/vibration.arql");
    assert!(failed.is_empty(), "vibration_alt failed: {failed:?}");
    assert_eq!(
        passed,
        vec![
            "bolt_clamp_ratio_locking",
            "elastomeric_static_strain_cap",
            "eu_noise_exposure_limit",
            "iso20816_group1_severity",
            "iso20816_group2_severity",
            "isolator_efficiency_target",
            "osha_noise_twa_limit",
        ]
    );
}
