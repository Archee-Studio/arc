use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part steel_bolt { in property_class: text
  in d_mm: number
  in rm_mpa: number
  in sp_mpa: number
  in hrc: number }
part stainless_bolt { in steel_group: text
  in class_num: number
  in rmf_mpa: number
  in rpf_mpa: number }
part bolted_joint { in bolt_material: text
  in nut_material: text
  in has_anti_seize: flag
  in yield_utilization: number
  in bolt_class: text
  in mu: number
  in thread: text
  in torque_nm: number
  in states_friction_mu: flag
  in states_lubrication: flag
  in clamped_material: text
  in max_axial_force_n: number
  in bearing_area_mm2: number
  in has_washer: flag }
part shcs_fastener { in standard: text
  in thread: text
  in dk_mm: number
  in socket_s_mm: number }
part threaded_fastener { in product_grade: text
  in d_mm: number
  in length_mm: number
  in property_class_ge_88: flag
  in thread_tol: text }
"#;

#[test]
fn bolting_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  sb = steel_bolt {{ property_class = "8.8", d_mm = 12, rm_mpa = 800, sp_mpa = 580, hrc = 28 }}
  ss = stainless_bolt {{ steel_group = "A4", class_num = 70, rmf_mpa = 700, rpf_mpa = 450 }}
  js = bolted_joint {{ bolt_material = "A4-70", nut_material = "A4", has_anti_seize = true, yield_utilization = 0.65, bolt_class = "10.9", mu = 0.14, thread = "M12", torque_nm = 128, states_friction_mu = true, states_lubrication = true, clamped_material = "cast_aluminum", max_axial_force_n = 15000, bearing_area_mm2 = 100, has_washer = true }}
  sc = shcs_fastener {{ standard = "DIN 912", thread = "M10", dk_mm = 16.0, socket_s_mm = 8.0 }}
  tf = threaded_fastener {{ product_grade = "A", d_mm = 12, length_mm = 80, property_class_ge_88 = true, thread_tol = "6g" }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  sb = steel_bolt {{ property_class = "8.8", d_mm = 20, rm_mpa = 790, sp_mpa = 580, hrc = 40 }}
  ss = stainless_bolt {{ steel_group = "A4", class_num = 70, rmf_mpa = 600, rpf_mpa = 300 }}
  js = bolted_joint {{ bolt_material = "A4-70", nut_material = "A4", has_anti_seize = false, yield_utilization = 0.90, bolt_class = "10.9", mu = 0.14, thread = "M12", torque_nm = 150, states_friction_mu = false, states_lubrication = false, clamped_material = "cast_aluminum", max_axial_force_n = 25000, bearing_area_mm2 = 100, has_washer = false }}
  sc = shcs_fastener {{ standard = "DIN 912", thread = "M10", dk_mm = 18.0, socket_s_mm = 6.0 }}
  tf = threaded_fastener {{ product_grade = "A", d_mm = 20, length_mm = 180, property_class_ge_88 = true, thread_tol = "8g" }}
}}"#
    );
    assert_pack(
        "bolting",
        "std/bolting.arql",
        &good,
        &bad,
        &[
            "iso898_property_class_table",
            "iso898_class_88_size_split",
            "iso898_hardness_elongation",
            "iso3506_stainless_strength",
            "stainless_galling_lubricant_guard",
            "vdi2230_tightening_torque",
            "torque_requires_friction_spec",
            "vdi2230_bearing_pressure_pg",
            "soft_flange_washer_guard",
            "din912_head_socket_dims",
            "iso4759_product_grade_rule",
        ],
    );
}
