use arc_syntax::{Source, parse};

use super::{
    Capability, Effect, StandardId, discharge_effects, discharge_file, infer_effects,
    infer_effects_file,
};
use crate::library::Library;

#[test]
fn infers_all_engineering_effects_with_provenance_spans() {
    let src = r#"arc 0.1.0
part gearbox {
  material = "GX15-32"
  in draft = 2 deg
  in speed = 1500 rpm
  in temp_max = 80 degC
  in bore = 40 mm +- 0.02 mm
  cad = { medium = "oil", kind = "cast" }
  brg = taper_bearing { }
  cap_bolt = bolt { thread = "M8" }
  shaft_seal = oil_seal { }
  body = block { length = bore, width = 80 mm, height = 60 mm }
}
"#;
    let source = Source::new("gearbox.arcl", src);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    let tags = infer_effects_file(&source, &file);

    for expected in Effect::ALL {
        let tag = tags
            .iter()
            .find(|t| t.part == "gearbox" && t.effect == expected)
            .unwrap_or_else(|| panic!("missing {expected:?} in {tags:?}"));
        assert_eq!(tag.provenance.file, "gearbox.arcl");
        assert!(tag.provenance.line >= 2, "{tag:?}");
        assert!(
            tag.provenance.span_end > tag.provenance.span_start,
            "{tag:?}"
        );
    }

    let cast = tags.iter().find(|t| t.effect == Effect::Cast).unwrap();
    assert!(cast.capabilities.contains(&Capability::MaterialCatalog));
    assert!(
        cast.capabilities
            .contains(&Capability::Standard(StandardId::Iso))
    );
    assert!(cast.capabilities.contains(&Capability::ToleranceStack));
}

#[test]
fn discharges_covered_effects_and_flags_unhandled_with_machine_fix() {
    let src = r#"arc 0.1.0
part housing {
  material = "GX15"
  in wall = 10 mm
  cad = { medium = "oil" }
  brg = taper_bearing { }
  body = block { length = 100 mm, width = 80 mm, height = 60 mm }
  check cast_wall: wall >= 6 mm
}
"#;
    let source = Source::new("housing.arcl", src);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    let report = discharge_file(&source, &file);

    assert!(
        report
            .discharged
            .iter()
            .any(|d| d.effect == Effect::Cast && d.handler == "cast_wall"),
        "{report:?}"
    );
    let lube = report
        .unhandled
        .iter()
        .find(|u| u.effect == Effect::Lubricated)
        .expect("lubricated should be unhandled");
    assert!(lube.fix.contains("oil"), "{lube:?}");
    let mfix = lube.machine_fix.as_ref().expect("machine fix expected");
    assert_eq!(mfix.file, "housing.arcl");
    assert_eq!(mfix.start, mfix.end);
    assert!(mfix.replacement.contains("check "), "{mfix:?}");

    let mut patched = src.to_owned();
    patched.replace_range(mfix.start..mfix.end, &mfix.replacement);
    let (_, after_reports) = parse(&Source::new("housing.arcl", patched));
    assert!(after_reports.is_empty(), "{after_reports:?}");

    assert!(
        report
            .unhandled
            .iter()
            .any(|u| u.effect == Effect::Rotating),
        "{report:?}"
    );
}

#[test]
fn discharge_accepts_external_proof_handlers() {
    let src = r#"arc 0.1.0
part shaft {
  in rpm = 1200 rpm
  material = "C45"
  body = cylinder { d = 30 mm, length = 80 mm }
}
"#;
    let source = Source::new("shaft.arcl", src);
    let (file, reports) = parse(&source);
    assert!(reports.is_empty(), "{reports:?}");
    let tags = infer_effects_file(&source, &file);
    let proofs = vec![super::discharge::CheckRef {
        part: "shaft".to_owned(),
        name: "bearing_life_proof".to_owned(),
        text: "l10 bearing life verified".to_owned(),
    }];
    let report = discharge_effects(&tags, &[], &proofs, &[]);
    assert!(
        report
            .discharged
            .iter()
            .any(|d| d.effect == Effect::Rotating && d.handler == "bearing_life_proof"),
        "{report:?}"
    );
}

#[test]
fn infers_effects_from_solved_design() {
    let src = r#"arc 0.1.0
part casing {
  material = "GX15-32"
  in wall = 10 mm
  cad = { medium = "oil" }
  body = block { length = 80 mm, width = 60 mm, height = wall }
  check wall >= 6 mm
}
"#;
    let lib = Library::load("casing.arcl", &|name| {
        (name == "casing.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let (design, _) = crate::design(&lib, None).unwrap();
    let tags = infer_effects(&design);
    assert!(tags.iter().any(|t| t.effect == Effect::Cast), "{tags:?}");
    assert!(
        tags.iter().any(|t| t.effect == Effect::Lubricated),
        "{tags:?}"
    );
}

#[test]
fn sibling_check_does_not_discharge_unhandled_cast_effect() {
    let src = r#"arc 0.1.0
part housing {
  material = "GX15-32"
  body = block { length = 60 mm, width = 40 mm, height = 30 mm }
  check wall_ok: 10 mm >= 6 mm
}
part cover {
  material = "GX15-32"
  body = block { length = 60 mm, width = 40 mm, height = 10 mm }
}
part gearbox {
  h = housing {}
  c = cover {}
  join c on h
}
"#;
    let lib = Library::load("gearbox.arcl", &|name| {
        (name == "gearbox.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let (design, _) = crate::design(&lib, Some("gearbox")).unwrap();
    let tags = infer_effects(&design);
    let report = super::discharge::discharge_design(&tags, &design, &[]);
    assert!(
        report
            .discharged
            .iter()
            .any(|d| d.part == "gearbox.h" && d.effect == Effect::Cast),
        "{report:?}"
    );
    assert!(
        report
            .unhandled
            .iter()
            .any(|u| u.part == "gearbox.c" && u.effect == Effect::Cast),
        "{report:?}"
    );
}
