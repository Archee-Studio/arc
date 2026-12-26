use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use arc::{
    Design, NeedEntry, NeedOrigin as Origin, NeedStatus, Record, Source, VerifyMethod, check_needs,
    check_needs_all, format, parse, render_markdown,
};
use arc_rules::judge;

fn bench_design(bench_width_mm: u32, force_n: u32) -> Design {
    let text = format!(
        "arc 0.1.0\n\npart press {{\n  in bench_width = {bench_width_mm} mm\n  in force = {force_n} N\n  frame = block {{ width = bench_width, length = 200 mm, height = 100 mm }}\n}}\n"
    );
    let record = Record {
        files: [("press.arcl".to_owned(), text)].into(),
        ..Record::default()
    };
    record.design("press.arcl", None).unwrap()
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn assert_entry(
    entry: &NeedEntry,
    id: &str,
    given_by: Origin,
    verified_by: VerifyMethod,
    status: NeedStatus,
) {
    assert_eq!(entry.id, id);
    assert_eq!(entry.given_by, given_by);
    assert_eq!(entry.verified_by, verified_by);
    assert_eq!(entry.status, status);
}

#[test]
fn valid_spec_evaluates_all_verify_methods_and_origins() {
    let design = bench_design(500, 1200);
    let spec = "\
arc 0.1.0

rule force_is_reached {
  for p in press
  check p.force >= 1000 N
  say \"rated push force must be met\"
}

need N1 {
  must = \"pushes with rated force\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"force_is_reached\"
}

need N2 {
  must = \"fits on bench envelope\"
  given_by = \"assumed\"
  verified_by = \"analysis\"
  check = \"bench_width <= 600 mm\"
}

need N3 {
  must = \"operator guard passes shop trial\"
  given_by = \"person\"
  verified_by = \"test\"
}

need N4 {
  must = \"label is legible at arm length\"
  given_by = \"source: ISO 1101\"
  verified_by = \"inspection\"
}

need N5 {
  must = \"finish meets measured roughness\"
  given_by = \"measured\"
  verified_by = \"inspection\"
  rule = \"force_is_reached\"
}
";
    let source = Source::new("spec.arql", spec);
    let report = check_needs(&design, &source).expect("spec compiles");
    assert_eq!(
        (
            report.needs.len(),
            report.has_failures(),
            report.satisfied_count(),
            report.open_count(),
            report.pending_test_count()
        ),
        (5, false, 3, 1, 1)
    );
    assert_entry(
        &report.needs[0],
        "N1",
        Origin::Person,
        VerifyMethod::Rule,
        NeedStatus::Satisfied,
    );
    assert_entry(
        &report.needs[1],
        "N2",
        Origin::Assumed,
        VerifyMethod::Analysis,
        NeedStatus::Satisfied,
    );
    assert_entry(
        &report.needs[2],
        "N3",
        Origin::Person,
        VerifyMethod::Test,
        NeedStatus::PendingPhysicalTest,
    );
    assert_entry(
        &report.needs[3],
        "N4",
        Origin::Source("ISO 1101".to_owned()),
        VerifyMethod::Inspection,
        NeedStatus::Open("unverified need".to_owned()),
    );
    assert_entry(
        &report.needs[4],
        "N5",
        Origin::Measured,
        VerifyMethod::Inspection,
        NeedStatus::Satisfied,
    );
    let judged = judge(&design, &source).expect("judge ignores need blocks cleanly");
    assert_eq!(judged.verdicts.len(), 1);
    assert!(judged.verdicts[0].pass);
}

#[test]
fn failing_rule_and_failing_analysis_check_are_caught() {
    let design = bench_design(700, 800);
    let spec = "\
arc 0.1.0

rule force_is_reached {
  for p in press
  check p.force >= 1000 N
}

need N1 {
  must = \"pushes with rated force\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"force_is_reached\"
}

need N2 {
  must = \"fits on bench envelope\"
  given_by = \"assumed\"
  verified_by = \"analysis\"
  check = \"bench_width <= 600 mm\"
}

need N3 {
  must = \"unknown check var never passes silently\"
  given_by = \"assumed\"
  verified_by = \"analysis\"
  check = \"ghost_width <= 600 mm\"
}
";
    let report = check_needs(&design, &Source::new("spec.arql", spec)).expect("spec compiles");
    assert!(report.has_failures());
    assert_eq!(report.failed_count(), 3);
    assert!(matches!(report.needs[0].status, NeedStatus::Failed(_)));
    assert!(matches!(report.needs[1].status, NeedStatus::Failed(_)));
    assert!(matches!(report.needs[2].status, NeedStatus::Failed(_)));
}

#[test]
fn missing_or_unknown_or_idle_rule_never_silently_passes() {
    let design = bench_design(500, 1200);
    let spec = "\
arc 0.1.0

rule never_matches {
  for t in tube
  check t.d > 1 mm
}

need N1 {
  must = \"unknown rule reference fails\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"ghost_rule\"
}

need N2 {
  must = \"idle rule reference fails\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"never_matches\"
}

need N3 {
  must = \"missing rule field fails\"
  given_by = \"person\"
  verified_by = \"rule\"
}
";
    let report = check_needs(&design, &Source::new("spec.arql", spec)).expect("spec compiles");
    assert_eq!(report.failed_count(), 3);
    assert_eq!(
        report.needs[0].status,
        NeedStatus::Failed("unknown rule `ghost_rule`".to_owned())
    );
    assert_eq!(
        report.needs[1].status,
        NeedStatus::Failed("rule `never_matches` matched nothing".to_owned())
    );
    assert_eq!(
        report.needs[2].status,
        NeedStatus::Failed("missing rule reference".to_owned())
    );
}

#[test]
fn rule_in_separate_file_is_resolved_by_check_needs_all() {
    let design = bench_design(500, 1200);
    let rules = Source::new(
        "rules.arql",
        "arc 0.1.0\n\nrule force_is_reached {\n  for p in press\n  check p.force >= 1000 N\n}\n",
    );
    let spec = Source::new(
        "spec.arql",
        "arc 0.1.0\n\nneed N1 {\n  must = \"pushes with rated force\"\n  given_by = \"person\"\n  verified_by = \"rule\"\n  rule = \"force_is_reached\"\n}\n",
    );
    let report = check_needs_all(&design, &[&spec, &rules]).expect("spec compiles");
    assert_eq!(report.needs.len(), 1);
    assert_eq!(report.needs[0].status, NeedStatus::Satisfied);
}

#[test]
fn duplicate_need_ids_fail_to_compile() {
    let design = bench_design(500, 1200);
    let same_file = "\
arc 0.1.0

need N1 {
  must = \"first\"
  given_by = \"person\"
  verified_by = \"test\"
}

need N1 {
  must = \"second\"
  given_by = \"person\"
  verified_by = \"test\"
}
";
    let err = check_needs(&design, &Source::new("spec.arql", same_file))
        .expect_err("duplicate id must fail");
    assert!(
        err.iter()
            .any(|report| report.message.contains("duplicate need `N1`")),
        "{err:?}"
    );

    let first = Source::new(
        "a.arql",
        "arc 0.1.0\n\nneed N1 {\n  must = \"first\"\n  given_by = \"person\"\n  verified_by = \"test\"\n}\n",
    );
    let second = Source::new(
        "b.arql",
        "arc 0.1.0\n\nneed N1 {\n  must = \"second\"\n  given_by = \"person\"\n  verified_by = \"test\"\n}\n",
    );
    let err = check_needs_all(&design, &[&first, &second])
        .expect_err("cross-file duplicate id must fail");
    assert!(
        err.iter()
            .any(|report| report.message.contains("duplicate need `N1`")),
        "{err:?}"
    );
}

#[test]
fn missing_fields_and_invalid_enum_values_fail_to_compile() {
    let design = bench_design(500, 1200);
    let missing = "\
arc 0.1.0

need N1 {
  must = \"only must given\"
}
";
    let err = check_needs(&design, &Source::new("spec.arql", missing))
        .expect_err("missing required fields must fail");
    assert!(err.iter().any(|r| r.message.contains("missing `given_by`")));
    assert!(
        err.iter()
            .any(|r| r.message.contains("missing `verified_by`"))
    );

    let bad_enums = "\
arc 0.1.0

need N1 {
  must = \"bad origin\"
  given_by = \"rumor\"
  verified_by = \"guess\"
}

need N2 {
  must = \"empty source\"
  given_by = \"source: \"
  verified_by = \"test\"
}
";
    let err = check_needs(&design, &Source::new("spec.arql", bad_enums))
        .expect_err("invalid enum values must fail");
    assert!(
        err.iter().any(|r| r.message.contains("invalid `given_by`")),
        "{err:?}"
    );
    assert!(
        err.iter()
            .any(|r| r.message.contains("invalid `verified_by`")),
        "{err:?}"
    );
    assert!(err.iter().any(|r| r.message.contains("source:")), "{err:?}");
}

#[test]
fn markdown_traceability_projection_is_deterministic_and_complete() {
    let design = bench_design(500, 1200);
    let spec = "\
arc 0.1.0

rule force_is_reached {
  for p in press
  check p.force >= 1000 N
}

need N1 {
  must = \"pushes | holds rated force\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"force_is_reached\"
}

need N2 {
  must = \"fits on bench envelope\"
  given_by = \"assumed\"
  verified_by = \"analysis\"
}

need N3 {
  must = \"operator guard passes shop trial\"
  given_by = \"person\"
  verified_by = \"test\"
}
";
    let report = check_needs(&design, &Source::new("spec.arql", spec)).expect("spec compiles");
    let md = render_markdown(&report);
    let expected = "\
| Need | Must hold | Given by | Method | Status |
| --- | --- | --- | --- | --- |
| N1 | pushes \\| holds rated force | person | rule | satisfied |
| N2 | fits on bench envelope | assumed | analysis | open: unverified need |
| N3 | operator guard passes shop trial | person | test | pending physical test |

## Open

- **N2** (open: unverified need): fits on bench envelope
- **N3** (pending physical test): operator guard passes shop trial
";
    assert_eq!(md, expected);
    assert_eq!(render_markdown(&report), md);

    let all_pass = "\
arc 0.1.0

rule force_is_reached {
  for p in press
  check p.force >= 1000 N
}

need N1 {
  must = \"pushes with rated force\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"force_is_reached\"
}
";
    let report = check_needs(&design, &Source::new("spec.arql", all_pass)).expect("spec compiles");
    let md = render_markdown(&report);
    assert!(md.ends_with("## Open\n\nNone.\n"), "{md}");
}

#[test]
fn format_round_trip_and_evaluation_stay_fast() {
    let design = bench_design(500, 1200);
    let spec = "\
arc 0.1.0

rule force_is_reached {
  for p in press
  check p.force >= 1000 N
}

need N1 {
  must = \"pushes with rated force\"
  given_by = \"person\"
  verified_by = \"rule\"
  rule = \"force_is_reached\"
}

need N2 {
  must = \"fits on bench envelope\"
  given_by = \"assumed\"
  verified_by = \"analysis\"
  check = \"bench_width <= 600 mm\"
}
";
    let source = Source::new("spec.arql", spec);
    let formatted = format(&source);
    assert_eq!(formatted, spec);
    assert_eq!(format(&Source::new("spec.arql", &formatted)), spec);

    let started = Instant::now();
    let report = check_needs(&design, &source).expect("spec compiles");
    let elapsed = started.elapsed();
    assert_eq!(report.satisfied_count(), 2);
    assert!(elapsed.as_millis() < 50, "spec evaluation took {elapsed:?}");
}

#[test]
fn existing_std_and_example_arql_files_still_parse_cleanly() {
    let root = manifest_dir();
    let mut checked = 0;
    for dir in ["../../std/rules", "tests/parts"] {
        let folder = root.join(dir);
        for entry in fs::read_dir(&folder).expect("dir readable").flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "arql") {
                continue;
            }
            let text = fs::read_to_string(&path).expect("file readable");
            let name = path
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .unwrap_or("file.arql");
            let (file, reports) = parse(&Source::new(name, text));
            assert!(
                reports.is_empty(),
                "{}: {reports:?}",
                Path::new(dir).join(name).display()
            );
            assert!(!file.rules.is_empty(), "{name}");
            checked += 1;
        }
    }
    assert!(
        checked >= 5,
        "expected std/examples arql files, saw {checked}"
    );
}
