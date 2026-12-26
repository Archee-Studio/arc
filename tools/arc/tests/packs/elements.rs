mod bearing;
mod seal;
mod shaft;
mod thread;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const ELEMENTS_PACKS: [(&str, usize); 4] = [
    ("std/bearing.arql", 15),
    ("std/seal.arql", 22),
    ("std/shaft.arql", 13),
    ("std/thread.arql", 13),
];

#[test]
fn all_elements_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut total = 0;
    for (pack, expected_count) in ELEMENTS_PACKS {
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
    assert_eq!(total, 63);
}

#[test]
fn targeted_elements_traps_fire() {
    let cases = [
        (
            "din472_typo_d2_55",
            "std/bearing.arql",
            vec!["retaining_ring_int_din472"],
            "part int_retaining_ring { in d1_mm: number\n in d2_mm: number\n in m_mm: number\n in t_mm: number\n in d2_tol: text\n in m_tol: text }\npart cell { r = int_retaining_ring { d1_mm = 50, d2_mm = 55.0, m_mm = 2.15, t_mm = 1.5, d2_tol = \"H11\", m_tol = \"H13\" } }",
        ),
        (
            "gear_mesh_unit_trap",
            "std/shaft.arql",
            vec!["shaft_gear_mesh_deflection"],
            "part shaft_gear_mesh { in module_mm: number\n in y_gear_mm: number\n in theta_gear_rad: number }\npart cell { g = shaft_gear_mesh { module_mm = 4.0, y_gear_mm = 0.08, theta_gear_rad = 0.0002 } }",
        ),
        (
            "aws_d11_thick_plate_min_leg",
            "std/shaft.arql",
            vec!["fillet_weld_min_leg_aws"],
            "part fillet_weld_size { in t_thick_mm: number\n in t_thin_mm: number\n in cyclic_loaded: flag\n in leg_z_mm: number }\npart cell { w = fillet_weld_size { t_thick_mm = 25, t_thin_mm = 20, cyclic_loaded = false, leg_z_mm = 6 } }",
        ),
        (
            "locknut_short_bolt_protrusion",
            "std/thread.arql",
            vec!["bolt_thread_protrusion"],
            "part bolt_protrusion { in pitch_mm: number\n in is_locknut: flag\n in protrusion_mm: number }\npart cell { b = bolt_protrusion { pitch_mm = 1.5, is_locknut = true, protrusion_mm = 3.0 } }",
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
