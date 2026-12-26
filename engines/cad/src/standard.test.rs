use super::{
    AdoptionRelation, CompatibilityKind, DecimalSep, FILES, FitError, FitKind, GeneralTol,
    HatchClass, Look, Margins, OilLevelStyle, ProfileId, Projection, READY, SchemaError,
    StandardEnv, StandardId, ThreadError, ToothMark, TorqueUnit, TypedFit, TypedThread, UnitSystem,
    check_compatibility, hatch_pattern_for, infer_env, infer_env_for_profile, named, ruled,
    suggest_profile, suggest_standard, validate_all_profiles, validate_profile,
    validate_raw_profile,
};
use arc_design::{Library, Value, design};

#[test]
fn every_standard_is_read_whole() {
    assert_eq!(READY.len(), FILES.len());
    let blocks = READY.values().filter(|cad| cad.field("corner").is_some());
    assert_eq!(blocks.count(), 1);
}

#[test]
fn standard_margins_match_registered_profiles() {
    let load = |std_name: &str| {
        let src =
            format!("arc 0.1.0\n\npart sample {{\n  cad = {{ standard = \"{std_name}\" }}\n}}\n");
        let lib = Library::load("test", &|_| Some(src.clone())).unwrap();
        let (found, _) = design(&lib, None).unwrap();
        let ruled_design = ruled(&found, &mut Vec::new());
        (
            Margins::read(&ruled_design.root),
            Look::read(&ruled_design.root, &mut Vec::new()).margins,
        )
    };
    let tcvn = Margins {
        left: 20.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    let din = Margins {
        left: 20.0,
        top: 10.0,
        right: 10.0,
        bottom: 10.0,
    };
    let gb = Margins {
        left: 25.0,
        top: 5.0,
        right: 5.0,
        bottom: 5.0,
    };
    for name in ["ISO", "ANSI", "ASME", "JIS", "BS", "KS"] {
        let (m, look_m) = load(name);
        assert_eq!(m, Margins::USUAL, "{name}");
        assert_eq!(look_m, Margins::USUAL, "{name}");
    }
    for name in ["TCVN", "GOST"] {
        let (m, look_m) = load(name);
        assert_eq!(m, tcvn, "{name}");
        assert_eq!(look_m, tcvn, "{name}");
    }
    for name in ["DIN", "IS", "NF"] {
        let (m, look_m) = load(name);
        assert_eq!(m, din, "{name}");
        assert_eq!(look_m, din, "{name}");
    }
    let (m, look_m) = load("GB");
    assert_eq!(m, gb, "GB");
    assert_eq!(look_m, gb, "GB");
}

#[test]
fn dxf_name_and_cut_or_phantom_layers_load_without_warnings() {
    use crate::flat::Ink;

    let src = "arc 0.1.0\n\npart sample {\n  cad = {\n    layers = {\n      outline = { name = \"OUT\", dxf_name = \"CUSTOM_OUT\", width = 0.5 mm }\n      cut = { dxf_name = \"SECTION_CUT\", color = 1, width = 0.7 mm }\n      phantom = { color = 6, width = 0.25 mm }\n    }\n  }\n}\n";
    let lib = Library::load("test", &|_| Some(src.to_owned())).unwrap();
    let (found, _) = design(&lib, None).unwrap();
    let mut wrong = Vec::new();
    let ruled_design = ruled(&found, &mut wrong);
    let look = Look::read(&ruled_design.root, &mut wrong);
    assert!(wrong.is_empty(), "{wrong:?}");
    assert_eq!(look.pen(Ink::Outline).name, "CUSTOM_OUT");
    assert_eq!(look.pen(Ink::Cut).name, "SECTION_CUT");
    assert_eq!(look.pen(Ink::Cut).color, 1);
    assert_eq!(look.pen(Ink::Phantom).name, "PHANTOM");
    assert_eq!(look.pen(Ink::Phantom).color, 6);
}

#[test]
fn all_twelve_arcl_profiles_validate_against_typed_schema() {
    let profiles = validate_all_profiles().unwrap();
    assert_eq!(profiles.len(), 12);
    for profile in &profiles {
        assert_eq!(profile.layers.len(), 8, "{}", profile.id);
        assert!(!profile.font.is_empty(), "{}", profile.id);
        assert!(!profile.basic_rack.is_empty(), "{}", profile.id);
        for (name, pen) in &profile.layers {
            assert!(pen.width_mm > 0.0, "{}.{name}", profile.id);
            assert!((1..=255).contains(&pen.color), "{}.{name}", profile.id);
            assert!(!pen.name.is_empty(), "{}.{name}", profile.id);
            assert!(!pen.line.is_empty(), "{}.{name}", profile.id);
        }
    }
    let tcvn = validate_profile("TCVN").unwrap();
    assert_eq!(tcvn.id, ProfileId::Tcvn);
    assert_eq!(tcvn.adoption, Some(AdoptionRelation::Idt));
    assert_eq!(tcvn.language, "vi");
    assert_eq!(tcvn.projection, Projection::First);
    assert_eq!(tcvn.decimal, DecimalSep::Comma);
    assert_eq!(tcvn.tooth_mark, ToothMark::TwoLine);
    assert_eq!(tcvn.oil_level, OilLevelStyle::Dashed);
    assert_eq!(tcvn.torque_unit, TorqueUnit::Nmm);
    assert_eq!(tcvn.general_tol, GeneralTol::TcvnIt14);
    assert_eq!(tcvn.basic_rack, "TCVN 2258-77");

    let ansi = validate_profile("ANSI").unwrap();
    assert_eq!(ansi.id, ProfileId::Ansi);
    assert_eq!(ansi.projection, Projection::Third);
    assert_eq!(ansi.general_tol, GeneralTol::AsmeY14_5);
    assert_eq!(ansi.torque_unit, TorqueUnit::LbfIn);
}

#[test]
fn typed_schema_rejects_unknown_keys_bad_units_and_bad_layers() {
    let bad_key = Value::Record(vec![("bogus_key".to_owned(), Value::Flag(true))]);
    assert!(matches!(
        validate_raw_profile("TEST", &bad_key),
        Err(SchemaError::UnknownKey { key, .. }) if key == "bogus_key"
    ));

    let bad_torque = Value::Record(vec![(
        "shafts".to_owned(),
        Value::Record(vec![(
            "units".to_owned(),
            Value::Record(vec![(
                "torque".to_owned(),
                Value::Text("kgf*cm".to_owned()),
            )]),
        )]),
    )]);
    assert!(matches!(
        validate_raw_profile("TEST", &bad_torque),
        Err(SchemaError::InvalidValue { key, .. }) if key == "cad.shafts.units.torque"
    ));

    let bad_layer = Value::Record(vec![(
        "layers".to_owned(),
        Value::Record(vec![(
            "mystery".to_owned(),
            Value::Record(vec![("color".to_owned(), Value::Flag(true))]),
        )]),
    )]);
    assert!(matches!(
        validate_raw_profile("TEST", &bad_layer),
        Err(SchemaError::UnknownKey { scope, key, .. })
            if scope == "cad.layers" && key == "mystery"
    ));

    assert!(matches!(
        validate_profile("NOPE"),
        Err(SchemaError::UnknownProfile(_))
    ));
}

#[test]
fn infer_env_matches_canonical_standards() {
    assert_eq!(
        infer_env(StandardId::Tcvn),
        StandardEnv {
            id: StandardId::Tcvn,
            language: "vi",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Comma,
            tooth_mark: ToothMark::TwoLine,
            oil_level: OilLevelStyle::Dashed,
            torque_unit: TorqueUnit::Nmm,
            general_tol: GeneralTol::TcvnIt14,
            basic_rack: "TCVN 2258-77",
        }
    );
    assert_eq!(
        infer_env(StandardId::Asme),
        StandardEnv {
            id: StandardId::Asme,
            language: "en",
            projection: Projection::Third,
            units: UnitSystem::Imperial,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::LbfIn,
            general_tol: GeneralTol::AsmeY14_5,
            basic_rack: "AGMA 201.02",
        }
    );
    assert_eq!(
        infer_env_for_profile(ProfileId::Ansi),
        infer_env(StandardId::Asme)
    );
    assert_eq!(
        infer_env(StandardId::Iso),
        StandardEnv {
            id: StandardId::Iso,
            language: "en",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Iso2768mK,
            basic_rack: "ISO 53",
        }
    );
    let din = infer_env(StandardId::Din);
    assert_eq!(din.language, "de");
    assert_eq!(din.projection, Projection::First);
    assert_eq!(din.decimal, DecimalSep::Comma);
    assert_eq!(din.basic_rack, "DIN 867");

    let jis = infer_env(StandardId::Jis);
    assert_eq!(jis.language, "ja");
    assert_eq!(jis.projection, Projection::Third);
    assert_eq!(jis.units, UnitSystem::Metric);
    assert_eq!(jis.decimal, DecimalSep::Dot);
    assert_eq!(jis.basic_rack, "JIS B 1701");

    let gost = infer_env(StandardId::Gost);
    assert_eq!(gost.language, "ru");
    assert_eq!(gost.projection, Projection::First);
    assert_eq!(gost.decimal, DecimalSep::Comma);
    assert_eq!(gost.oil_level, OilLevelStyle::Dashed);
    assert_eq!(gost.general_tol, GeneralTol::Gost30893);
    assert_eq!(gost.basic_rack, "GOST 13755");

    let gb = infer_env(StandardId::Gb);
    assert_eq!(gb.language, "zh");
    assert_eq!(gb.projection, Projection::First);
    assert_eq!(gb.units, UnitSystem::Metric);
    assert_eq!(gb.decimal, DecimalSep::Dot);
}

#[test]
fn from_str_and_named_suggest_closest_standard_on_typo() {
    assert_eq!("tcvn".parse::<StandardId>(), Ok(StandardId::Tcvn));
    assert_eq!("ANSI".parse::<ProfileId>(), Ok(ProfileId::Ansi));
    let err = "TCNV".parse::<StandardId>().unwrap_err();
    assert_eq!(err.suggestion, Some("TCVN"));
    assert_eq!(
        err.to_string(),
        "unknown standard \"TCNV\"; did you mean \"TCVN\"?"
    );
    assert_eq!(suggest_standard("TCNV"), Some("TCVN"));
    assert_eq!(suggest_standard("AMSE"), Some("ASME"));
    assert_eq!(suggest_profile("ANIS"), Some("ANSI"));
    assert_eq!(suggest_standard("ZZZZZZ"), None);

    let src = "arc 0.1.0\n\npart sample {\n  cad = { standard = \"TCNV\" }\n}\n";
    let lib = Library::load("test", &|_| Some(src.to_owned())).unwrap();
    let (found, _) = design(&lib, None).unwrap();
    let given = found.root.fact("cad").and_then(|c| c.field("standard"));
    let mut wrong = Vec::new();
    named(&found.root, given, &mut wrong);
    assert!(
        wrong
            .iter()
            .any(|msg| msg.contains("did you mean \"TCVN\"?")),
        "expected typo suggestion in {wrong:?}"
    );
}

#[test]
fn cross_standard_compatibility_flags_conflicts_and_idt() {
    let conflict = check_compatibility(StandardId::Tcvn, StandardId::Asme);
    assert_eq!(conflict.kind, CompatibilityKind::Conflict);
    let fields: Vec<&str> = conflict.issues.iter().map(|i| i.field).collect();
    assert!(fields.contains(&"units"));
    assert!(fields.contains(&"projection"));
    assert!(fields.contains(&"decimal"));
    assert!(fields.contains(&"torque_unit"));
    assert!(
        conflict
            .issues
            .iter()
            .all(|issue| !issue.fix.trim().is_empty())
    );

    let idt = check_compatibility(StandardId::Tcvn, StandardId::Iso);
    assert_eq!(idt.kind, CompatibilityKind::Compatible);
    assert_eq!(idt.adoption, Some(AdoptionRelation::Idt));
    assert!(idt.issues.is_empty());

    let same = check_compatibility(StandardId::Iso, StandardId::Iso);
    assert_eq!(same.kind, CompatibilityKind::Compatible);
    assert_eq!(same.adoption, Some(AdoptionRelation::Idt));

    let din_iso = check_compatibility(StandardId::Din, StandardId::Iso);
    assert_eq!(din_iso.kind, CompatibilityKind::Warning);
    assert_eq!(din_iso.adoption, Some(AdoptionRelation::Mod));
    assert!(din_iso.issues.iter().any(|i| i.field == "decimal"));
}

#[test]
fn typed_thread_parses_iso_261_and_rejects_invalid_sizes() {
    let m10 = TypedThread::parse("M10").unwrap();
    assert!((m10.nominal_mm - 10.0).abs() < 1e-9);
    assert!((m10.pitch_mm - 1.5).abs() < 1e-9);
    assert!(m10.coarse);
    assert!((m10.tap_drill_mm - 8.5).abs() < 1e-9);
    assert!((m10.minor_mm - (10.0 - 1.082_531_755 * 1.5)).abs() < 1e-6);
    assert!((m10.tensile_stress_area_mm2 - 58.0).abs() < 0.1);

    let m12 = TypedThread::parse("M12x1.75").unwrap();
    assert!((m12.nominal_mm - 12.0).abs() < 1e-9);
    assert!((m12.pitch_mm - 1.75).abs() < 1e-9);
    assert!(m12.coarse);
    assert!((m12.tap_drill_mm - 10.2).abs() < 1e-9);
    assert!((m12.tensile_stress_area_mm2 - 84.3).abs() < 0.1);

    let m12_fine = TypedThread::parse("M12x1.25").unwrap();
    assert!(!m12_fine.coarse);
    assert!((m12_fine.pitch_mm - 1.25).abs() < 1e-9);

    assert!(matches!(
        TypedThread::parse("M13"),
        Err(ThreadError::NonStandardNominal(_))
    ));
    assert!(matches!(
        TypedThread::parse("M10x12"),
        Err(ThreadError::InvalidPitch(_))
    ));
    assert!(matches!(
        TypedThread::parse("10mm"),
        Err(ThreadError::InvalidFormat(_))
    ));
}

#[test]
fn typed_fit_resolves_iso_286_and_rejects_typos() {
    let trans = TypedFit::parse("H7/k6").unwrap().resolve(40.0).unwrap();
    assert_eq!(trans.kind, Some(FitKind::Transition));
    let h = trans.hole.unwrap();
    let s = trans.journal.unwrap();
    assert!((h.upper_um - 25.0).abs() < 1e-9 && h.lower_um.abs() < 1e-9);
    assert!((s.upper_um - 18.0).abs() < 1e-9 && (s.lower_um - 2.0).abs() < 1e-9);
    assert!((trans.min_clearance_um.unwrap() - (-18.0)).abs() < 1e-9);
    assert!((trans.max_clearance_um.unwrap() - 23.0).abs() < 1e-9);

    let clear = TypedFit::parse("H7/g6").unwrap().resolve(40.0).unwrap();
    assert_eq!(clear.kind, Some(FitKind::Clearance));
    assert!(clear.min_clearance_um.unwrap() > 0.0);

    let press = TypedFit::parse("H7/p6").unwrap().resolve(40.0).unwrap();
    assert_eq!(press.kind, Some(FitKind::Interference));
    assert!(press.max_clearance_um.unwrap() < 0.0);

    let single = TypedFit::parse("H7").unwrap().resolve(40.0).unwrap();
    assert_eq!(single.kind, None);
    assert_eq!(single.journal, None);
    assert!((single.hole.unwrap().upper_um - 25.0).abs() < 1e-9);

    assert!(matches!(
        TypedFit::parse("H7/k66"),
        Err(FitError::UnknownClass(_))
    ));
    assert!(matches!(
        TypedFit::parse("k6/H7"),
        Err(FitError::InvalidFormat(_))
    ));
    assert!(matches!(
        TypedFit::parse("H7").unwrap().resolve(501.0),
        Err(FitError::OutOfRange(_))
    ));
}

#[test]
fn hatch_pattern_maps_iso_128_material_classes() {
    let cases = [
        ("steel", HatchClass::Steel, "ANSI31"),
        ("Cast Iron", HatchClass::Steel, "ANSI31"),
        ("S45C", HatchClass::Steel, "ANSI31"),
        ("custom steel", HatchClass::Steel, "ANSI31"),
        ("aluminum", HatchClass::Aluminum, "ANSI32"),
        ("AL 6061-T6", HatchClass::Aluminum, "ANSI32"),
        ("light alloy", HatchClass::Aluminum, "ANSI32"),
        ("bronze", HatchClass::Copper, "ANSI33"),
        ("Brass", HatchClass::Copper, "ANSI33"),
        ("copper", HatchClass::Copper, "ANSI33"),
        ("natural rubber", HatchClass::Elastomer, "ANSI37"),
        ("NBR", HatchClass::Elastomer, "ANSI37"),
        ("plastic", HatchClass::Elastomer, "ANSI37"),
        ("insulation", HatchClass::Composite, "ANSI38"),
        ("wood", HatchClass::Composite, "ANSI38"),
        ("CFRP composite", HatchClass::Composite, "ANSI38"),
        ("concrete", HatchClass::Concrete, "AR-CONC"),
        ("glass", HatchClass::Glass, "ANSI36"),
    ];
    for (material, expected_class, expected_pattern) in cases {
        assert_eq!(
            HatchClass::for_material(material),
            expected_class,
            "{material}"
        );
        assert_eq!(hatch_pattern_for(material), expected_pattern, "{material}");
    }
}
