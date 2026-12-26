use super::{PackageId, Semver, SemverReq};

#[test]
fn parses_and_validates_package_ids() {
    let at = PackageId::parse("@acme/frame-v2").unwrap();
    assert_eq!(at.owner, "acme");
    assert_eq!(at.slug, "frame-v2");
    assert_eq!(at.to_string(), "@acme/frame-v2");

    let bare = PackageId::parse("team_1/part_a").unwrap();
    assert_eq!(bare.to_string(), "@team_1/part_a");

    for bad in [
        "",
        "no-slash",
        "@owner/",
        "/slug",
        "@a/b/c",
        "@../escape",
        "@owner/..",
        "@Upper/slug",
        "@owner/bad.slug",
        "@owner/bad slug",
    ] {
        assert!(PackageId::parse(bad).is_err(), "expected error for `{bad}`");
    }

    let too_long = format!("@owner/{}", "a".repeat(65));
    assert!(PackageId::parse(&too_long).is_err());
}

#[test]
fn parses_and_orders_semver() {
    let a = Semver::parse("0.2.3").unwrap();
    let b = Semver::parse("0.2.10").unwrap();
    let c = Semver::parse("1.0.0").unwrap();
    assert!(a < b && b < c);
    assert_eq!(b.to_string(), "0.2.10");

    for bad in ["", "1", "1.2", "1.2.3.4", "01.2.3", "1.2.x", "-1.0.0"] {
        assert!(Semver::parse(bad).is_err(), "expected error for `{bad}`");
    }
}

#[test]
fn matches_semver_requirements() {
    let v = |s| Semver::parse(s).unwrap();

    let caret = SemverReq::parse("^1.2.3").unwrap();
    assert!(caret.matches(&v("1.2.3")));
    assert!(caret.matches(&v("1.9.0")));
    assert!(!caret.matches(&v("1.2.2")));
    assert!(!caret.matches(&v("2.0.0")));

    let caret_zero = SemverReq::parse("^0.2.3").unwrap();
    assert!(caret_zero.matches(&v("0.2.3")));
    assert!(caret_zero.matches(&v("0.2.9")));
    assert!(!caret_zero.matches(&v("0.3.0")));

    let caret_patch = SemverReq::parse("^0.0.3").unwrap();
    assert!(caret_patch.matches(&v("0.0.3")));
    assert!(!caret_patch.matches(&v("0.0.4")));

    let tilde = SemverReq::parse("~1.2.3").unwrap();
    assert!(tilde.matches(&v("1.2.3")));
    assert!(tilde.matches(&v("1.2.8")));
    assert!(!tilde.matches(&v("1.3.0")));

    let range = SemverReq::parse(">=1.0.0, <2.0.0").unwrap();
    assert!(range.matches(&v("1.0.0")));
    assert!(range.matches(&v("1.5.2")));
    assert!(!range.matches(&v("0.9.9")));
    assert!(!range.matches(&v("2.0.0")));

    let exact = SemverReq::parse("=1.4.2").unwrap();
    assert!(exact.matches(&v("1.4.2")));
    assert!(!exact.matches(&v("1.4.3")));

    let bare_exact = SemverReq::parse("1.4.2").unwrap();
    assert!(bare_exact.matches(&v("1.4.2")));
    assert!(!bare_exact.matches(&v("1.4.3")));

    for bad in [
        "",
        "^",
        ">=1.0.0, ",
        "1.2.3.4",
        "01.0.0",
        "^*",
        ">=*",
        "1.*.0",
    ] {
        assert!(SemverReq::parse(bad).is_err(), "expected error for `{bad}`");
    }
}

