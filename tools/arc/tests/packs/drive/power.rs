mod chain;
mod fluid;
mod motor;
mod tribology;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const POWER_PACKS: [(&str, usize); 4] = [
    ("std/motor.arql", 14),
    ("std/chain.arql", 13),
    ("std/fluid.arql", 13),
    ("std/tribology.arql", 10),
];

#[test]
fn all_power_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut total = 0;
    for (pack, expected_count) in POWER_PACKS {
        let name = pack.strip_prefix("std/").unwrap();
        assert!(
            shared.rules.iter().any(|(known, _)| *known == name),
            "{pack} missing from share().rules"
        );
        let text = bundled(pack).unwrap_or_else(|| panic!("{pack} missing from bundled()"));
        assert!(text.len() <= 20_480, "{pack} too big: {} B", text.len());
        let src = arc_syntax::Source::new(pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        assert_eq!(
            file.rules.len(),
            expected_count,
            "{pack} rule count mismatch"
        );
        total += file.rules.len();
    }
    assert_eq!(total, 50);
}

#[test]
fn targeted_power_violations_fire() {
    let cases = [
        (
            "motor_frame_280_hole_k",
            "std/motor.arql",
            vec!["iec_im_b3_foot_pattern"],
            "part iec_b3_foot { in frame_h_mm: number\n in hole_pitch_a_mm: number\n in hole_pitch_b_mm: number\n in shoulder_c_mm: number\n in hole_dia_k_mm: number }\npart cell { f = iec_b3_foot { frame_h_mm = 280, hole_pitch_a_mm = 457, hole_pitch_b_mm = 368, shoulder_c_mm = 190, hole_dia_k_mm = 22 } }",
        ),
        (
            "chain_chordal_13_teeth",
            "std/chain.arql",
            vec!["roller_chain_chordal_variation"],
            "part roller_chain_spec { in pitch_mm: number\n in z1: number\n in z2: number\n in speed_class: text\n in slow_smooth: flag\n in delta_v_ratio: number }\npart cell { c = roller_chain_spec { pitch_mm = 12.7, z1 = 13, z2 = 52, speed_class = \"low\", slow_smooth = false, delta_v_ratio = 0.02906 } }",
        ),
        (
            "fluid_al_350bar_rejected",
            "std/fluid.arql",
            vec!["manifold_material_pressure_cap"],
            "part hydraulic_manifold { in material: text\n in p_max_bar: number\n in t_ligament_mm: number\n in d_bore_mm: number\n in sigma_allow_mpa: number\n in t_wall_mm: number }\npart cell { m = hydraulic_manifold { material = \"Al_6061_T6\", p_max_bar = 350, t_ligament_mm = 8.0, d_bore_mm = 16, sigma_allow_mpa = 120, t_wall_mm = 12.0 } }",
        ),
        (
            "tribology_high_speed_splash",
            "std/tribology.arql",
            vec!["splash_to_jet_transition"],
            "part gear_oil_spec { in d_mm: number\n in n_rpm: number\n in vi: number\n in iso_vg: number\n in lube_mode: text }\npart cell { g = gear_oil_spec { d_mm = 200, n_rpm = 1800, vi = 100, iso_vg = 68, lube_mode = \"splash\" } }",
        ),
    ];

    for (name, pack, expected_rules, body) in cases {
        let mut expected: Vec<String> = expected_rules.into_iter().map(str::to_owned).collect();
        expected.sort();
        let (passed, failed, _) = verify_loaded(name, body, pack);
        for rule in &expected {
            assert!(!passed.contains(rule), "{name}: unexpectedly passed {rule}");
        }
        assert_eq!(failed, expected, "{name}");
    }
}
