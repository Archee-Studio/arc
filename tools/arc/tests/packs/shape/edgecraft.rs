mod edge;
mod fitguard;
mod keystd;

use crate::judge::verify_loaded;
use std::collections::BTreeSet;

use arc_design::{bundled, share};

const EDGECRAFT_PACKS: [(&str, usize); 3] = [
    ("std/edgecraft.arql", 14),
    ("std/fitguard.arql", 13),
    ("std/keystd.arql", 16),
];

#[test]
fn all_edgecraft_packs_embedded_unique_and_parse_cleanly() {
    let shared = share();
    let mut other_rules = BTreeSet::new();
    let new_names: BTreeSet<&str> = EDGECRAFT_PACKS
        .iter()
        .map(|(p, _)| p.strip_prefix("std/").unwrap())
        .collect();
    for (name, _) in &shared.rules {
        if new_names.contains(name) {
            continue;
        }
        let pack = format!("std/{name}");
        let text = bundled(&pack).unwrap();
        let src = arc_syntax::Source::new(&pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        for r in file.rules {
            other_rules.insert(r.name.text);
        }
    }

    let mut seen_new = BTreeSet::new();
    let mut added = 0;
    for (pack, expected_count) in EDGECRAFT_PACKS {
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
        assert!(
            !text.contains(" ^") && !text.contains("^ "),
            "{pack} must not have spaces around ^"
        );
        let src = arc_syntax::Source::new(pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        assert_eq!(
            file.rules.len(),
            expected_count,
            "{pack} rule count mismatch"
        );
        for r in file.rules {
            assert!(
                seen_new.insert(r.name.text.clone()),
                "duplicate new rule {}",
                r.name.text
            );
            assert!(
                !other_rules.contains(&r.name.text),
                "rule {} collides with existing pack",
                r.name.text
            );
        }
        added += expected_count;
    }
    assert_eq!(added, 43);
}

#[test]
fn a_gasket_face_stays_flat() {
    let cases = [
        (
            "gasket_face_round_fails",
            "std/edgecraft.arql",
            true,
            "part edge_cast_wall { in t_wall_mm: number\n in r_int_mm: number\n in r_ext_mm: number\n in structural_load: flag\n in gasket_mating_face: flag }\npart cell { e = edge_cast_wall { t_wall_mm = 10, r_int_mm = 4, r_ext_mm = 5, structural_load = false, gasket_mating_face = true } }",
            "cast_fillet_gasket_face",
        ),
        (
            "gasket_face_flat_ok",
            "std/edgecraft.arql",
            false,
            "part edge_cast_wall { in t_wall_mm: number\n in r_int_mm: number\n in r_ext_mm: number\n in structural_load: flag\n in gasket_mating_face: flag }\npart cell { e = edge_cast_wall { t_wall_mm = 10, r_int_mm = 4, r_ext_mm = 0, structural_load = false, gasket_mating_face = true } }",
            "cast_fillet_gasket_face",
        ),
    ];

    for (name, pack, should_fail, body, rule) in cases {
        let (passed, failed, _) = verify_loaded(name, body, pack);
        if should_fail {
            assert_eq!(failed, vec![rule.to_owned()], "{name}");
            assert!(!passed.contains(&rule.to_owned()), "{name}");
        } else {
            assert_eq!(passed, vec![rule.to_owned()], "{name}");
            assert!(failed.is_empty(), "{name}: {failed:?}");
        }
    }
}
