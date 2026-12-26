use std::collections::BTreeSet;

use super::{EquivalenceRelation, RefIssueKind, StandardRegistry};
use crate::standard::{
    DomainProfile, ProfileMode, StandardDomain, StandardId, StandardRef, StandardStatus,
    validate_tcvn_legacy_profile,
};

#[test]
fn catalog_and_equivalence_graphs_are_valid_rich_and_acyclic() {
    let reg = StandardRegistry::global();
    assert!(
        reg.entries().len() >= 150,
        "expected >= 150 standards, got {}",
        reg.entries().len()
    );
    assert!(
        reg.edges().len() >= 100,
        "expected >= 100 equivalence edges, got {}",
        reg.edges().len()
    );
    assert_eq!(reg.validate_acyclic(), Ok(()));
    assert_eq!(reg.validate_idt_domains(), Ok(()));

    let bodies: BTreeSet<StandardId> = reg.entries().iter().map(|e| e.body).collect();
    for id in StandardId::ALL {
        assert!(bodies.contains(&id), "missing body {id:?}");
    }
    assert!(reg.entries().iter().any(|e| e.raw_ref.starts_with("ANSI ")));

    let ics_prefixes: BTreeSet<&str> = reg
        .entries()
        .iter()
        .map(|e| e.ics.split('.').next().unwrap_or(""))
        .collect();
    for group in ["01", "17", "21", "25", "77"] {
        assert!(ics_prefixes.contains(group), "missing ICS group {group}");
    }
    let has_tcvn_legacy = reg
        .entries()
        .iter()
        .any(|e| e.body == StandardId::Tcvn && e.status != StandardStatus::Active);
    assert!(has_tcvn_legacy);
}

#[test]
fn standard_ref_parses_all_twelve_body_formats_and_clauses() {
    let cases = [
        ("TCVN 2244:1999", StandardId::Tcvn, 2244, None, Some(1999)),
        ("TCVN 1659-75", StandardId::Tcvn, 1659, None, Some(1975)),
        ("ISO 286-1:2010", StandardId::Iso, 286, Some(1), Some(2010)),
        ("DIN 6885-1", StandardId::Din, 6885, Some(1), None),
        ("DIN EN ISO 4014", StandardId::Din, 4014, None, None),
        ("ASME Y14.5-2018", StandardId::Asme, 14, Some(5), Some(2018)),
        ("ASME B18.2.1", StandardId::Asme, 1, None, None),
        ("JIS B 0401-1", StandardId::Jis, 401, Some(1), None),
        ("GB/T 1800.1", StandardId::Gb, 1800, Some(1), None),
        ("GOST 2.307-2011", StandardId::Gost, 307, None, Some(2011)),
        ("BS 4500", StandardId::Bs, 4500, None, None),
        ("KS B 0401", StandardId::Ks, 401, None, None),
        ("IS 919", StandardId::Is, 919, None, None),
        ("NF E 02-100", StandardId::Nf, 2, Some(100), None),
    ];
    for (raw, body, number, part, year) in cases {
        let parsed = StandardRef::parse(raw).unwrap_or_else(|e| panic!("{raw}: {e}"));
        assert_eq!(parsed.body, body, "{raw}");
        assert_eq!(parsed.number, number, "{raw}");
        assert_eq!(parsed.part, part, "{raw}");
        assert_eq!(parsed.year, year, "{raw}");
    }

    let with_clause = StandardRef::parse("ISO 286-1:2010 §4.2").unwrap();
    assert_eq!(with_clause.clause.as_deref(), Some("4.2"));
    assert_eq!(with_clause.to_string(), "ISO 286-1:2010 §4.2");

    let din_iso = StandardRef::parse("DIN EN ISO 4014").unwrap();
    assert_eq!(din_iso.to_string(), "DIN EN ISO 4014");
    let gb = StandardRef::parse("GB/T 1800.1").unwrap();
    assert_eq!(gb.to_string(), "GB/T 1800.1");
    let gost = StandardRef::parse("GOST 2.307-2011").unwrap();
    assert_eq!(gost.to_string(), "GOST 2.307-2011");
    let asme = StandardRef::parse("ASME Y14.5-2018").unwrap();
    assert_eq!(asme.to_string(), "ASME Y14.5-2018");
}

