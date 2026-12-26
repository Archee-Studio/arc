use crate::judge::assert_pack;

const SCHEMA: &str = r#"
part hydraulic_cylinder { in d_rod_mm: number
  in l_extended_mm: number
  in mount_type: text
  in l_k_mm: number
  in e_mpa: number
  in nu_safety: number
  in f_push_n: number
  in lambda_g: number
  in buckling_method: text }
part hydraulic_manifold { in material: text
  in p_max_bar: number
  in t_ligament_mm: number
  in d_bore_mm: number
  in sigma_allow_mpa: number
  in t_wall_mm: number }
part hydraulic_line { in d_mm: number
  in q_lmin: number
  in line_role: text }
part iso4401_valve { in size: text
  in port_dia_mm: number
  in q_lmin: number
  in p_bar: number }
part iso15552_cylinder { in bore_mm: number
  in port_thread: text
  in rod_thread: text }
part hydraulic_tube { in od_mm: number
  in clr_mm: number
  in l_straight_mm: number
  in material: text
  in hardness_hrb: number }
part hydraulic_reservoir { in application: text
  in q_lmin: number
  in volume_l: number }
part hydraulic_hose { in p_work_bar: number
  in p_burst_bar: number }
"#;

const RULES: [&str; 13] = [
    "hydraulic_cylinder_euler_buckling",
    "hydraulic_cylinder_effective_length",
    "hydraulic_rod_slenderness_regime",
    "manifold_material_pressure_cap",
    "manifold_min_ligament_thickness",
    "manifold_lame_wall_thickness",
    "hydraulic_line_velocity",
    "iso4401_valve_interface",
    "iso15552_pneumatic_cylinder",
    "hydraulic_tube_min_bend_radius",
    "hydraulic_tube_straight_and_hardness",
    "hydraulic_reservoir_volume",
    "hydraulic_hose_burst_factor",
];

#[test]
fn fluid_pack_good_and_bad() {
    let good = format!(
        r#"{SCHEMA}
part cell {{
  hc = hydraulic_cylinder {{ d_rod_mm = 40, l_extended_mm = 1000, mount_type = "pinned_pinned", l_k_mm = 1000, e_mpa = 210000, nu_safety = 3.5, f_push_n = 70000, lambda_g = 90, buckling_method = "euler" }}
  hm = hydraulic_manifold {{ material = "Al_6061_T6", p_max_bar = 200, t_ligament_mm = 4.0, d_bore_mm = 20, sigma_allow_mpa = 100, t_wall_mm = 3.0 }}
  hl = hydraulic_line {{ d_mm = 20, q_lmin = 20, line_role = "suction" }}
  v = iso4401_valve {{ size = "CETOP_03", port_dia_mm = 7.0, q_lmin = 60, p_bar = 250 }}
  pc = iso15552_cylinder {{ bore_mm = 63, port_thread = "G3/8", rod_thread = "M16x1.5" }}
  t = hydraulic_tube {{ od_mm = 16, clr_mm = 50, l_straight_mm = 36, material = "CS", hardness_hrb = 68 }}
  res = hydraulic_reservoir {{ application = "industrial", q_lmin = 40, volume_l = 160 }}
  hose = hydraulic_hose {{ p_work_bar = 210, p_burst_bar = 880 }}
}}"#
    );
    let bad = format!(
        r#"{SCHEMA}
part cell {{
  hc = hydraulic_cylinder {{ d_rod_mm = 40, l_extended_mm = 1000, mount_type = "pinned_pinned", l_k_mm = 800, e_mpa = 210000, nu_safety = 2.5, f_push_n = 200000, lambda_g = 90, buckling_method = "euler" }}
  hm = hydraulic_manifold {{ material = "Al_6061_T6", p_max_bar = 350, t_ligament_mm = 4.0, d_bore_mm = 20, sigma_allow_mpa = 100, t_wall_mm = 3.0 }}
  hl = hydraulic_line {{ d_mm = 16, q_lmin = 20, line_role = "suction" }}
  v = iso4401_valve {{ size = "CETOP_03", port_dia_mm = 10.0, q_lmin = 120, p_bar = 400 }}
  pc = iso15552_cylinder {{ bore_mm = 63, port_thread = "G1/4", rod_thread = "M20x1.5" }}
  t = hydraulic_tube {{ od_mm = 16, clr_mm = 32, l_straight_mm = 20, material = "CS", hardness_hrb = 80 }}
  res = hydraulic_reservoir {{ application = "industrial", q_lmin = 40, volume_l = 80 }}
  hose = hydraulic_hose {{ p_work_bar = 210, p_burst_bar = 700 }}
}}"#
    );
    assert_pack("fluid", "std/fluid.arql", &good, &bad, &RULES);
}