#[test]
fn matches_semver_wildcards_and_max_bounds() {
    let v = |s| Semver::parse(s).unwrap();

    let star = SemverReq::parse("*").unwrap();
    assert!(star.matches(&v("0.0.0")));
    assert!(star.matches(&v("9.8.7")));
    let major_wild = SemverReq::parse("1.*").unwrap();
    assert!(major_wild.matches(&v("1.0.0")));
    assert!(major_wild.matches(&v("1.9.9")));
    assert!(!major_wild.matches(&v("2.0.0")));
    let minor_wild = SemverReq::parse("1.2.*").unwrap();
    assert!(minor_wild.matches(&v("1.2.0")));
    assert!(minor_wild.matches(&v("1.2.9")));
    assert!(!minor_wild.matches(&v("1.3.0")));

    let max = u64::MAX;
    let caret_max = SemverReq::parse(&format!("^{max}.0.0")).unwrap();
    assert!(caret_max.matches(&Semver::new(max, 0, 0)));
    assert!(caret_max.matches(&Semver::new(max, 1, 2)));
    let caret_minor_max = SemverReq::parse(&format!("^0.{max}.0")).unwrap();
    assert!(caret_minor_max.matches(&Semver::new(0, max, 0)));
    assert!(caret_minor_max.matches(&Semver::new(0, max, 5)));
    let caret_patch_max = SemverReq::parse(&format!("^0.0.{max}")).unwrap();
    assert!(caret_patch_max.matches(&Semver::new(0, 0, max)));
    let tilde_max = SemverReq::parse(&format!("~{max}")).unwrap();
    assert!(tilde_max.matches(&Semver::new(max, 0, 0)));
    let tilde_minor_max = SemverReq::parse(&format!("~0.{max}.0")).unwrap();
    assert!(tilde_minor_max.matches(&Semver::new(0, max, 0)));
    assert!(!tilde_minor_max.matches(&Semver::new(1, 0, 0)));
}

#[test]
fn rejects_duplicate_keys_and_duplicate_dep_packages() {
    let input = "[project]\nname = \"dup\"\n\n[[deps]]\npackage = \"@acme/a\"\npackage = \"@acme/b\"\nreq = \"^1.0.0\"\n";
    assert!(crate::folder::manifest::Manifest::parse(input).is_err());

    let err = crate::folder::manifest::Manifest::parse(
        "[project]\nname = \"multi\"\n\n[[deps]]\npackage = \"@acme/a\"\nreq = \"^1.0.0\"\n\n[[deps]]\npackage = \"acme/a\"\nreq = \"^1.1.0\"\n",
    )
    .unwrap_err();
    assert!(err.to_string().contains("unique package"), "{err}");
}

#[test]
fn validates_canonicalizes_and_dedups_locked_deps() {
    let sha = "A".repeat(64);
    let base = format!(
        "arc_version = \"0.1.0\"\n\n[standard]\nprofile = \"ISO\"\nhash = \"{}\"\n",
        "0".repeat(64)
    );
    let ok_lock = format!(
        "{base}\n[[deps]]\npackage = \"acme/frame\"\nversion = \"1.2.3\"\nresolved = \"https://r/a\"\nsha256 = \"{sha}\"\n"
    );
    let parsed = crate::folder::lock::Lockfile::parse(&ok_lock).unwrap();
    assert_eq!(parsed.deps[0].package, "@acme/frame");
    assert_eq!(parsed.deps[0].sha256, "a".repeat(64));

    for bad_dep in [
        "package = \"../escape\"\nversion = \"1.0.0\"\nresolved = \"https://r/a\"\nsha256 = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"",
        "package = \"@acme/a\"\nversion = \"latest\"\nresolved = \"https://r/a\"\nsha256 = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"",
        "package = \"@acme/a\"\nversion = \"1.0.0\"\nresolved = \"https://r/a\"\nsha256 = \"not-hex\"",
    ] {
        let doc = format!("{base}\n[[deps]]\n{bad_dep}\n");
        assert!(
            crate::folder::lock::Lockfile::parse(&doc).is_err(),
            "expected error for:\n{bad_dep}"
        );
    }

    let dup_lock = format!(
        "{base}\n[[deps]]\npackage = \"@acme/a\"\nversion = \"1.0.0\"\nresolved = \"https://r/1\"\nsha256 = \"{}\"\n\n[[deps]]\npackage = \"acme/a\"\nversion = \"1.0.1\"\nresolved = \"https://r/2\"\nsha256 = \"{}\"\n",
        "a".repeat(64),
        "b".repeat(64)
    );
    let err = crate::folder::lock::Lockfile::parse(&dup_lock).unwrap_err();
    assert!(err.to_string().contains("duplicate"), "{err}");
}
