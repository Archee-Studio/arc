#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};

use arc_cad::{
    AdoptionRelation, Evidence, InferTier, StandardId, StandardProvenance, registered_profiles,
    resolve_chain, resolve_profile, resolve_standard,
};
use arc_design::{Library, design};

const CORE_FACETS: [&str; 6] = ["numbers", "margins", "font", "style", "layers", "defaults"];

const FORBIDDEN_BRANCHES: [&str; 11] = [
    "tcvn(", "gost(", "ansi(", "din(", "jis(", "asme(", "gb(", "bs(", "ks(", "is(", "nf(",
];

fn walk_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_rs(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

fn load_design(cad: &str) -> arc_design::Design {
    let body = if cad.is_empty() {
        "arc 0.1.0\n\npart sample {}\n".to_owned()
    } else {
        format!("arc 0.1.0\n\npart sample {{\n  cad = {{ {cad} }}\n}}\n")
    };
    let lib = Library::load("sample.arcl", &|_| Some(body.clone())).unwrap();
    let (found, _) = design(&lib, None).unwrap();
    found
}

#[test]
fn every_registered_profile_resolves_through_iso_with_core_facets() {
    let profiles = registered_profiles();
    assert_eq!(
        profiles,
        vec![
            "ISO", "DIN", "TCVN", "GOST", "ASME", "JIS", "GB", "BS", "KS", "IS", "NF", "ANSI",
        ]
    );
    let expected_adoptions = [
        ("DIN", AdoptionRelation::Mod),
        ("TCVN", AdoptionRelation::Idt),
        ("GOST", AdoptionRelation::Mod),
        ("ASME", AdoptionRelation::Cor),
        ("JIS", AdoptionRelation::Cor),
        ("GB", AdoptionRelation::Mod),
        ("BS", AdoptionRelation::Idt),
        ("KS", AdoptionRelation::Cor),
        ("IS", AdoptionRelation::Idt),
        ("NF", AdoptionRelation::Idt),
        ("ANSI", AdoptionRelation::Idt),
    ];
    for name in profiles {
        let chain = resolve_chain(name).unwrap();
        assert_eq!(chain.first().copied(), Some("ISO"), "{name}");
        assert_eq!(chain.last().copied(), Some(name), "{name}");
        let resolved = resolve_profile(name).unwrap();
        for facet in CORE_FACETS {
            assert!(
                resolved.field(facet).is_some(),
                "profile {name} missing core facet `{facet}`"
            );
        }
        if name != "ISO" {
            let adoption = resolved
                .field("adoption")
                .and_then(arc_design::Value::text)
                .and_then(AdoptionRelation::parse);
            let want = expected_adoptions
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, rel)| *rel);
            assert_eq!(adoption, want, "profile {name} adoption mismatch");
        }
    }
}

fn has_branch(text: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = text[start..].find(needle) {
        let abs = start + pos;
        let before = text[..abs].chars().next_back();
        if !before.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
            return true;
        }
        start = abs + needle.len();
    }
    false
}

#[test]
fn sheet_code_contains_no_standard_name_branches() {
    let sheet_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/sheet");
    let mut files = Vec::new();
    walk_rs(&sheet_dir, &mut files);
    assert!(!files.is_empty());
    for path in files {
        if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".test.rs"))
            || path.components().any(|part| part.as_os_str() == "tests")
        {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);
        let lower = prod.to_ascii_lowercase();
        for needle in FORBIDDEN_BRANCHES {
            assert!(
                !has_branch(&lower, needle),
                "{} contains hardcoded standard branch `{needle}`",
                path.display()
            );
        }
    }
}

#[test]
fn standard_seam_uses_no_regex_or_nlp() {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    for rel in ["standard.rs", "standard/infer.rs"] {
        let text = fs::read_to_string(base.join(rel)).unwrap();
        let prod = text.split("#[cfg(test)]").next().unwrap_or(&text);
        let lower = prod.to_ascii_lowercase();
        for banned in ["regex", "unicode_script", "natural_language"] {
            assert!(!lower.contains(banned), "{rel} contains `{banned}`");
        }
    }
}

#[test]
fn resolve_reports_provenance_and_base_chain() {
    let empty = load_design("");
    assert_eq!(
        resolve_standard(&empty.root),
        StandardProvenance {
            standard: StandardId::Iso,
            tier: InferTier::Fallback,
            evidence: Evidence::GlobalDefault,
            base_chain: vec![StandardId::Iso],
        }
    );

    let ansi = load_design("sheet = \"ANSI D\"");
    assert_eq!(
        resolve_standard(&ansi.root),
        StandardProvenance {
            standard: StandardId::Asme,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::PaperSeries(arc_cad::PaperKind::Ansi),
            base_chain: vec![StandardId::Iso, StandardId::Asme],
        }
    );

    let tcvn = load_design("standard = \"TCVN\"");
    assert_eq!(
        resolve_standard(&tcvn.root),
        StandardProvenance {
            standard: StandardId::Tcvn,
            tier: InferTier::ProjectProfile,
            evidence: Evidence::ExplicitConfig,
            base_chain: vec![StandardId::Iso, StandardId::Tcvn],
        }
    );

    assert_eq!(resolve_chain("ANSI"), Ok(vec!["ISO", "ASME", "ANSI"]));
    let asme = load_design("standard = \"ASME\"");
    assert_eq!(
        resolve_standard(&asme.root),
        StandardProvenance {
            standard: StandardId::Asme,
            tier: InferTier::ProjectProfile,
            evidence: Evidence::ExplicitConfig,
            base_chain: vec![StandardId::Iso, StandardId::Asme],
        }
    );

    for (raw, want) in [
        ("GB", StandardId::Gb),
        ("GB/T", StandardId::Gb),
        ("BS", StandardId::Bs),
        ("KS", StandardId::Ks),
        ("IS", StandardId::Is),
        ("NF", StandardId::Nf),
    ] {
        let doc = load_design(&format!("standard = \"{raw}\""));
        assert_eq!(
            resolve_standard(&doc.root),
            StandardProvenance {
                standard: want,
                tier: InferTier::ProjectProfile,
                evidence: Evidence::ExplicitConfig,
                base_chain: vec![StandardId::Iso, want],
            },
            "{raw}"
        );
    }
}
