use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part fastener_joint { in load_bearing: flag
  in profile: text
  in fitting_factor: number
  in preloaded: flag
  in preload_min: number
  in sep_factor: number
  in joint_stiffness_phi: number
  in applied_tension: number }
part threaded_fastener { in profile: text
  in safety_critical: flag
  in has_locking_feature: flag
  in engagement_len: number
  in min_engagement_len: number }
part structural_member { in material_class: text
  in unmanned: flag
  in human_rated: flag
  in fos_yield: number
  in fos_ult: number }
part metal_contact { in material_a: text
  in material_b: text
  in electrically_isolated: flag
  in env: text
  in anodic_a: number
  in anodic_b: number
  in sealed: flag
  in anode_area: number
  in cathode_area: number }
part compliance_citation { in standard: text
  in cites_edition_d_or_f14072: flag }
part rotating_shaft { in cyclic_load: flag
  in se_design: number
  in ka: number
  in kb: number
  in kc: number
  in kd: number
  in ke: number
  in se_prime: number }
part shaft_step { in rotating: flag
  in torque: number
  in fatigue_sf: number
  in target_sf: number }
"#;

#[test]
fn corrosion_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  fj = fastener_joint {{ load_bearing = true, profile = "aerospace", fitting_factor = 1.2, preloaded = true, preload_min = 5000, sep_factor = 1.2, joint_stiffness_phi = 0.25, applied_tension = 3000 }}
  tf = threaded_fastener {{ profile = "aerospace", safety_critical = true, has_locking_feature = true, engagement_len = 16, min_engagement_len = 12 }}
  sm = structural_member {{ material_class = "metal", unmanned = true, human_rated = false, fos_yield = 1.15, fos_ult = 1.3 }}
  mc = metal_contact {{ material_a = "al6061", material_b = "ss304", electrically_isolated = false, env = "controlled", anodic_a = 0.9, anodic_b = 0.5, sealed = false, anode_area = 200, cathode_area = 100 }}
  cc = compliance_citation {{ standard = "MIL-STD-889", cites_edition_d_or_f14072 = true }}
  rs = rotating_shaft {{ cyclic_load = true, se_design = 150, ka = 0.9, kb = 0.85, kc = 1.0, kd = 1.0, ke = 0.897, se_prime = 250 }}
  ss = shaft_step {{ rotating = true, torque = 50, fatigue_sf = 1.8, target_sf = 1.5 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  fj = fastener_joint {{ load_bearing = true, profile = "aerospace", fitting_factor = 1.0, preloaded = true, preload_min = 2000, sep_factor = 1.2, joint_stiffness_phi = 0.25, applied_tension = 3000 }}
  tf = threaded_fastener {{ profile = "aerospace", safety_critical = true, has_locking_feature = false, engagement_len = 8, min_engagement_len = 12 }}
  sm = structural_member {{ material_class = "metal", unmanned = false, human_rated = true, fos_yield = 1.1, fos_ult = 1.2 }}
  mc = metal_contact {{ material_a = "al6061", material_b = "ss304", electrically_isolated = false, env = "harsh", anodic_a = 0.9, anodic_b = 0.5, sealed = false, anode_area = 20, cathode_area = 500 }}
  cc = compliance_citation {{ standard = "MIL-STD-889", cites_edition_d_or_f14072 = false }}
  rs = rotating_shaft {{ cyclic_load = true, se_design = 220, ka = 0.9, kb = 0.85, kc = 1.0, kd = 1.0, ke = 0.897, se_prime = 250 }}
  ss = shaft_step {{ rotating = true, torque = 50, fatigue_sf = 1.1, target_sf = 1.5 }}
}}"#
    );
    assert_pack(
        "corrosion",
        "std/corrosion.arql",
        &good,
        &bad,
        &[
            "nasa_fastener_fitting_factor",
            "nasa_joint_separation_margin",
            "nasa_locking_and_engagement",
            "nasa_metallic_fos",
            "galvanic_anodic_delta_max",
            "galvanic_area_ratio_warn",
            "mil889_provenance_check",
            "marin_endurance_derated",
            "asme_b106_shaft_fatigue",
        ],
    );
}
