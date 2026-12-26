mod fatigue;
mod metrology;
mod tooling;
mod vibration;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const RELIABILITY_PACKS: [(&str, usize); 4] = [
    ("std/tooling.arql", 13),
    ("std/metrology.arql", 13),
    ("std/fatigue.arql", 13),
    ("std/vibration.arql", 13),
];

#[test]
fn all_reliability_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut added = 0;
    for (pack, expected_count) in RELIABILITY_PACKS {
        let name = pack.strip_prefix("std/").unwrap();
        assert!(
            shared.rules.iter().any(|(known, _)| *known == name),
            "{pack} missing from share().rules"
        );
        let text = bundled(pack).unwrap_or_else(|| panic!("{pack} missing from bundled()"));
        assert!(text.len() <= 20_480, "{pack} too big: {} B", text.len());
        assert!(
            !text
                .lines()
                .any(|line| line.trim_start().starts_with("//")
                    || line.trim_start().starts_with('#'))
                && !text.contains("/*"),
            "{pack} must not contain comments"
        );
        let src = arc_syntax::Source::new(pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        assert_eq!(
            file.rules.len(),
            expected_count,
            "{pack} rule count mismatch"
        );
        added += file.rules.len();
    }
    assert_eq!(added, 52);
}

#[test]
fn targeted_reliability_violations_fire() {
    let cases = [
        (
            "tooling_damped_carbide_limit",
            "std/tooling.arql",
            vec!["damped_bar_overhang"],
            "part damped_tool_adapter { in d_tool_mm: number\n in l_overhang_mm: number\n in operation: text\n in body_material: text\n in use_damped_body: flag }\npart cell { d = damped_tool_adapter { d_tool_mm = 20, l_overhang_mm = 300, operation = \"boring\", body_material = \"carbide\", use_damped_body = true } }",
        ),
        (
            "metrology_guard_band_indeterminate",
            "std/metrology.arql",
            vec!["iso14253_guard_band_decision"],
            "part guard_band_verdict { in lsl: number\n in usl: number\n in u_expanded: number\n in y_meas: number\n in decision: text }\npart cell { g = guard_band_verdict { lsl = 10.0, usl = 10.2, u_expanded = 0.02, y_meas = 10.19, decision = \"conforms\" } }",
        ),
        (
            "fatigue_steel_plateau_cap",
            "std/fatigue.arql",
            vec!["steel_uncorrected_endurance"],
            "part steel_endurance_base { in s_ut_mpa: number\n in s_e_prime_mpa: number }\npart cell { s = steel_endurance_base { s_ut_mpa = 1800, s_e_prime_mpa = 900 } }",
        ),
        (
            "vibration_crossover_resonance",
            "std/vibration.arql",
            vec!["isolator_crossover_exclusion"],
            "part isolator_frequency_ratio { in f_drive_hz: number\n in f_n_hz: number }\npart cell { v = isolator_frequency_ratio { f_drive_hz = 12, f_n_hz = 10 } }",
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
