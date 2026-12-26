#![cfg(test)]

use std::fmt::Write as _;
use std::time::Instant;

use arc_design::{Design, Library, PartMemo, design_with_memo};
use arc_solid::Body;

fn load(text: &str) -> Library {
    let source = text.to_owned();
    Library::load("main.arcl", &|path| {
        (path == "main.arcl").then(|| source.clone())
    })
    .unwrap_or_else(|err| panic!("load failed: {err:?}"))
}

fn solve_uncached(text: &str) -> (Design, Vec<Body>) {
    let library = load(text);
    let mut memo = PartMemo::with_capacity(0);
    design_with_memo(&library, None, &mut memo)
        .unwrap_or_else(|err| panic!("uncached failed: {err:?}"))
}

fn solve_memo(text: &str, memo: &mut PartMemo) -> (Design, Vec<Body>) {
    let library = load(text);
    design_with_memo(&library, None, memo).unwrap_or_else(|err| panic!("memo failed: {err:?}"))
}

fn normalize_value(value: &mut arc_design::Value) {
    match value {
        arc_design::Value::List(items) => {
            for item in items {
                normalize_value(item);
            }
        }
        arc_design::Value::Record(fields) => {
            for (_, item) in fields {
                normalize_value(item);
            }
        }
        arc_design::Value::Thing { id, .. } => {
            *id = 0;
        }
        arc_design::Value::Number(_) | arc_design::Value::Text(_) | arc_design::Value::Flag(_) => {}
    }
}

fn normalize_node(node: &mut arc_design::Node) {
    for fact in &mut node.facts {
        normalize_value(&mut fact.value);
    }
    for child in &mut node.nodes {
        normalize_node(child);
    }
}

fn normalized(design: &Design) -> Design {
    let mut copy = design.clone();
    normalize_node(&mut copy.root);
    copy
}

fn assert_semantic_same(actual: &(Design, Vec<Body>), expected: &(Design, Vec<Body>), label: &str) {
    assert_eq!(actual.0.arc, expected.0.arc, "{label}: arc");
    assert_eq!(actual.0.file, expected.0.file, "{label}: file");
    assert_eq!(actual.0.checks, expected.0.checks, "{label}: checks");
    assert_eq!(actual.0.overlaps, expected.0.overlaps, "{label}: overlaps");
    assert_eq!(actual.0.origins, expected.0.origins, "{label}: origins");
    assert_eq!(actual.0.bases, expected.0.bases, "{label}: bases");
    assert_eq!(actual.0.meets, expected.0.meets, "{label}: meets");
    assert_eq!(actual.0.unread, expected.0.unread, "{label}: unread");
    assert_eq!(
        normalized(&actual.0),
        normalized(&expected.0),
        "{label}: normalized design"
    );
    assert!(actual.1 == expected.1, "{label}: bodies mismatch");
    let left = serde_json::to_value(&actual.0).unwrap_or_default();
    let right = serde_json::to_value(&expected.0).unwrap_or_default();
    assert_eq!(left, right, "{label}: json");
}

fn assert_same(actual: &(Design, Vec<Body>), expected: &(Design, Vec<Body>), label: &str) {
    assert_semantic_same(actual, expected, label);
    assert!(actual.0 == expected.0, "{label}: full design mismatch");
}

fn fastener_assembly(count: usize, edited_index: Option<usize>, edited_len: u32) -> String {
    let mut out = String::from(
        "arc 0.1.0\n\n\
part pin {\n\
  in d = 10 mm\n\
  in len = 24 mm\n\
  stem = cylinder { d = d, length = len }\n\
  cap = cylinder { d = d * 1.6, length = 6 mm }\n\
  join cap on stem.end\n\
  check len > d\n\
}\n\n\
part deck {\n\
  slab = block { length = 200 mm, width = 80 mm, height = 10 mm }\n",
    );
    for i in 0..count {
        let len = if edited_index == Some(i) {
            edited_len
        } else {
            24
        };
        assert!(writeln!(out, "  p{i} = pin {{ d = 10 mm, len = {len} mm }}").is_ok());
    }
    for i in 0..count {
        let at = f64::from(u32::try_from(i).unwrap_or(0)) * 4.0 - 80.0;
        assert!(writeln!(out, "  join p{i} on slab.top {{ at = {at} mm }}").is_ok());
    }
    out.push_str("}\n");
    out
}

