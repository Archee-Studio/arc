mod frame;
mod linear;
mod robot;
mod thermal;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const MOTION_PACKS: [(&str, usize); 4] = [
    ("std/linear.arql", 13),
    ("std/robot.arql", 13),
    ("std/frame.arql", 13),
    ("std/thermal.arql", 13),
];

#[test]
fn all_motion_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut total = 0;
    for (pack, expected_count) in MOTION_PACKS {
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
        total += file.rules.len();
    }
    assert_eq!(total, 52);
}

#[test]
fn targeted_motion_violations_fire() {
    let cases = [
        (
            "linear_roller_bad_c50",
            "std/linear.arql",
            vec!["linear_guide_fatigue_life"],
            "part linear_guide_life { in guide_type: text\n in p_c_n: number\n in c100_n: number\n in c50_n: number\n in l10_km: number }\npart cell { g = linear_guide_life { guide_type = \"roller\", p_c_n = 10000, c100_n = 20000, c50_n = 25200, l10_km = 1007.94 } }",
        ),
        (
            "robot_iso13854_head_gap",
            "std/robot.arql",
            vec!["crush_gap_minimum"],
            "part crush_gap { in body_part: text\n in gap_min_mm: number }\npart cell { g = crush_gap { body_part = \"head\", gap_min_mm = 250 } }",
        ),
        (
            "frame_aisc_thin_plate_weld",
            "std/frame.arql",
            vec!["frame_aisc_min_weld_leg"],
            "part aisc_fillet_weld { in t_min_mm: number\n in w_leg_mm: number }\npart cell { w = aisc_fillet_weld { t_min_mm = 20, w_leg_mm = 6 } }",
        ),
        (
            "thermal_fin_huge_mlc_safe",
            "std/thermal.arql",
            vec!["plate_fin_thermal_efficiency"],
            "part plate_fin_thermal { in h_w_m2k: number\n in perimeter_m: number\n in k_w_mk: number\n in a_c_m2: number\n in h_fin_m: number\n in t_fin_m: number }\npart cell { f = plate_fin_thermal { h_w_m2k = 5000, perimeter_m = 0.2, k_w_mk = 10, a_c_m2 = 0.0001, h_fin_m = 0.5, t_fin_m = 0.001 } }",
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
