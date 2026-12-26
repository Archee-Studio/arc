use arc_syntax::{Source, parse};

use super::{LintCode, Severity, lint_file, lint_library};
use crate::library::Library;

fn run_file(src: &str) -> Vec<super::LintFinding> {
    let source = Source::new("sample.arcl", src);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    lint_file(&source, &file, &|_| None)
}

#[test]
fn undefined_name_in_false_when_and_if_and_uncalled_part() {
    let findings = run_file(
        r#"arc 0.1.0
part unused_helper {
  in d = 10 mm
  x = if(false, typo_val, d)
  when false {
    y = missng_var + 1 mm
  }
  body = cylinder { d = d, length = 20 mm }
}
part main {
  in diametr = 20 mm
  z = diamter + 5 mm
  body = cylinder { d = diametr, length = z }
}
"#,
    );
    let undef: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::UndefinedName)
        .collect();
    assert!(
        undef.iter().any(|f| f.message.contains("typo_val")),
        "{undef:?}"
    );
    assert!(
        undef.iter().any(|f| f.message.contains("missng_var")),
        "{undef:?}"
    );
    assert!(
        undef
            .iter()
            .any(|f| f.message.contains("diamter") && f.fix.contains("diametr")),
        "{undef:?}"
    );
}

#[test]
fn enum_validation_catches_bad_values_with_suggestions() {
    let findings = run_file(
        r#"arc 0.1.0
part main {
  body = block {
    length = 40 mm,
    width = 30 mm,
    height = 20 mm,
    view = "frnt",
    corners = ["uprght", "front bad"]
  }
  rib = block { length = 10 mm, width = 10 mm, height = 5 mm }
  join rib on body.top { facing = "ot" }
  cad = {
    kind = "machind",
    knurl = "dimond"
  }
}
"#,
    );
    let enums: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::InvalidEnum)
        .collect();
    assert!(
        enums
            .iter()
            .any(|f| f.message.contains("frnt") && f.fix.contains("front")),
        "{enums:?}"
    );
    assert!(
        enums
            .iter()
            .any(|f| f.message.contains("uprght") && f.fix.contains("upright")),
        "{enums:?}"
    );
    assert!(
        enums.iter().any(|f| f.message.contains("front bad")),
        "{enums:?}"
    );
    assert!(
        enums
            .iter()
            .any(|f| f.message.contains("ot") && f.fix.contains("out")),
        "{enums:?}"
    );
    assert!(
        enums
            .iter()
            .any(|f| f.message.contains("machind") && f.fix.contains("machined")),
        "{enums:?}"
    );
    assert!(
        enums
            .iter()
            .any(|f| f.message.contains("dimond") && f.fix.contains("diamond")),
        "{enums:?}"
    );
}

#[test]
fn material_validator_accepts_iso_and_vietnamese_and_warns_on_unknown() {
    let findings = run_file(
        r#"arc 0.1.0
part main {
  in mat1 = "GX15-32"
  in mat2 = "Thép C45"
  in mat3 = "40Cr"
  in mat4 = "CuSn10P"
  in mat5 = "NBR"
  in mat6 = "Gang"
  in mat7 = "Cao su"
  material = "Thép C45"
  let ok_gdt = { tolerance = "position", value = 0.2 mm, material = "most" }
  let bad = { material = "unobtanium_xyz" }
  let _use_all = [mat1, mat2, mat3, mat4, mat5, mat6, mat7, ok_gdt, bad]
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}
"#,
    );
    let mats: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::UnknownMaterial)
        .collect();
    assert_eq!(mats.len(), 1, "{mats:?}");
    assert!(mats[0].message.contains("unobtanium_xyz"), "{mats:?}");
    for valid in [
        "GX15-32",
        "GX15",
        "Thép C45",
        "40Cr",
        "C45",
        "CT3",
        "NBR",
        "CuSn10P",
        "Gang",
        "Cao su",
    ] {
        assert!(super::materials::is_known_material(valid), "{valid}");
    }
    assert!(!super::materials::is_known_material("unobtanium_xyz"));
}

#[test]
fn match_exhaustiveness_checks_closed_sets_and_wildcards() {
    let findings = run_file(
        r#"arc 0.1.0
part main {
  in f = "in"
  in flag = true
  a = match f { "in" => 1 mm, "out" => 2 mm }
  b = match f { "in" => 1 mm }
  c = match flag { true => 1 mm, false => 2 mm }
  d = match flag { true => 1 mm }
  e = match flag { true => 1 mm, _ => 2 mm }
  body = block { length = a + b + c + d + e, width = 10 mm, height = 10 mm }
}
"#,
    );
    let matches: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::NonExhaustiveMatch)
        .collect();
    assert_eq!(matches.len(), 2, "{matches:?}");
    assert!(
        matches.iter().any(|f| f.message.contains("\"out\"")),
        "{matches:?}"
    );
}

