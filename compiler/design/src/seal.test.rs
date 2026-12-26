use std::collections::BTreeMap;

use super::{
    SealError, SealFile, SealViolation, seal_all, seal_parts, semantic_hash_part,
    semantic_hash_part_body, semantic_hashes, semantic_impact, semantic_impact_project,
    semantic_merge, verify_seals,
};

fn must_ok<T, E: std::fmt::Debug>(res: Result<T, E>) -> T {
    match res {
        Ok(val) => val,
        Err(err) => unreachable!("unexpected error in test: {err:?}"),
    }
}

#[test]
fn p21_semantic_hash_ignores_comments_whitespace_and_formatting() {
    let fmt_a = r#"arc 0.1.0

part gear_a {
  in teeth = 72
  in module = 5 mm
  in width = 50 mm
  let pitch_d = teeth * module
  let clearance = pitch_d + 2 mm
  opts = [1, 2, 3]
  cfg = { a = 1, b = 2 }
  check clearance > 10 mm, "must clear"
}
"#;

    let fmt_b = r#"arc 0.1.0


// redesigned comment header
part   gear_a   {
  // comment before inputs
  in width=50mm
  in teeth=72
  in module=5mm

  let clearance=pitch_d+2mm
  let pitch_d=teeth*module

  cfg={b=2,a=1,}
  opts=[1,2,3,]

  check clearance>10mm, "must clear"
}
"#;

    let hashes_a = must_ok(semantic_hashes(fmt_a));
    let hashes_b = must_ok(semantic_hashes(fmt_b));
    assert_eq!(hashes_a, hashes_b);
    let digest = hashes_a.get("gear_a").map(String::as_str).unwrap_or("");
    assert_eq!(digest.len(), 64);
    assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn p21_semantic_hash_detects_number_unit_operator_join_and_check_changes() {
    let base = r#"arc 0.1.0
part shaft {
  in d = 40 mm
  in len = 200 mm
  let area = d * len
  join a, b on c
  check area > 100 mm^2, "ok"
}
"#;
    let base_hash = must_ok(semantic_hashes(base));

    let num_edit = base.replace("40 mm", "40.1 mm");
    assert_ne!(must_ok(semantic_hashes(&num_edit)), base_hash);

    let unit_edit = base.replace("200 mm", "200 cm");
    assert_ne!(must_ok(semantic_hashes(&unit_edit)), base_hash);

    let op_edit = base.replace("d * len", "d + len");
    assert_ne!(must_ok(semantic_hashes(&op_edit)), base_hash);

    let join_edit = base.replace("join a, b on c", "join a, b in c");
    assert_ne!(must_ok(semantic_hashes(&join_edit)), base_hash);

    let check_edit = base.replace("area > 100 mm^2", "area >= 100 mm^2");
    assert_ne!(must_ok(semantic_hashes(&check_edit)), base_hash);
}

#[test]
fn p21_part_body_hash_matches_across_rename() {
    let src_a = "arc 0.1.0\npart gear_a {\n  in teeth = 72\n  in width = 50 mm\n}\n";
    let src_b = "arc 0.1.0\npart driven_gear {\n  in teeth = 72\n  in width = 50 mm\n}\n";
    let (file_a, rep_a) = arc_syntax::parse(&arc_syntax::Source::new("a.arcl", src_a));
    let (file_b, rep_b) = arc_syntax::parse(&arc_syntax::Source::new("b.arcl", src_b));
    assert!(rep_a.is_empty() && rep_b.is_empty());
    let (Some(pa), Some(pb)) = (file_a.parts.first(), file_b.parts.first()) else {
        unreachable!("missing parts");
    };
    assert_ne!(semantic_hash_part(pa), semantic_hash_part(pb));
    assert_eq!(semantic_hash_part_body(pa), semantic_hash_part_body(pb));
}

#[test]
fn p21_rejects_parse_errors() {
    let bad = "arc 0.1.0\npart broken { in = }\n";
    assert!(matches!(semantic_hashes(bad), Err(SealError::Parse(_))));
}

#[test]
fn p23_fv49_seal_passes_on_comments_and_fails_on_0_1mm_tamper() {
    let original = r#"arc 0.1.0
part housing {
  in bore_d = 80 mm
  in wall = 12 mm
  let outer_d = bore_d + 2 * wall
}
part lid {
  in thickness = 8 mm
}
"#;
    let seal = must_ok(seal_parts(original, &["housing"]));
    assert_eq!(seal.seals.len(), 1);
    assert!(matches!(
        seal_parts(original, &["nonexistent"]),
        Err(SealError::UnknownPart(name)) if name == "nonexistent"
    ));

    let commented = r#"arc 0.1.0
// updated documentation comment
part   housing  {
  // bore tolerance verified by team
  in wall=12mm
  in bore_d=80mm
  let outer_d=bore_d+2*wall
}
part lid {
  in thickness = 10 mm
}
"#;
    let ok_report = must_ok(verify_seals(commented, &seal));
    assert!(ok_report.is_ok());
    assert_eq!(ok_report.checked, 1);
    assert_eq!(ok_report.intact, vec!["housing"]);
    assert!(ok_report.violations.is_empty());

    let tampered = original.replace("80 mm", "80.1 mm");
    let bad_report = must_ok(verify_seals(&tampered, &seal));
    assert!(!bad_report.is_ok());
    assert_eq!(bad_report.violations.len(), 1);
    assert!(matches!(
        bad_report.violations.first(),
        Some(SealViolation::Tampered { part, expected, actual })
            if part == "housing" && expected != actual
    ));

    let deleted = "arc 0.1.0\npart lid {\n  in thickness = 8 mm\n}\n";
    let missing_report = must_ok(verify_seals(deleted, &seal));
    assert!(!missing_report.is_ok());
    assert!(matches!(
        missing_report.violations.first(),
        Some(SealViolation::Missing { part }) if part == "housing"
    ));
}

#[test]
fn p23_seal_file_toml_and_json_roundtrip() {
    let source = r#"arc 0.1.0
part pinion {
  in teeth = 24
}
part wheel {
  in teeth = 72
}
"#;
    let seal = must_ok(seal_all(source));
    assert_eq!(seal.seals.len(), 2);

    let toml = seal.to_toml();
    let parsed_toml = must_ok(SealFile::from_toml(&toml));
    assert_eq!(parsed_toml, seal);

    let json = must_ok(seal.to_json());
    let parsed_json = must_ok(SealFile::from_json(&json));
    assert_eq!(parsed_json, seal);

    let with_comment = format!("# seal lock\n{toml}\n");
    assert_eq!(must_ok(SealFile::from_toml(&with_comment)), seal);

    assert!(matches!(
        SealFile::from_toml("[seals]\npinion = \"not-a-hash\"\n"),
        Err(SealError::InvalidFormat(_))
    ));
    assert!(matches!(
        SealFile::from_toml(
            "[other]\npinion = \"0000000000000000000000000000000000000000000000000000000000000000\"\n"
        ),
        Err(SealError::InvalidFormat(_))
    ));
    assert!(matches!(
        SealFile::from_json("{\"seals\":{\"p\":\"abc\"}}"),
        Err(SealError::InvalidFormat(_))
    ));
}

#[test]
fn p25_semantic_merge_preserves_non_overlapping_field_edits() {
    let base = r#"arc 0.1.0
use std/gear

part gear_a {
  in teeth = 72
  in width = 50 mm
  in module = 5 mm
  check width > 10 mm, "wide enough"
}
"#;
    let ours = r#"arc 0.1.0
use std/gear

// branch A widens face width
part gear_a {
  in teeth = 72
  in width = 60 mm
  in module = 5 mm
  check width > 10 mm, "wide enough"
}
"#;
    let theirs = r#"arc 0.1.0
use std/gear

// branch B changes tooth count
part gear_a {
  in teeth = 92
  in width = 50 mm
  in module = 5 mm
  check width > 10 mm, "wide enough"
}
"#;

    let outcome = must_ok(semantic_merge(base, ours, theirs));
    assert!(outcome.is_clean(), "conflicts: {:?}", outcome.conflicts);
    assert!(outcome.renames.is_empty());
    let (file, reports) = arc_syntax::parse(&arc_syntax::Source::new("m.arcl", &outcome.merged));
    assert!(
        reports.is_empty(),
        "parse errors: {reports:?}\n{}",
        outcome.merged
    );
    assert_eq!(file.parts.len(), 1);
    assert!(outcome.merged.contains("teeth = 92"));
    assert!(outcome.merged.contains("width = 60 mm"));
    assert!(outcome.merged.contains("module = 5 mm"));
}

#[test]
fn p25_semantic_merge_preserves_part_rename_and_parameter_edit() {
    let base = r#"arc 0.1.0
part gear_a {
  in teeth = 72
  in width = 50 mm
}
"#;
    let ours = r#"arc 0.1.0
part driven_gear {
  in teeth = 72
  in width = 50 mm
}
"#;
    let theirs = r#"arc 0.1.0
part gear_a {
  in teeth = 92
  in width = 50 mm
}
"#;

    let outcome = must_ok(semantic_merge(base, ours, theirs));
    assert!(outcome.is_clean(), "conflicts: {:?}", outcome.conflicts);
    let mut expected_renames = BTreeMap::new();
    expected_renames.insert("gear_a".to_owned(), "driven_gear".to_owned());
    assert_eq!(outcome.renames, expected_renames);
    let (file, reports) = arc_syntax::parse(&arc_syntax::Source::new("m.arcl", &outcome.merged));
    assert!(
        reports.is_empty(),
        "parse errors: {reports:?}\n{}",
        outcome.merged
    );
    assert_eq!(file.parts.len(), 1);
    assert_eq!(
        file.parts.first().map(|p| p.name.text.as_str()),
        Some("driven_gear")
    );
    assert!(outcome.merged.contains("teeth = 92"));
    assert!(outcome.merged.contains("width = 50 mm"));
}

#[test]
fn p25_semantic_merge_flags_true_same_field_conflict() {
    let base = "arc 0.1.0\npart gear_a {\n  in teeth = 72\n  in width = 50 mm\n}\n";
    let ours = "arc 0.1.0\npart gear_a {\n  in teeth = 84\n  in width = 50 mm\n}\n";
    let theirs = "arc 0.1.0\npart gear_a {\n  in teeth = 92\n  in width = 50 mm\n}\n";

    let outcome = must_ok(semantic_merge(base, ours, theirs));
    assert!(!outcome.is_clean());
    assert_eq!(outcome.conflicts.len(), 1);
    let Some(conflict) = outcome.conflicts.first() else {
        unreachable!("expected conflict");
    };
    assert_eq!(conflict.part, "gear_a");
    assert_eq!(conflict.field, "teeth");
    assert_eq!(conflict.base.as_deref(), Some("in teeth = 72"));
    assert_eq!(conflict.ours.as_deref(), Some("in teeth = 84"));
    assert_eq!(conflict.theirs.as_deref(), Some("in teeth = 92"));
}

#[test]
fn p25_semantic_merge_handles_added_parts_and_checks() {
    let base = "arc 0.1.0\npart frame {\n  in span = 100 mm\n}\n";
    let ours = r#"arc 0.1.0
part frame {
  in span = 100 mm
  check span > 50 mm, "min span"
}
part brace {
  in t = 6 mm
}
"#;
    let theirs = r#"arc 0.1.0
part frame {
  in span = 100 mm
  check span < 500 mm, "max span"
}
part gusset {
  in t = 4 mm
}
"#;
    let outcome = must_ok(semantic_merge(base, ours, theirs));
    assert!(outcome.is_clean(), "conflicts: {:?}", outcome.conflicts);
    assert!(outcome.merged.contains("part brace"));
    assert!(outcome.merged.contains("part frame"));
    assert!(outcome.merged.contains("part gusset"));
    assert!(outcome.merged.contains("min span"));
    assert!(outcome.merged.contains("max span"));
}

#[test]
fn p26_impact_diff_ignores_formatting_and_tracks_transitive_dependents() {
    let old = r#"arc 0.1.0
part inner_pin {
  in d = 10 mm
}
part sleeve {
  pin = inner_pin { d = 10 mm }
  let od = inner_pin.d + 6 mm
}
part housing {
  slv = sleeve { }
  let bore = sleeve.od + 1 mm
}
part unrelated {
  in label = "ok"
}
"#;

    let reformatted = r#"arc 0.1.0
// only comments and spacing changed
part  inner_pin  {
  in d=10mm
}
part sleeve {
  let od=inner_pin.d+6mm
  pin=inner_pin{d=10mm,}
}
part housing {
  let bore=sleeve.od+1mm
  slv=sleeve{}
}
part unrelated {
  in label="ok"
}
"#;
    let zero_report = must_ok(semantic_impact(old, reformatted));
    assert!(!zero_report.has_impact());
    assert!(zero_report.added_parts.is_empty());
    assert!(zero_report.removed_parts.is_empty());
    assert!(zero_report.modified_parts.is_empty());
    assert!(zero_report.affected_transitive.is_empty());

    let modified = r#"arc 0.1.0
part inner_pin {
  in d = 12 mm
  let extra = d * 2
  check d >= 8 mm, "strong enough"
}
part sleeve {
  pin = inner_pin { d = 10 mm }
  let od = inner_pin.d + 6 mm
}
part housing {
  slv = sleeve { }
  let bore = sleeve.od + 1 mm
}
part unrelated {
  in label = "ok"
}
part new_cap {
  in t = 5 mm
}
"#;
    let report = must_ok(semantic_impact(old, modified));
    assert!(report.has_impact());
    assert_eq!(report.modified_parts, vec!["inner_pin"]);
    assert_eq!(report.added_parts, vec!["new_cap"]);
    assert!(report.removed_parts.is_empty());
    assert_eq!(report.affected_transitive, vec!["housing", "sleeve"]);
    assert!(!report.affected_transitive.contains(&"unrelated".to_owned()));

    let Some(detail) = report.details.get("inner_pin") else {
        unreachable!("missing inner_pin details");
    };
    assert_eq!(detail.changed_inputs, vec!["d"]);
    assert_eq!(detail.added_fields, vec!["extra"]);
    assert!(detail.removed_fields.is_empty());
    assert!(!detail.joins_changed);
    assert_eq!(detail.checks_added.len(), 1);
    assert!(detail.checks_removed.is_empty());
}

#[test]
fn p26_impact_diff_detects_join_and_check_changes_and_cycles() {
    let old = r#"arc 0.1.0
part alpha {
  in x = 1 mm
  join a, b on c
  check x > 0 mm, "pos"
}
part beta {
  let y = alpha.x
}
"#;
    let new = r#"arc 0.1.0
part alpha {
  in x = 1 mm
  join a, b in c
  check x > 1 mm, "gt1"
}
part beta {
  let y = alpha.x
}
"#;
    let report = must_ok(semantic_impact(old, new));
    assert_eq!(report.modified_parts, vec!["alpha"]);
    assert_eq!(report.affected_transitive, vec!["beta"]);
    let Some(detail) = report.details.get("alpha") else {
        unreachable!("missing alpha details");
    };
    assert!(detail.joins_changed);
    assert_eq!(detail.checks_added.len(), 1);
    assert_eq!(detail.checks_removed.len(), 1);
}

#[test]
fn g95_project_impact_propagates_across_use_imports_and_ignores_siblings() {
    let shaft_v1 = r#"arc 0.1.0
part shaft {
  in d = 40 mm
  check shaft_min: d >= 20 mm, "min shaft"
}
"#;
    let shaft_v2 = r#"arc 0.1.0
part shaft {
  in d = 44 mm
  check shaft_min: d >= 20 mm, "min shaft"
}
"#;
    let sub_assy = r#"arc 0.1.0
use ../parts/shaft
part rotor {
  main_shaft = shaft { d = 40 mm }
  let od = shaft.d + 20 mm
  check rotor_fit: od > 50 mm, "fits bore"
}
"#;
    let top_assy = r#"arc 0.1.0
use ./assy/sub
part drive {
  core = rotor { }
  cad = { sheets = [{ of = "core" }, { of = "unrelated_plate" }] }
}
"#;
    let sibling = r#"arc 0.1.0
part guard {
  in t = 3 mm
  cad = { sheets = [{ of = "shaft" }] }
}
"#;
    let rule = "check shaft_d:\n  shaft.d >= 20 mm\n";
    let contract_v1 = r#"{"version":1,"datums":[{"name":"A","part":"shaft"}]}"#;
    let contract_v1_reformatted =
        r#"{ "datums": [ { "part": "shaft", "name": "A" } ], "version": 1 }"#;

    let old = [
        ("parts/shaft.arcl", shaft_v1),
        ("assy/sub.arcl", sub_assy),
        ("main.arcl", top_assy),
        ("sibling.arcl", sibling),
        ("rules/check.arql", rule),
        ("contract.json", contract_v1),
    ];
    let reformatted = [
        (
            "parts/shaft.arcl",
            "arc 0.1.0\n// doc comment\npart  shaft {\n  in d=40mm\n  check shaft_min: d>=20mm, \"min shaft\"\n}\n",
        ),
        ("assy/sub.arcl", sub_assy),
        ("main.arcl", top_assy),
        ("sibling.arcl", sibling),
        ("rules/check.arql", rule),
        ("contract.json", contract_v1_reformatted),
    ];
    let zero = must_ok(semantic_impact_project(&old, &reformatted));
    assert!(!zero.has_impact());
    assert!(zero.modified_files.is_empty());
    assert!(zero.affected_files.is_empty());
    assert!(zero.affected_parts.is_empty());

    let new = [
        ("parts/shaft.arcl", shaft_v2),
        ("assy/sub.arcl", sub_assy),
        ("main.arcl", top_assy),
        ("sibling.arcl", sibling),
        ("rules/check.arql", rule),
        ("contract.json", contract_v1),
    ];
    let report = must_ok(semantic_impact_project(&old, &new));
    assert!(report.has_impact());
    assert_eq!(report.modified_files, vec!["parts/shaft.arcl"]);
    assert_eq!(report.affected_files, vec!["assy/sub.arcl", "main.arcl"]);
    assert_eq!(
        report.untouched_files,
        vec!["contract.json", "rules/check.arql", "sibling.arcl"]
    );
    assert_eq!(report.modified_parts, vec!["parts/shaft.arcl::shaft"]);
    assert_eq!(
        report.affected_parts,
        vec!["assy/sub.arcl::rotor", "main.arcl::drive"]
    );
    assert_eq!(report.affected_sheets, vec!["main.arcl::sheet:core"]);
    assert!(
        report
            .affected_checks
            .contains(&"parts/shaft.arcl::shaft:shaft_min".to_owned())
    );
    assert!(
        report
            .affected_checks
            .contains(&"assy/sub.arcl::rotor:rotor_fit".to_owned())
    );
    assert!(
        report
            .affected_checks
            .contains(&"rules/check.arql".to_owned())
    );
    let Some(detail) = report.part_details.get("parts/shaft.arcl::shaft") else {
        unreachable!("missing shaft detail");
    };
    assert_eq!(detail.changed_inputs, vec!["d"]);
    assert_eq!(
        report.file_dependency_graph.get("assy/sub.arcl"),
        Some(&vec!["parts/shaft.arcl".to_owned()])
    );
    assert_eq!(
        report.file_reverse_graph.get("parts/shaft.arcl"),
        Some(&vec!["assy/sub.arcl".to_owned()])
    );
}

#[test]
fn g95_project_impact_handles_const_changes_and_selective_imports() {
    let params_v1 = "arc 0.1.0\nexport let pitch = 5 mm\n";
    let params_v2 = "arc 0.1.0\nexport let pitch = 6 mm\n";
    let gear = "arc 0.1.0\nuse params\npart pinion {\n  in z = 20\n}\n";
    let box_part = "arc 0.1.0\npart cover {\n  in t = 4 mm\n}\n";

    let old = [
        ("params.arcl", params_v1),
        ("gear.arcl", gear),
        ("cover.arcl", box_part),
    ];
    let new = [
        ("params.arcl", params_v2),
        ("gear.arcl", gear),
        ("cover.arcl", box_part),
    ];
    let report = must_ok(semantic_impact_project(&old, &new));
    assert_eq!(report.modified_files, vec!["params.arcl"]);
    assert_eq!(report.affected_files, vec!["gear.arcl"]);
    assert_eq!(report.untouched_files, vec!["cover.arcl"]);
    assert_eq!(report.affected_parts, vec!["gear.arcl::pinion"]);

    let lib_v1 = "arc 0.1.0\npart bolt {\n  in d = 8 mm\n}\npart nut {\n  in d = 8 mm\n}\n";
    let lib_v2 = "arc 0.1.0\npart bolt {\n  in d = 8 mm\n}\npart nut {\n  in d = 10 mm\n}\n";
    let consumer = "arc 0.1.0\nuse lib { bolt }\npart frame {\n  b = bolt { }\n}\n";
    let sel_report = must_ok(semantic_impact_project(
        &[("lib.arcl", lib_v1), ("frame.arcl", consumer)],
        &[("lib.arcl", lib_v2), ("frame.arcl", consumer)],
    ));
    assert_eq!(sel_report.modified_parts, vec!["lib.arcl::nut"]);
    assert!(sel_report.affected_parts.is_empty());
    assert_eq!(sel_report.affected_files, vec!["frame.arcl"]);
}

#[test]
fn g95_project_impact_handles_import_cycles_and_file_add_remove() {
    let a_v1 = "arc 0.1.0\nuse b\npart pa {\n  in x = 1 mm\n}\n";
    let a_v2 = "arc 0.1.0\nuse b\npart pa {\n  in x = 2 mm\n}\n";
    let b = "arc 0.1.0\nuse a\npart pb {\n  in y = pa.x\n}\n";
    let extra = "arc 0.1.0\npart pc {\n  in z = 3 mm\n}\n";

    let report = must_ok(semantic_impact_project(
        &[("a.arcl", a_v1), ("b.arcl", b), ("old.arcl", extra)],
        &[("a.arcl", a_v2), ("b.arcl", b), ("new.arcl", extra)],
    ));
    assert_eq!(report.modified_files, vec!["a.arcl"]);
    assert_eq!(report.affected_files, vec!["b.arcl"]);
    assert_eq!(report.added_files, vec!["new.arcl"]);
    assert_eq!(report.removed_files, vec!["old.arcl"]);
    assert_eq!(report.affected_parts, vec!["b.arcl::pb"]);
    assert!(report.untouched_files.is_empty());
}

#[test]
fn semantic_hash_tracks_join_when_and_part_metadata() {
    let base = r#"arc 0.2.0
part housing {
  in x = 10 mm
  join a, b on c
}
"#;
    let base_hash = must_ok(semantic_hashes(base));

    let with_when = base.replace("join a, b on c", "when x > 5 mm {\n    join a, b on c\n  }");
    assert_ne!(must_ok(semantic_hashes(&with_when)), base_hash);

    let exported = base.replace("part housing", "export part housing");
    assert_ne!(must_ok(semantic_hashes(&exported)), base_hash);

    let with_impl = base.replace("part housing {", "part housing implements Base {");
    assert_ne!(must_ok(semantic_hashes(&with_impl)), base_hash);

    let with_default = base.replace("join a, b on c", "default x = 12 mm\n  join a, b on c");
    assert_ne!(must_ok(semantic_hashes(&with_default)), base_hash);

    let with_export = base.replace("join a, b on c", "export port = a.b\n  join a, b on c");
    assert_ne!(must_ok(semantic_hashes(&with_export)), base_hash);
}
