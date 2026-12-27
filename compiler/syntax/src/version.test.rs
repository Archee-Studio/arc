use super::{
    ArcVersion, COMPILER_VERSION, CURRENT_EDITION, DEFAULT_EDITION, Edition, SUPPORTED_MAX,
    SUPPORTED_MIN,
};

#[test]
fn parses_strict_semver_triples() {
    assert_eq!(ArcVersion::parse("0.1.0"), Some(ArcVersion::new(0, 1, 0)));
    assert_eq!(ArcVersion::parse("0.2.0"), Some(ArcVersion::new(0, 2, 0)));
    assert_eq!(
        "0.12.34".parse::<ArcVersion>(),
        Ok(ArcVersion::new(0, 12, 34))
    );
    assert_eq!(COMPILER_VERSION.to_string(), env!("CARGO_PKG_VERSION"));
    for invalid in [
        "",
        "0.2",
        "0.1.0-alpha",
        "0.1.0 extra",
        "01.0.0",
        "0.01.0",
        "0.1.01",
        "65536.0.0",
        "a.b.c",
    ] {
        assert_eq!(ArcVersion::parse(invalid), None, "{invalid}");
        assert!(invalid.parse::<ArcVersion>().is_err(), "{invalid}");
    }
}

#[test]
fn orders_and_checks_supported_window() {
    assert!(SUPPORTED_MIN < SUPPORTED_MAX);
    assert!(ArcVersion::new(0, 1, 0).is_supported());
    assert!(ArcVersion::new(0, 1, 9).is_supported());
    assert!(ArcVersion::new(0, 2, 0).is_supported());
    assert!(!ArcVersion::new(0, 0, 9).is_supported());
    assert!(!ArcVersion::new(0, 2, 1).is_supported());
    assert!(!ArcVersion::new(0, 99, 0).is_supported());
    assert!(!ArcVersion::new(1, 0, 0).is_supported());
    assert_eq!(ArcVersion::new(0, 2, 0).to_string(), "0.2.0");
}

#[test]
fn editions_map_versions_and_labels() {
    assert_eq!(DEFAULT_EDITION, Edition::V01);
    assert_eq!(CURRENT_EDITION, Edition::V02);
    assert_eq!(ArcVersion::new(0, 1, 0).edition(), Some(Edition::V01));
    assert_eq!(ArcVersion::new(0, 1, 9).edition(), Some(Edition::V01));
    assert_eq!(ArcVersion::new(0, 2, 0).edition(), Some(Edition::V02));
    assert_eq!(ArcVersion::new(0, 2, 1).edition(), None);
    assert_eq!(ArcVersion::new(1, 0, 0).edition(), None);
    assert_eq!(Edition::for_file(None), Edition::V01);
    assert_eq!(
        Edition::for_file(Some(ArcVersion::new(0, 1, 0))),
        Edition::V01
    );
    assert_eq!(
        Edition::for_file(Some(ArcVersion::new(0, 2, 0))),
        Edition::V02
    );
    assert_eq!(
        Edition::for_file(Some(ArcVersion::new(9, 0, 0))),
        Edition::V01
    );
    assert_eq!(Edition::V01.label(), "0.1");
    assert_eq!(Edition::V02.label(), "0.2");
    assert_eq!(Edition::V01.to_string(), "0.1");
    assert_eq!(Edition::V02.to_string(), "0.2");
    assert_eq!(Edition::V01.min_version(), ArcVersion::new(0, 1, 0));
    assert_eq!(Edition::V02.min_version(), ArcVersion::new(0, 2, 0));
}

#[test]
fn editions_expose_legacy_and_strict_flags() {
    assert!(Edition::V01.is_legacy());
    assert!(!Edition::V01.is_strict());
    assert!(Edition::V01.allows_implicit_export());
    assert!(!Edition::V01.requires_explicit_units());
    assert!(!Edition::V01.forbids_duplicate_imports());

    assert!(Edition::V02.is_strict());
    assert!(!Edition::V02.is_legacy());
    assert!(!Edition::V02.allows_implicit_export());
    assert!(Edition::V02.requires_explicit_units());
    assert!(Edition::V02.forbids_duplicate_imports());
}