#[test]
fn static_refinement_flags_bad_default_and_override() {
    let findings = run_file(
        r#"arc 0.1.0
type CastWall = length where self >= 8 mm
part shell {
  in wall: CastWall = 5 mm
  body = block { length = wall, width = 20 mm, height = 10 mm }
}
part main {
  s = shell { wall = 4 mm }
  body = block { length = 20 mm, width = 20 mm, height = 10 mm }
  join s on body.top
}
"#,
    );
    let refs: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::RefinementViolation)
        .collect();
    assert_eq!(refs.len(), 2, "{refs:?}");
    assert!(
        refs.iter().all(|f| f.severity == Severity::Error),
        "{refs:?}"
    );
}

#[test]
fn shadowing_unused_let_unused_import_and_dead_when() {
    let helper_src = r#"arc 0.1.0
part shared_part {
  in w = 10 mm
  body = block { length = w, width = w, height = w }
}
"#;
    let unused_src = r#"arc 0.1.0
part never_used {
  body = block { length = 5 mm, width = 5 mm, height = 5 mm }
}
"#;
    let main_src = r#"arc 0.1.0
use ./helper
use ./unused
part shared_part {
  in w = 20 mm
  let w = 30 mm
  let dead_val = 42 mm
  let _ok_unused = 1 mm
  let signs = { w = "W" }
  when false {
    ghost = 99 mm
  }
  body = block { length = w, width = w, height = w }
}
"#;
    let (lib, reports) = Library::open("main.arcl", &|path| match path {
        "main.arcl" => Some(crate::library::Parsed::new(path, main_src)),
        "helper.arcl" => Some(crate::library::Parsed::new(path, helper_src)),
        "unused.arcl" => Some(crate::library::Parsed::new(path, unused_src)),
        _ => None,
    });
    assert_eq!(reports.len(), 2, "{reports:?}");
    let findings = lint_library(&lib);
    assert!(
        findings.iter().any(|f| f.code == LintCode::ShadowedBinding),
        "{findings:?}"
    );
    assert!(
        findings.iter().any(|f| f.code == LintCode::ShadowedImport),
        "{findings:?}"
    );
    assert!(
        findings.iter().any(|f| f.code == LintCode::UnusedImport),
        "{findings:?}"
    );
    assert!(
        findings
            .iter()
            .any(|f| f.code == LintCode::UnusedLet && f.message.contains("dead_val")),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.code == LintCode::UnusedLet && f.message.contains("_ok_unused")),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.code == LintCode::UnusedLet && f.message.contains("signs")),
        "{findings:?}"
    );
    assert!(
        findings.iter().any(|f| f.code == LintCode::DeadWhen),
        "{findings:?}"
    );
}

#[test]
fn warns_on_unused_knobs_of_non_root_parts() {
    let src = "\
arc 0.1.0
part sleeve(bore: length = 20 mm, unused_chamfer = 1 mm, _internal = 0 mm) {
  x = bore + unused_chamfer + _internal
}
part asm(root_default = 5 mm) {
  s = sleeve { bore = 30 mm }
  total = s.x + root_default
}
";
    let source = Source::new("knobs.arcl", src);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    let findings = lint_file(&source, &file, &|_| None);
    assert!(
        findings
            .iter()
            .any(|f| f.code == LintCode::UnusedKnob && f.message.contains("unused_chamfer")),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.code == LintCode::UnusedKnob && f.message.contains("bore")),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.code == LintCode::UnusedKnob && f.message.contains("_internal")),
        "{findings:?}"
    );
    assert!(
        !findings
            .iter()
            .any(|f| f.code == LintCode::UnusedKnob && f.message.contains("root_default")),
        "{findings:?}"
    );
}