#[test]
fn repeated_identical_parts_hit_cache_and_match_uncached() {
    let source = fastener_assembly(40, None, 24);
    let expected = solve_uncached(&source);
    let mut memo = PartMemo::new();
    let actual = solve_memo(&source, &mut memo);
    let stats = memo.stats();
    assert!(stats.hits >= 39, "expected >= 39 hits, got {stats:?}");
    assert_same(&actual, &expected, "40 identical subparts");
}

#[test]
fn single_sibling_edit_reuses_all_other_parts() {
    let before = fastener_assembly(30, None, 24);
    let after = fastener_assembly(30, Some(29), 36);
    let mut memo = PartMemo::new();
    let first = solve_memo(&before, &mut memo);
    assert_same(&first, &solve_uncached(&before), "before edit");

    let start_stats = memo.stats();
    let second = solve_memo(&after, &mut memo);
    let end_stats = memo.stats();
    let delta_hits = end_stats.hits - start_stats.hits;
    let delta_misses = end_stats.misses - start_stats.misses;

    assert_eq!(delta_hits, 29, "expected 29 sibling hits, got {delta_hits}");
    assert_eq!(
        delta_misses, 2,
        "expected 2 misses (edited child + root), got {delta_misses}"
    );
    assert_same(&second, &solve_uncached(&after), "after 1-input edit");
}

#[test]
fn editing_part_ast_text_invalidates_without_stale_hits() {
    let before = "\
arc 0.1.0

part unit {
  in d = 12 mm
  body = cylinder { d = d, length = 20 mm }
  check d >= 10 mm
}

part rig {
  u = unit { d = 12 mm }
}
";
    let after = "\
arc 0.1.0

part unit {
  in d = 12 mm
  body = cylinder { d = d, length = 35 mm }
  check d >= 10 mm
}

part rig {
  u = unit { d = 12 mm }
}
";
    let mut memo = PartMemo::new();
    let first = solve_memo(before, &mut memo);
    let start_stats = memo.stats();
    let second = solve_memo(after, &mut memo);
    let end_stats = memo.stats();

    assert_eq!(
        end_stats.hits - start_stats.hits,
        0,
        "expected 0 stale hits"
    );
    assert_same(&first, &solve_uncached(before), "ast before");
    assert_same(&second, &solve_uncached(after), "ast after");
    assert_ne!(first.1, second.1, "edited AST must change solid geometry");
}

#[test]
fn editing_transitive_callee_invalidates_caller() {
    let make = |inner_len: u32| {
        format!(
            "arc 0.1.0\n\n\
part inner {{\n\
  in d = 8 mm\n\
  core = cylinder {{ d = d, length = {inner_len} mm }}\n\
}}\n\n\
part outer {{\n\
  in d = 8 mm\n\
  in_part = inner {{ d = d }}\n\
}}\n\n\
part top {{\n\
  o = outer {{ d = 8 mm }}\n\
}}\n"
        )
    };
    let before = make(10);
    let after = make(28);
    let mut memo = PartMemo::new();
    let first = solve_memo(&before, &mut memo);
    let start_stats = memo.stats();
    let second = solve_memo(&after, &mut memo);
    let end_stats = memo.stats();

    assert_eq!(
        end_stats.hits - start_stats.hits,
        0,
        "transitive edit must invalidate caller and root"
    );
    assert_same(&first, &solve_uncached(&before), "transitive before");
    assert_same(&second, &solve_uncached(&after), "transitive after");
    assert_ne!(first.1, second.1, "transitive edit must change bodies");
}

