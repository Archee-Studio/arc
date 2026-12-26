mod balance;
mod flange;
mod gdt;
mod polymer;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const DYNAMICS_PACKS: [(&str, usize); 4] = [
    ("std/gdt.arql", 13),
    ("std/balance.arql", 13),
    ("std/polymer.arql", 13),
    ("std/flange.arql", 13),
];

#[test]
fn all_dynamics_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut total = 0;
    for (pack, expected_count) in DYNAMICS_PACKS {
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
    assert_eq!(total, 52);
}

#[test]
fn targeted_dynamics_violations_fire() {
    let cases = [
        (
            "gdt_collinear_primary",
            "std/gdt.arql",
            vec!["gdt_primary_datum_321"],
            "part datum_frame { in is_primary_planar: flag\n in primary_contacts: number\n in primary_triangle_area_mm2: number\n in primary_dof_locked: number\n in has_secondary_datum: flag\n in secondary_contacts: number\n in secondary_point_dist_mm: number\n in dot_primary_secondary: number\n in ortho_tol: number\n in secondary_dof_locked: number\n in has_tertiary_datum: flag\n in tertiary_contacts: number\n in dot_tertiary_primary: number\n in dot_tertiary_secondary: number\n in tertiary_dof_locked: number }\npart cell { d = datum_frame { is_primary_planar = true, primary_contacts = 3, primary_triangle_area_mm2 = 0, primary_dof_locked = 1, has_secondary_datum = false, secondary_contacts = 0, secondary_point_dist_mm = 0, dot_primary_secondary = 0, ortho_tol = 0.01, secondary_dof_locked = 0, has_tertiary_datum = false, tertiary_contacts = 0, dot_tertiary_primary = 0, dot_tertiary_secondary = 0, tertiary_dof_locked = 0 } }",
        ),
        (
            "balance_critical_speed",
            "std/balance.arql",
            vec!["rotor_critical_speed_margin"],
            "part rotor_critical_speed { in omega_cr1: number\n in amplification_factor: number\n in api610_pump: flag\n in omega_op: number }\npart cell { r = rotor_critical_speed { omega_cr1 = 100, amplification_factor = 4.0, api610_pump = true, omega_op = 95 } }",
        ),
        (
            "polymer_oring_std",
            "std/polymer.arql",
            vec!["oring_requires_iso3601"],
            "part elastomer_part { in part_type: text\n in tolerance_standard: text }\npart cell { p = elastomer_part { part_type = \"elastomer_oring\", tolerance_standard = \"ISO 3302-1\" } }",
        ),
        (
            "flange_bearing_heat",
            "std/flange.arql",
            vec!["shrink_fit_temp_cap"],
            "part shrink_fit { in alpha_hub_per_k: number\n in d_fit_mm: number\n in u_max_mm: number\n in clearance_mm: number\n in delta_t_k: number\n in is_standard_bearing: flag\n in is_qt_steel_hub: flag\n in t_heat_c: number }\npart cell { s = shrink_fit { alpha_hub_per_k = 0.0, d_fit_mm = 50, u_max_mm = 0.05, clearance_mm = 0.03, delta_t_k = 100, is_standard_bearing = true, is_qt_steel_hub = false, t_heat_c = 135 } }",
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
