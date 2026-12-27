use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::MAX_DEFAULT_WORKERS;
use super::map_lpt;
use super::parse_budget;
use super::try_map_lpt;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x504f_4f4c),
        ..ProptestConfig::default()
    })]

    #[test]
    fn parse_budget_always_bounds_threads_between_one_and_available(
        req in 0_usize..64,
        available in 0_usize..64,
    ) {
        let cap = available.max(1);
        let raw = req.to_string();
        let got = parse_budget(Some(&raw), available);
        prop_assert!(got >= 1 && got <= cap);
        if req == 0 {
            prop_assert_eq!(got, cap.min(MAX_DEFAULT_WORKERS));
        } else {
            prop_assert_eq!(got, req.min(cap));
        }
        let default_got = parse_budget(None, available);
        prop_assert_eq!(default_got, cap.min(MAX_DEFAULT_WORKERS));
    }

    #[test]
    fn map_lpt_and_try_map_lpt_preserve_exact_order(
        items in vec((0_u32..1000, 0_usize..128), 0..48),
    ) {
        let expected: Vec<u64> = items
            .iter()
            .map(|&(v, w)| u64::from(v) * 17 + u64::try_from(w).unwrap_or(0))
            .collect();
        let got = map_lpt(
            &items,
            |&(_, w)| w,
            |&(v, w)| u64::from(v) * 17 + u64::try_from(w).unwrap_or(0),
        );
        prop_assert_eq!(&got, &expected);
        let got_res = try_map_lpt::<_, _, &'static str>(
            &items,
            |&(_, w)| w,
            |&(v, w)| Ok(u64::from(v) * 17 + u64::try_from(w).unwrap_or(0)),
        );
        prop_assert_eq!(got_res, Ok(expected));
    }
}

fn scan_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            scan_rs(&path, out);
        } else if path.extension().and_then(std::ffi::OsStr::to_str) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_nested_thread_scope_or_spawn_in_arc_hot_crates() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let dirs = [
        root.join("tools/arc/src"),
        root.join("compiler/solid/src"),
        root.join("engines/cad/src"),
        root.join("compiler/design/src"),
        root.join("compiler/rules/src"),
        root.join("compiler/mesh/src"),
    ];
    let mut files = Vec::new();
    for dir in &dirs {
        scan_rs(dir, &mut files);
    }
    let mut bad = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(root)
            .map_or_else(|_| path.display().to_string(), |p| p.display().to_string())
            .replace('\\', "/");
        if rel.ends_with(".test.rs")
            || rel.ends_with("src/show/render/dossier.rs")
            || rel.ends_with("src/pool.rs")
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);
        if prod.contains("thread::scope(") || prod.contains("thread::spawn(") {
            bad.push(rel);
        }
    }
    assert!(
        bad.is_empty(),
        "nested OS threads bypass the shared 4-vCPU Rayon LPT pool; use crate::pool or arc_cad::share_lpt in: {bad:?}"
    );
}