#[test]
fn bounded_lru_eviction_caps_entries_and_keeps_mru() {
    let mut out = String::from(
        "arc 0.1.0\n\npart puck {\n  in d = 10 mm\n  body = cylinder { d = d, length = 5 mm }\n}\n\npart tray {\n",
    );
    for i in 0..10 {
        let d = 10 + i;
        assert!(writeln!(out, "  p{i} = puck {{ d = {d} mm }}").is_ok());
    }
    for i in 1..10 {
        assert!(writeln!(out, "  join p{i} on p{}.body.end", i - 1).is_ok());
    }
    out.push_str("}\n");
    let mut memo = PartMemo::with_capacity(4);
    let solved = solve_memo(&out, &mut memo);
    assert_eq!(memo.len(), 4, "LRU must stay bounded at capacity 4");
    assert_same(&solved, &solve_uncached(&out), "evicted assembly matches");

    let recent_only = "\
arc 0.1.0

part puck {
  in d = 10 mm
  body = cylinder { d = d, length = 5 mm }
}

part tray {
  p9 = puck { d = 19 mm }
}
";
    let start_hits = memo.stats().hits;
    let recent = solve_memo(recent_only, &mut memo);
    assert!(
        memo.stats().hits > start_hits,
        "most recent entry should remain in bounded LRU"
    );
    assert_same(&recent, &solve_uncached(recent_only), "mru match");

    let oldest_only = "\
arc 0.1.0

part puck {
  in d = 10 mm
  body = cylinder { d = d, length = 5 mm }
}

part tray {
  p0 = puck { d = 10 mm }
}
";
    let before_old = memo.stats().hits;
    let oldest = solve_memo(oldest_only, &mut memo);
    assert_eq!(
        memo.stats().hits,
        before_old,
        "oldest entry must have been evicted from bounded LRU"
    );
    assert_same(
        &oldest,
        &solve_uncached(oldest_only),
        "evicted oldest match",
    );
}