#[test]
fn deprecated_fit_call_and_cut_flag_warn_without_flagging_modern_syntax() {
    let findings = run_file(
        r#"arc 0.1.0
part main {
  in d = 40 mm
  old_fit = fit(d, "H7")
  new_fit = d @ H7
  body = cylinder { d = old_fit + new_fit, length = 30 mm }
  old_bore = cylinder { d = 10 mm, length = 30 mm, cut = true }
  cut new_bore = cylinder { d = 8 mm, length = 30 mm }
  join old_bore on body.start
  join new_bore on body.start
}
"#,
    );
    let dep: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::DeprecatedSyntax)
        .collect();
    assert_eq!(dep.len(), 2, "{dep:?}");
    assert!(
        dep.iter()
            .any(|f| f.message.contains("fit(d, \"H7\")") && f.fix.contains("arc fmt --fix")),
        "{dep:?}"
    );
    assert!(
        dep.iter()
            .any(|f| f.message.contains("cut = true") && f.fix.contains("arc fmt --fix")),
        "{dep:?}"
    );
}

#[test]
fn hint_dict_schema_catches_typos_across_engines_without_false_positives() {
    let findings = run_file(
        r#"arc 0.1.0
part main {
  cad = {
    views = ["front"],
    kurl = "diamond",
    knurl = { kind = "diamond", pitch_bad = 1 mm }
  }
  cae = { safety_factor = 1.5, bad_cae = 1 }
  cam = { form = "through", bad_cam = 1 }
  cfd = { roughness_m = 0.001 mm, bad_cfd = 1 }
  dfm = { process = "drill", bad_dfm = 1 }
  dossier = { layout = "brief", bad_doc = 1 }
  mesh = { count = 12, bad_mesh = 1 }
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}
"#,
    );
    let unknown: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::UnknownHintKey)
        .collect();
    assert_eq!(unknown.len(), 8, "{unknown:?}");
    assert!(
        unknown
            .iter()
            .any(|f| f.message.contains("kurl") && f.fix.contains("knurl")),
        "{unknown:?}"
    );
    assert!(
        unknown.iter().any(|f| f.message.contains("pitch_bad")),
        "{unknown:?}"
    );
    for key in [
        "bad_cae", "bad_cam", "bad_cfd", "bad_dfm", "bad_doc", "bad_mesh",
    ] {
        assert!(
            unknown.iter().any(|f| f.message.contains(key)),
            "{key}: {unknown:?}"
        );
    }
}

#[test]
fn reserved_metadata_shadow_warns_for_let_and_solid_members_only() {
    let findings = run_file(
        r#"arc 0.1.0
part main {
  name = "Bracket"
  material = "C45"
  about = "valid metadata"
  let role = "shadow"
  code = block { length = 20 mm, width = 20 mm, height = 20 mm }
  let _use = role
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
  join code on body.top
}
"#,
    );
    let shadows: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::ReservedShadow)
        .collect();
    assert_eq!(shadows.len(), 2, "{shadows:?}");
    assert!(
        shadows.iter().any(|f| f.message.contains("role")),
        "{shadows:?}"
    );
    assert!(
        shadows.iter().any(|f| f.message.contains("code")),
        "{shadows:?}"
    );
}

#[test]
fn top_level_export_seal_and_let_across_files_are_value_names() {
    let defs_src = r#"arc 0.1.0
export seal wall = 10 mm
export let clearance = 2 mm
"#;
    let main_src = r#"arc 0.1.0
use ./defs
seal local_pad = 4 mm
let local_margin = 1 mm
part housing {
  total = wall + clearance + local_pad + local_margin
  body = block { length = total, width = wall * 2, height = wall }
  check total > wall
}
"#;
    let (lib, reports) = Library::open("main.arcl", &|path| match path {
        "main.arcl" => Some(crate::library::Parsed::new(path, main_src)),
        "defs.arcl" => Some(crate::library::Parsed::new(path, defs_src)),
        _ => None,
    });
    assert!(reports.is_empty(), "{reports:?}");
    let findings = lint_library(&lib);
    let undef: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::UndefinedName)
        .collect();
    assert!(undef.is_empty(), "{undef:?}");

    let single = run_file(
        r#"arc 0.1.0
export seal wall = 10 mm
export let gap = 1 mm
part p {
  body = block { length = wall + gap, width = wall, height = wall }
  check wall >= 8 mm
}
"#,
    );
    let single_undef: Vec<_> = single
        .iter()
        .filter(|f| f.code == LintCode::UndefinedName)
        .collect();
    assert!(single_undef.is_empty(), "{single_undef:?}");
}

#[test]
fn a_part_of_the_library_needs_no_use() {
    let findings = run_file(
        "arc 0.1.0\npart main {\n  b = taper_bearing { }\n  c = not_a_real_part { }\n  d = 2 * bolt\n}\n",
    );
    let undefined: Vec<&str> = findings
        .iter()
        .filter(|f| f.code == LintCode::UndefinedName)
        .map(|f| f.message.as_str())
        .collect();
    assert_eq!(undefined.len(), 2, "{undefined:?}");
    assert!(undefined[0].contains("not_a_real_part"), "{undefined:?}");
    assert!(undefined[1].contains("it is a part name"), "{undefined:?}");
}

