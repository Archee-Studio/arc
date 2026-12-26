mod corrosion;
mod drive;
mod enclosure;
mod lifting;
mod oring;
mod safety;
mod spring;

use crate::judge::verify_loaded;

use arc_design::{bundled, share};

const PACKS: [(&str, usize); 7] = [
    ("std/safety.arql", 9),
    ("std/corrosion.arql", 9),
    ("std/oring.arql", 8),
    ("std/spring.arql", 8),
    ("std/lifting.arql", 9),
    ("std/drive.arql", 10),
    ("std/enclosure.arql", 8),
];

#[test]
fn all_packs_embedded_and_parse_cleanly() {
    let shared = share();
    let mut total = 0;
    for (pack, expected_count) in PACKS {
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
    assert_eq!(total, 61);
}

#[test]
fn targeted_single_rule_violations_fire() {
    let cases = [
        (
            "pinch_finger",
            "std/safety.arql",
            "iso13854_crushing_gap_min",
            "part moving_gap { in crushing_hazard: flag\n in body_part: text\n in min_gap_mm: number }\npart cell { mg = moving_gap { crushing_hazard = true, body_part = \"finger\", min_gap_mm = 19 } }",
        ),
        (
            "harsh_galvanic",
            "std/corrosion.arql",
            "galvanic_anodic_delta_max",
            "part metal_contact { in material_a: text\n in material_b: text\n in electrically_isolated: flag\n in env: text\n in anodic_a: number\n in anodic_b: number\n in sealed: flag\n in anode_area: number\n in cathode_area: number }\npart cell { mc = metal_contact { material_a = \"al6061\", material_b = \"ss304\", electrically_isolated = false, env = \"harsh\", anodic_a = 0.9, anodic_b = 0.5, sealed = true, anode_area = 200, cathode_area = 100 } }",
        ),
        (
            "oring_overfill",
            "std/oring.arql",
            "oring_gland_fill_ratio",
            "part oring_gland { in application: text\n in groove_area_mm2: number\n in fill_pct: number\n in piston_or_male_gland: flag\n in pressure_psi: number\n in has_finish_spec: flag\n in machined_groove: flag }\npart cell { g = oring_gland { application = \"other\", groove_area_mm2 = 10, fill_pct = 91, piston_or_male_gland = false, pressure_psi = 0, has_finish_spec = false, machined_groove = false } }",
        ),
        (
            "spring_buckle",
            "std/spring.arql",
            "spring_buckling_slenderness",
            "part helical_spring { in wire_d: number\n in mean_d: number\n in kind: text\n in max_force: number\n in guided: flag\n in free_len: number\n in min_working_len: number\n in solid_len: number\n in max_deflection: number\n in forcing_hz: number\n in end_type: text\n in is_cold_coiled: flag }\npart cell { s = helical_spring { wire_d = 0, mean_d = 20, kind = \"compression\", max_force = 0, guided = false, free_len = 64, min_working_len = 30, solid_len = 20, max_deflection = 10, forcing_hz = 0, end_type = \"open\", is_cold_coiled = false } }",
        ),
        (
            "sling_angle",
            "std/lifting.arql",
            "din580_eyebolt_angle_wll",
            "part lifting_eyebolt { in standard: text\n in sling_angle_from_vert_deg: number\n in load_per_eye_kg: number\n in derated_wll_kg: number }\npart cell { e = lifting_eyebolt { standard = \"DIN-580\", sling_angle_from_vert_deg = 68, load_per_eye_kg = 200, derated_wll_kg = 500 } }",
        ),
        (
            "socket_blocked",
            "std/drive.arql",
            "iso2725_socket_clearance",
            "part hex_fastener { in accessible_by_socket: flag\n in clearance_dia_mm: number\n in socket_d1_mm: number\n in socket_d2_mm: number }\npart cell { h = hex_fastener { accessible_by_socket = true, clearance_dia_mm = 22, socket_d1_mm = 24.1, socket_d2_mm = 23.1 } }",
        ),
        (
            "thermal_gap",
            "std/enclosure.arql",
            "differential_thermal_expansion",
            "part bimetal_joint { in delta_t_c: number\n in span_len_mm: number\n in cte_a_ppm: number\n in cte_b_ppm: number\n in avail_clearance_mm: number }\npart cell { j = bimetal_joint { delta_t_c = 80, span_len_mm = 200, cte_a_ppm = 90, cte_b_ppm = 12, avail_clearance_mm = 0.5 } }",
        ),
    ];

    for (name, pack, expected_rule, body) in cases {
        let (passed, failed, _) = verify_loaded(name, body, pack);
        assert!(
            !passed.contains(&expected_rule.to_owned()),
            "{name}: unexpectedly passed {expected_rule}"
        );
        assert_eq!(failed, vec![expected_rule.to_owned()], "{name}");
    }
}