#[test]
fn provenance_checks_unread_and_caller_metadata_preserved_on_hit() {
    let source = "\
arc 0.1.0

part widget {
  in d = 10 mm
  in l = 20 mm
  let area = d * l
  body = cylinder { d = d, length = l }
  cad = { layer = 1 }
  check area > 100 mm^2, \"too small\"
}

part frame {
  shared_l = 20 mm
  w1 = widget { d = 10 mm, l = 20 mm assumed \"nominal\" }
  w2 = widget { d = 10 mm, l = shared_l }
  join w2 on w1.body.end
}
";
    let expected = solve_uncached(source);
    let mut memo = PartMemo::new();
    let actual = solve_memo(source, &mut memo);
    assert!(memo.stats().hits >= 1, "expected cache hit for w2");
    assert!(!actual.0.origins.is_empty(), "origins must be populated");
    assert!(!actual.0.checks.is_empty(), "checks must be populated");
    assert_same(&actual, &expected, "provenance and metadata");
    let w1 = actual.0.root.find("w1").unwrap_or_else(|| panic!("w1"));
    let w2 = actual.0.root.find("w2").unwrap_or_else(|| panic!("w2"));
    assert_ne!(w1.world_frame(), w2.world_frame(), "poses must differ");
    assert_eq!(
        w1.world_frame(),
        expected.0.root.find("w1").unwrap().world_frame()
    );
    assert_eq!(
        w2.world_frame(),
        expected.0.root.find("w2").unwrap().world_frame()
    );
}

#[test]
fn blended_child_remains_sound_with_memo() {
    let source = "\
arc 0.1.0

part pad {
  in w = 40 mm
  body = block { length = w, width = w, height = 16 mm }
  base = block { length = w + 10 mm, width = w + 10 mm, height = 10 mm }
  join body on base.top
  r = fillet { r = 2 mm, edges = [\"body.bottom base.top\"] }
}

part mount {
  p1 = pad { w = 40 mm }
  p2 = pad { w = 40 mm }
  join p2 on p1.base.end
}
";
    let expected = solve_uncached(source);
    let mut memo = PartMemo::new();
    let actual = solve_memo(source, &mut memo);
    assert!(memo.stats().hits >= 1, "expected hit for blended sibling");
    assert_same(&actual, &expected, "blended child");
}

#[test]
fn benchmark_cold_vs_warm_and_single_edit() {
    let source = fastener_assembly(60, None, 24);
    let edited = fastener_assembly(60, Some(59), 30);
    let lib = load(&source);
    let lib_edited = load(&edited);

    let t0 = Instant::now();
    let uncached = design_with_memo(&lib, None, &mut PartMemo::with_capacity(0))
        .unwrap_or_else(|err| panic!("uncached: {err:?}"));
    let uncached_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut memo = PartMemo::new();
    let t1 = Instant::now();
    let cold_memo =
        design_with_memo(&lib, None, &mut memo).unwrap_or_else(|err| panic!("cold: {err:?}"));
    let cold_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let cold_stats = memo.stats();
    let cold_solid = memo.solid_stats();

    let t2 = Instant::now();
    let warm_memo =
        design_with_memo(&lib, None, &mut memo).unwrap_or_else(|err| panic!("warm: {err:?}"));
    let warm_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let warm_stats = memo.stats();

    let t3 = Instant::now();
    let edited_memo = design_with_memo(&lib_edited, None, &mut memo)
        .unwrap_or_else(|err| panic!("edit: {err:?}"));
    let edit_ms = t3.elapsed().as_secs_f64() * 1000.0;
    let edit_stats = memo.stats();

    assert_same(&cold_memo, &uncached, "bench cold");
    assert_same(&warm_memo, &uncached, "bench warm");
    assert_same(&edited_memo, &solve_uncached(&edited), "bench edit");

    assert!(cold_stats.hits >= 59, "cold hits: {cold_stats:?}");
    assert!(
        warm_stats.hits - cold_stats.hits >= 1,
        "warm root hit: {warm_stats:?}"
    );
    assert_eq!(
        edit_stats.hits - warm_stats.hits,
        59,
        "edit sibling hits: {edit_stats:?}"
    );
    println!(
        "memo bench (60 parts, eval only): uncached={uncached_ms:.2}ms cold_dedup={cold_ms:.2}ms (part_hits={} solid_hits={}) warm={warm_ms:.2}ms (delta_hits={}) edit_1={edit_ms:.2}ms (delta_hits={})",
        cold_stats.hits,
        cold_solid.hits,
        warm_stats.hits - cold_stats.hits,
        edit_stats.hits - warm_stats.hits,
    );
}

#[test]
fn gearbox_matches_uncached_and_hits_on_warm() {
    let text = include_str!("../../../tools/arc/tests/parts/gearbox.arcl");
    let library = Library::load("gearbox.arcl", &|path| {
        (path == "gearbox.arcl").then(|| text.to_owned())
    })
    .unwrap_or_else(|err| panic!("load gearbox: {err:?}"));
    let t0 = Instant::now();
    let expected = design_with_memo(&library, None, &mut PartMemo::with_capacity(0))
        .unwrap_or_else(|err| panic!("uncached gearbox: {err:?}"));
    let uncached_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut memo = PartMemo::new();
    let t1 = Instant::now();
    let cold = design_with_memo(&library, None, &mut memo)
        .unwrap_or_else(|err| panic!("cold gearbox: {err:?}"));
    let cold_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let cold_stats = memo.stats();
    let cold_solid = memo.solid_stats();

    let t2 = Instant::now();
    let warm = design_with_memo(&library, None, &mut memo)
        .unwrap_or_else(|err| panic!("warm gearbox: {err:?}"));
    let warm_ms = t2.elapsed().as_secs_f64() * 1000.0;
    let warm_stats = memo.stats();

    let once = arc_design::design(&library, None).unwrap();
    assert_same(&once, &cold, "one-shot gearbox");
    assert_semantic_same(&cold, &expected, "gearbox cold");
    assert_semantic_same(&warm, &expected, "gearbox warm");
    assert!(warm_stats.hits > cold_stats.hits, "gearbox warm must hit");
    println!(
        "gearbox bench (eval only): uncached={uncached_ms:.2}ms cold_dedup={cold_ms:.2}ms (part_hits={} part_misses={} solid_hits={}) warm={warm_ms:.2}ms (delta_hits={})",
        cold_stats.hits,
        cold_stats.misses,
        cold_solid.hits,
        warm_stats.hits - cold_stats.hits,
    );
}

#[test]
fn swaps_match_uncached_and_hit_unchanged_subparts() {
    let text = "arc 0.1.0\n\npart fixed {\n  in d = 20 mm\n  body = cylinder { d = d, length = 30 mm }\n  check d > 5 mm\n}\n\npart moved {\n  in span = 40 mm\n  body = block { length = span, width = 10 mm, height = 10 mm }\n  check span > 10 mm\n}\n\npart main {\n  in reach = 50 mm\n  a = fixed { d = 20 mm }\n  b = moved { span = reach }\n  join b.start on a.end\n  check reach > 15 mm\n}\n";
    let library = Library::load("swap.arcl", &|path| {
        (path == "swap.arcl").then(|| text.to_owned())
    })
    .unwrap_or_else(|err| panic!("load swap: {err:?}"));
    let study_ask = arc_design::Ask {
        study: true,
        ..arc_design::Ask::default()
    };
    let (base, _) = arc_design::attempt(&library, None, &study_ask)
        .unwrap_or_else(|err| panic!("study: {err:?}"));
    let spot = base
        .study
        .as_deref()
        .and_then(|study| {
            study
                .levers
                .iter()
                .find(|lever| lever.paths.iter().any(|path| path == "main.reach"))
        })
        .map(|lever| lever.spot)
        .unwrap_or_else(|| panic!("reach lever missing"));

    let mut memo = PartMemo::new();
    let mut prev_hits = 0_u64;
    for value in [50.0_f64, 65.0, 80.0, 95.0] {
        let ask = arc_design::Ask {
            swaps: vec![(spot, value)],
            ..arc_design::Ask::default()
        };
        let expected =
            arc_design::attempt_with_memo(&library, None, &ask, &mut PartMemo::with_capacity(0))
                .unwrap_or_else(|err| panic!("uncached swap {value}: {err:?}"));
        let actual = arc_design::attempt_with_memo(&library, None, &ask, &mut memo)
            .unwrap_or_else(|err| panic!("memo swap {value}: {err:?}"));
        assert_semantic_same(&actual, &expected, &format!("swap {value}"));
        assert_eq!(actual.0.checks, expected.0.checks);
        let hits = memo.stats().hits;
        if value > 50.0 {
            assert!(
                hits > prev_hits,
                "unchanged subpart `fixed` must hit memo at swap {value}: hits={hits} prev={prev_hits}"
            );
        }
        prev_hits = hits;
    }
}

#[test]
fn comment_and_line_shift_above_part_hits_memo_and_rebases_lines() {
    let base = "arc 0.1.0\n\npart sub {\n  in d = 20 mm\n  body = cylinder { d = d, length = 30 mm }\n  check d > 5 mm\n}\n\npart main {\n  s = sub { d = 20 mm }\n}\n";
    let shifted = "arc 0.1.0\n\n// comment line 1\n// comment line 2\n\npart sub {\n  in d = 20 mm\n  body = cylinder { d = d, length = 30 mm }\n  check d > 5 mm\n}\n\npart main {\n  s = sub { d = 20 mm }\n}\n";
    let lib_base = Library::load("cut.arcl", &|path| {
        (path == "cut.arcl").then(|| base.to_owned())
    })
    .unwrap_or_else(|err| panic!("load base: {err:?}"));
    let lib_shifted = Library::load("cut.arcl", &|path| {
        (path == "cut.arcl").then(|| shifted.to_owned())
    })
    .unwrap_or_else(|err| panic!("load shifted: {err:?}"));

    let mut memo = PartMemo::new();
    let _ =
        design_with_memo(&lib_base, None, &mut memo).unwrap_or_else(|err| panic!("base: {err:?}"));
    let before_hits = memo.stats().hits;
    let cached = design_with_memo(&lib_shifted, None, &mut memo)
        .unwrap_or_else(|err| panic!("shifted cached: {err:?}"));
    let after_hits = memo.stats().hits;
    let uncached = design_with_memo(&lib_shifted, None, &mut PartMemo::with_capacity(0))
        .unwrap_or_else(|err| panic!("shifted uncached: {err:?}"));

    assert!(
        after_hits > before_hits,
        "comment + line shift must hit memo: before={before_hits} after={after_hits}"
    );
    assert_eq!(cached.0.checks, uncached.0.checks);
    assert_semantic_same(&cached, &uncached, "comment + line shift");
}

#[test]
fn survey_with_memo_reuses_unchanged_parts_across_edits() {
    let base = "arc 0.1.0\n\npart a {\n  in d = 10 mm\n  body = cylinder { d = d, length = 20 mm }\n}\n\npart b {\n  in d = 15 mm\n  body = cylinder { d = d, length = 30 mm }\n}\n\npart main {\n  x = a { d = 10 mm }\n  y = b { d = 15 mm }\n  join y.start on x.end\n}\n";
    let edited = base.replace("in d = 15 mm", "in d = 18 mm");
    let lib1 = Library::load("s.arcl", &|p| (p == "s.arcl").then(|| base.to_owned())).unwrap();
    let lib2 = Library::load("s.arcl", &|p| (p == "s.arcl").then(|| edited.clone())).unwrap();
    let mut memo = PartMemo::new();
    let s1 = arc_design::survey_with_memo(&lib1, &mut memo);
    assert!(s1.design.is_some());
    let hits1 = memo.stats().hits;
    let s2 = arc_design::survey_with_memo(&lib2, &mut memo);
    assert!(s2.design.is_some());
    assert!(
        memo.stats().hits > hits1,
        "survey_with_memo must hit unchanged part `a`: hits1={hits1} hits2={}",
        memo.stats().hits
    );
}