#[test]
fn standard_refinement_types_and_static_citation_linter() {
    let findings = run_file(
        r#"arc 0.1.0
type FitStd = standard where self.domain == "fits"
type ModernTcvn = standard where self.body == "TCVN" and self.status == "active"
part gear_box {
  in fit_ok: FitStd = "TCVN 2244:1999"
  in fit_bad: FitStd = "TCVN 7585:2006"
  in mat_old: ModernTcvn = "TCVN 1659-75"
  cad = {
    standard = "TCVN 1659-75",
    defaults = { general = "ISO 2768-mK", basic_rack = "TCVN 2244:1999" }
  }
  dossier = {
    standards = ["TCVN 2244:1999", "NOPE 99999:2020"]
  }
  let _refs = [fit_ok, fit_bad, mat_old]
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}
"#,
    );
    let refine_errs: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::RefinementViolation)
        .collect();
    assert_eq!(refine_errs.len(), 2, "{refine_errs:?}");
    assert!(refine_errs.iter().any(|f| f.at.ends_with("fit_bad")));
    assert!(refine_errs.iter().any(|f| f.at.ends_with("mat_old")));

    let superseded: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::SupersededStandard)
        .collect();
    assert_eq!(superseded.len(), 1, "{superseded:?}");
    assert!(superseded[0].fix.contains("TCVN 1659:2008"));
    assert_eq!(superseded[0].severity, Severity::Warning);

    let mismatch: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::StandardDomainMismatch)
        .collect();
    assert_eq!(mismatch.len(), 1, "{mismatch:?}");
    assert!(mismatch[0].at.contains("basic_rack"));

    let unknown: Vec<_> = findings
        .iter()
        .filter(|f| f.code == LintCode::UnknownStandard)
        .collect();
    assert_eq!(unknown.len(), 1, "{unknown:?}");
    assert!(unknown[0].message.contains("NOPE 99999:2020"));

    let clean = run_file(
        r#"arc 0.1.0
part ok {
  cad = {
    standard = "TCVN",
    defaults = { general = "H14, h14, ±IT14/2", basic_rack = "TCVN 7585:2006" }
  }
  body = block { length = 20 mm, width = 20 mm, height = 20 mm }
}
"#,
    );
    assert!(
        clean.iter().all(|f| !matches!(
            f.code,
            LintCode::UnknownStandard
                | LintCode::StandardDomainMismatch
                | LintCode::SupersededStandard
        )),
        "{clean:?}"
    );
}

fn beside(name: &str) -> Option<String> {
    let text = match name {
        "calc/plan.arcl" => {
            "arc 0.1.0\nlet WALL = 9 mm\npart plan {\n  in d = 10 mm\n  r = d / 2\n}\npart spare {\n  in d = 10 mm\n  r = d / 2\n}\n"
        }
        _ => return None,
    };
    Some(text.to_owned())
}

fn undefined(name: &str, src: &str) -> Vec<String> {
    let source = Source::new(name, src);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    lint_file(&source, &file, &beside)
        .into_iter()
        .filter(|finding| finding.code == LintCode::UndefinedName)
        .map(|finding| finding.message)
        .collect()
}

#[test]
fn names_of_the_folder_are_known_and_a_misspelt_one_is_still_told() {
    let body = "part drive {\n  sums = plan { d = 20 mm }\n  r = sums.r\n}\n";
    for (name, import) in [
        ("drive.arcl", "use ./calc/plan"),
        ("drive.arcl", "use ./calc/plan { plan }"),
        ("calc/drive.arcl", "use ./plan"),
        ("parts/drive.arcl", "use ../calc/plan"),
    ] {
        let told = undefined(name, &format!("arc 0.1.0\n{import}\n{body}"));
        assert_eq!(told, Vec::<String>::new(), "{import}");
    }
    let named = "arc 0.1.0\nuse ./calc/plan as other\npart drive {\n  sums = other.plan { d = 20 mm }\n  r = sums.r + other.WALL\n}\n";
    assert_eq!(undefined("drive.arcl", named), Vec::<String>::new());
    let wrong = "arc 0.1.0\nuse ./calc/plan { spare }\npart drive {\n  a = plam\n  b = spare { d = 20 mm }\n}\n";
    let told = undefined("drive.arcl", wrong);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("`plam`"), "{told:?}");
}