#[test]
fn domain_profile_covers_all_modes_and_tcvn_legacy_arcl_validates() {
    for mode in ProfileMode::ALL {
        let prof = DomainProfile::for_mode(mode).unwrap();
        for domain in StandardDomain::ALL {
            assert!(
                prof.get(domain).is_some(),
                "{mode:?} missing domain {domain:?}"
            );
        }
    }
    let modern = DomainProfile::for_mode(ProfileMode::TcvnModern).unwrap();
    let legacy = DomainProfile::for_mode(ProfileMode::TcvnLegacy).unwrap();
    assert_eq!(
        modern.get(StandardDomain::GenTol).unwrap().to_string(),
        "TCVN 2263-1:2007"
    );
    assert_eq!(
        legacy.get(StandardDomain::GenTol).unwrap().to_string(),
        "TCVN 3886:1984"
    );
    assert_eq!(
        modern.get(StandardDomain::Gears).unwrap().to_string(),
        "TCVN 7585:2006"
    );
    assert_eq!(
        legacy.get(StandardDomain::Gears).unwrap().to_string(),
        "TCVN 2258:1977"
    );

    let raw_legacy = validate_tcvn_legacy_profile().unwrap();
    let defs = raw_legacy.field("defaults").unwrap();
    assert_eq!(
        defs.field("general").and_then(arc_design::Value::text),
        Some("H14, h14, ±IT14/2")
    );
    assert_eq!(
        defs.field("basic_rack").and_then(arc_design::Value::text),
        Some("TCVN 2258-77")
    );
}

#[test]
fn resolve_translate_and_check_ref_work_end_to_end() {
    let reg = StandardRegistry::global();

    let tcvn_fit = StandardRef::parse("TCVN 2244:1999").unwrap();
    let res = reg.resolve_canonical(&tcvn_fit);
    assert!(!res.cycle_detected);
    assert_eq!(res.canonical_raw, "ISO 286-1:2010");
    assert_eq!(res.chain.len(), 1);
    assert_eq!(res.chain[0].relation, EquivalenceRelation::Idt);

    for target in [
        StandardId::Iso,
        StandardId::Din,
        StandardId::Jis,
        StandardId::Gb,
        StandardId::Gost,
        StandardId::Bs,
        StandardId::Ks,
        StandardId::Is,
        StandardId::Nf,
    ] {
        let translated = reg.translate(&tcvn_fit, target);
        assert!(
            !translated.is_empty(),
            "expected translation from TCVN 2244:1999 to {target:?}"
        );
    }

    let legacy = StandardRef::parse("TCVN 1659-75").unwrap();
    let legacy_res = reg.resolve_canonical(&legacy);
    assert_eq!(
        legacy_res.superseded_by.as_ref().map(ToString::to_string),
        Some("TCVN 1659:2008".to_owned())
    );
    let legacy_check = reg.check_ref(&legacy, Some(StandardDomain::Materials));
    assert!(!legacy_check.valid);
    assert_eq!(legacy_check.issue, Some(RefIssueKind::SupersededLegacy));
    assert!(legacy_check.message.contains("TCVN 1659:2008"));

    let mismatch = reg.check_ref(&tcvn_fit, Some(StandardDomain::Gears));
    assert!(!mismatch.valid);
    assert_eq!(mismatch.issue, Some(RefIssueKind::DomainMismatch));

    let unknown = StandardRef::parse("TCVN 22449:2000").unwrap();
    let unknown_check = reg.check_ref(&unknown, None);
    assert!(!unknown_check.valid);
    assert_eq!(unknown_check.issue, Some(RefIssueKind::UnknownRef));

    let cycle_cat = "ref\tbody\tics\tdomain\tstatus\ttitle_en\ttitle_vi\n\
ISO 1\tISO\t01.100\tdrafting\tactive\tA\tA\n\
ISO 2\tISO\t01.100\tdrafting\tactive\tB\tB\n";
    let cycle_eq = "from_ref\trelation\tto_ref\tdomain\tnote\n\
ISO 1\tIDT\tISO 2\tdrafting\tloop\n\
ISO 2\tIDT\tISO 1\tdrafting\tloop\n";
    let cyc_reg = StandardRegistry::parse_tsv(cycle_cat, cycle_eq).unwrap();
    assert!(cyc_reg.validate_acyclic().is_err());
}
