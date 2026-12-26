#![forbid(unsafe_code)]
#![cfg(test)]

use std::collections::BTreeSet;

use arc::{LockDrift, LockedPack, LockedStandard, Lockfile};
use arc_cad::{
    ChainError, Evidence, GridKind, InferTier, PaperKind, Projection, StandardId, StandardSignals,
    UnitSystem, gdt_issues, infer, registered_profiles, resolve_chain, resolve_chain_from,
};
use arc_design::{FitLimits, Node, Quantity, StackTerm, Value, stack_1d};
use arc_syntax::{ArcVersion, SUPPORTED_MAX, SUPPORTED_MIN};
use proptest::prelude::{ProptestConfig, prop, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

fn all_standard_ids() -> [StandardId; 11] {
    [
        StandardId::Iso,
        StandardId::Din,
        StandardId::Tcvn,
        StandardId::Gost,
        StandardId::Asme,
        StandardId::Jis,
        StandardId::Gb,
        StandardId::Bs,
        StandardId::Ks,
        StandardId::Is,
        StandardId::Nf,
    ]
}

fn expected_tier(signals: &StandardSignals) -> InferTier {
    if signals.explicit.is_some() || signals.workspace_default.is_some() {
        InferTier::ProjectProfile
    } else if signals.dxf_units.is_some()
        || signals.paper.is_some()
        || signals.title_grid.is_some()
        || signals.projection.is_some()
    {
        InferTier::ReferenceGeometry
    } else if signals.ast_units.is_some() || !signals.catalog_imports.is_empty() {
        InferTier::TypedAst
    } else if signals.shop_tooling.is_some() {
        InferTier::ShopTarget
    } else {
        InferTier::Fallback
    }
}

#[test]
fn infer_is_total_deterministic_and_tier_monotone_exhaustively() {
    let mut states = 0usize;
    let imports_choices: [&[StandardId]; 3] = [&[], &[StandardId::Iso], &[StandardId::Din]];
    let units_choices = [None, Some(UnitSystem::Metric), Some(UnitSystem::Imperial)];
    let paper_choices = [None, Some(PaperKind::IsoA), Some(PaperKind::Ansi)];
    let proj_choices = [None, Some(Projection::First), Some(Projection::Third)];
    let grid_choices = [None, Some(GridKind::Gost)];

    for explicit in [None, Some(StandardId::Jis)] {
        for workspace_default in [None, Some(StandardId::Tcvn)] {
            for dxf_units in units_choices {
                for paper in paper_choices {
                    for projection in proj_choices {
                        for title_grid in grid_choices {
                            for ast_units in units_choices {
                                for catalog in imports_choices {
                                    for shop_tooling in units_choices {
                                        let base = StandardSignals {
                                            explicit,
                                            workspace_default,
                                            dxf_units,
                                            paper,
                                            projection,
                                            title_grid,
                                            ast_units,
                                            catalog_imports: catalog.to_vec(),
                                            shop_tooling,
                                        };
                                        let first = infer(&base);
                                        let second = infer(&base);
                                        assert_eq!(first, second);
                                        assert!(all_standard_ids().contains(&first.id));
                                        assert_eq!(first.tier, expected_tier(&base));
                                        if first.tier == InferTier::Fallback {
                                            assert_eq!(first.id, StandardId::Iso);
                                            assert_eq!(first.evidence, Evidence::GlobalDefault);
                                        }
                                        if let Some(id) = explicit {
                                            assert_eq!(first.id, id);
                                            assert_eq!(first.tier, InferTier::ProjectProfile);
                                            assert_eq!(first.evidence, Evidence::ExplicitConfig);
                                        }

                                        let mut with_ref = base.clone();
                                        with_ref.projection = Some(Projection::Third);
                                        assert!(infer(&with_ref).tier <= first.tier);

                                        let mut with_ast = base.clone();
                                        with_ast.ast_units = Some(UnitSystem::Imperial);
                                        assert!(infer(&with_ast).tier <= first.tier);

                                        let mut with_shop = base.clone();
                                        with_shop.shop_tooling = Some(UnitSystem::Imperial);
                                        assert!(infer(&with_shop).tier <= first.tier);

                                        let mut with_explicit = base;
                                        with_explicit.explicit = Some(StandardId::Din);
                                        assert!(infer(&with_explicit).tier <= first.tier);

                                        states += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(states, 5_832);
}

#[test]
fn registered_standard_chains_are_acyclic_and_cycles_fail() {
    let profiles = registered_profiles();
    assert_eq!(profiles.len(), 12);
    for name in &profiles {
        let chain = resolve_chain(name).unwrap();
        assert!(!chain.is_empty(), "{name}");
        assert_eq!(chain.first().copied(), Some("ISO"), "{name}");
        assert_eq!(chain.last().copied(), Some(*name), "{name}");
        let unique: BTreeSet<&str> = chain.iter().copied().collect();
        assert_eq!(
            unique.len(),
            chain.len(),
            "cycle in chain for {name}: {chain:?}"
        );
    }

    let lookup = |name: &str| match name {
        "A" => Some("A"),
        "B" => Some("B"),
        "C" => Some("C"),
        "TAIL" => Some("TAIL"),
        _ => None,
    };
    assert_eq!(
        resolve_chain_from("A", lookup, |_| Some("A")),
        Err(ChainError::Cycle)
    );
    assert_eq!(
        resolve_chain_from("A", lookup, |n| match n {
            "A" => Some("B"),
            "B" => Some("A"),
            _ => None,
        }),
        Err(ChainError::Cycle)
    );
    assert_eq!(
        resolve_chain_from("TAIL", lookup, |n| match n {
            "TAIL" => Some("A"),
            "A" => Some("B"),
            "B" => Some("C"),
            "C" => Some("A"),
            _ => None,
        }),
        Err(ChainError::Cycle)
    );
    assert_eq!(
        resolve_chain_from("NOPE", lookup, |_| None),
        Err(ChainError::UnknownProfile)
    );
    assert_eq!(
        resolve_chain_from("A", lookup, |_| Some("NOPE")),
        Err(ChainError::UnknownBase)
    );
}

#[test]
fn semver_boundary_grid_and_order_axioms() {
    let points = [0u16, 1, 2, 3, 9, u16::MAX];
    let mut versions = Vec::new();
    for &major in &[0u16, 1, 2, u16::MAX] {
        for &minor in &points {
            for &patch in &[0u16, 1, 9, u16::MAX] {
                versions.push(ArcVersion::new(major, minor, patch));
            }
        }
    }
    assert!(!versions.is_empty());
    for &a in &versions {
        assert!(!a.is_older_than(a));
        assert_eq!(a.cmp(&a), std::cmp::Ordering::Equal);
        assert_eq!(
            a.is_supported(),
            a.major == 0 && SUPPORTED_MIN <= a && a <= SUPPORTED_MAX,
            "{a}"
        );
        for &b in &versions {
            let older = a.is_older_than(b);
            assert_eq!(older, a < b, "{a} vs {b}");
            if older {
                assert!(!b.is_older_than(a));
                assert!(b > a);
            }
        }
    }
    assert!(ArcVersion::new(0, 1, 0).is_supported());
    assert!(ArcVersion::new(0, 2, 0).is_supported());
    assert!(!ArcVersion::new(0, 0, u16::MAX).is_supported());
    assert!(!ArcVersion::new(0, 2, 1).is_supported());
    assert!(!ArcVersion::new(1, 0, 0).is_supported());
    assert!(!ArcVersion::new(1, 1, 0).is_supported());
}

fn flip_ascii_byte(text: &str, idx: usize) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let cur = bytes[idx];
    bytes[idx] = if cur == b'0' { b'1' } else { b'0' };
    assert_ne!(bytes[idx], cur);
    String::from_utf8(bytes).unwrap()
}

fn sample_lockfile() -> Lockfile {
    Lockfile {
        arc_version: "0.1.0".to_owned(),
        standard: LockedStandard {
            profile: "ISO".to_owned(),
            hash: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned(),
            language: None,
            overlay: None,
        },
        packs: vec![
            LockedPack {
                name: "alpha".to_owned(),
                source: "std/alpha.arql".to_owned(),
                sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                    .to_owned(),
                version: None,
                kind: None,
            },
            LockedPack {
                name: "beta".to_owned(),
                source: "rules/beta.arql".to_owned(),
                sha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                    .to_owned(),
                version: None,
                kind: None,
            },
        ],
        deps: Vec::new(),
    }
}

#[test]
fn lockfile_verify_is_reflexive_and_detects_every_single_byte_flip() {
    let lock = sample_lockfile();
    assert!(lock.verify(&lock).is_empty());
    let reparsed = Lockfile::parse(&lock.render_toml()).unwrap();
    assert_eq!(lock, reparsed);
    assert!(lock.verify(&reparsed).is_empty());

    let mut flipped = 0usize;
    for idx in 0..lock.arc_version.len() {
        let mut tampered = lock.clone();
        tampered.arc_version = flip_ascii_byte(&tampered.arc_version, idx);
        let drift = lock.verify(&tampered);
        assert!(
            drift
                .iter()
                .any(|d| matches!(d, LockDrift::VersionMismatch { .. })),
            "version byte {idx}: {drift:?}"
        );
        flipped += 1;
    }
    for idx in 0..lock.standard.profile.len() {
        let mut tampered = lock.clone();
        tampered.standard.profile = flip_ascii_byte(&tampered.standard.profile, idx);
        let drift = lock.verify(&tampered);
        assert!(
            drift
                .iter()
                .any(|d| matches!(d, LockDrift::StandardMismatch { .. })),
            "profile byte {idx}: {drift:?}"
        );
        flipped += 1;
    }
    for idx in 0..lock.standard.hash.len() {
        let mut tampered = lock.clone();
        tampered.standard.hash = flip_ascii_byte(&tampered.standard.hash, idx);
        let drift = lock.verify(&tampered);
        assert!(
            drift
                .iter()
                .any(|d| matches!(d, LockDrift::StandardMismatch { .. })),
            "standard hash byte {idx}: {drift:?}"
        );
        flipped += 1;
    }
    for p_idx in 0..lock.packs.len() {
        for b_idx in 0..lock.packs[p_idx].sha256.len() {
            let mut tampered = lock.clone();
            tampered.packs[p_idx].sha256 = flip_ascii_byte(&tampered.packs[p_idx].sha256, b_idx);
            let drift = lock.verify(&tampered);
            assert!(
                drift
                    .iter()
                    .any(|d| matches!(d, LockDrift::PackHashMismatch { .. })),
                "pack {p_idx} byte {b_idx}: {drift:?}"
            );
            flipped += 1;
        }
    }
    assert_eq!(flipped, 5 + 3 + 64 + 2 * 64);

    let mut dropped = lock.clone();
    dropped.packs.pop();
    assert!(
        lock.verify(&dropped)
            .iter()
            .any(|d| matches!(d, LockDrift::MissingPack { .. }))
    );

    let mut added = lock.clone();
    added.packs.push(LockedPack {
        name: "extra".to_owned(),
        source: "rules/extra.arql".to_owned(),
        sha256: "c".repeat(64),
        version: None,
        kind: None,
    });
    assert!(
        lock.verify(&added)
            .iter()
            .any(|d| matches!(d, LockDrift::UnexpectedPack { .. }))
    );
}

fn rec(pairs: Vec<(&str, Value)>) -> Value {
    Value::Record(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn node_with_mark(mark: Value) -> Node {
    node_with_marks(vec![mark])
}

fn node_with_marks(marks: Vec<Value>) -> Node {
    Node::told(
        "part",
        "part".to_owned(),
        vec![("cad", rec(vec![("marks", Value::List(marks))]))],
    )
}

#[test]
fn gdt_issues_matrix_is_sound_for_all_five_iso_1101_rules() {
    let form = ["straightness", "flatness", "roundness", "cylindricity"];
    let non_fos = ["flatness", "roundness", "cylindricity"];
    let runout = ["run-out", "total run-out"];
    let kinds = [
        "straightness",
        "flatness",
        "roundness",
        "cylindricity",
        "run-out",
        "total run-out",
        "position",
        "profile",
    ];
    let datum_cases: [(&[&str], bool, bool); 6] = [
        (&[], false, false),
        (&["A"], true, false),
        (&["A", "B(M)"], true, false),
        (&["A", "a"], true, true),
        (&["A(M)", "A(L)"], true, true),
        (&["A-A"], true, true),
    ];
    let mod_cases: [Option<&str>; 3] = [None, Some("most"), Some("least")];
    let lower_cases: [(Option<&str>, bool); 5] = [
        (None, false),
        (Some("0.05 mm"), false),
        (Some("0.2 mm"), true),
        (Some("0.5 mm"), true),
        (Some("200 um"), true),
    ];

    let mut checked = 0usize;
    for kind in kinds {
        for (datums, has_datum, has_dup) in datum_cases {
            for material in mod_cases {
                for (lower, bad_tier) in lower_cases {
                    let mut fields = vec![
                        ("tolerance", Value::Text(kind.to_owned())),
                        ("value", Value::Text("0.2 mm".to_owned())),
                    ];
                    if !datums.is_empty() {
                        fields.push((
                            "to",
                            Value::List(
                                datums
                                    .iter()
                                    .map(|s| Value::Text((*s).to_owned()))
                                    .collect(),
                            ),
                        ));
                    }
                    if let Some(m) = material {
                        fields.push(("material", Value::Text(m.to_owned())));
                    }
                    if let Some(l) = lower {
                        fields.push(("lower", rec(vec![("value", Value::Text(l.to_owned()))])));
                    }
                    let issues = gdt_issues(&node_with_mark(rec(fields)));
                    let has_rule = |rule: &str| issues.iter().any(|i| i.rule == rule);

                    assert_eq!(
                        has_rule("ISO-1101-03"),
                        form.contains(&kind) && has_datum,
                        "{kind} {datums:?}"
                    );
                    assert_eq!(
                        has_rule("ISO-1101-08"),
                        non_fos.contains(&kind) && material.is_some(),
                        "{kind} {material:?}"
                    );
                    assert_eq!(
                        has_rule("ISO-1101-09"),
                        runout.contains(&kind) && (material.is_some() || !has_datum),
                        "{kind} {datums:?} {material:?}"
                    );
                    assert_eq!(has_rule("ISO-1101-13"), bad_tier, "{kind} {lower:?}");
                    assert_eq!(has_rule("ISO-1101-16"), has_dup, "{kind} {datums:?}");
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 8 * 6 * 3 * 5);

    let straightness_fos = node_with_mark(rec(vec![
        ("tolerance", Value::Text("straightness".to_owned())),
        ("value", Value::Text("0.1 mm".to_owned())),
        ("material", Value::Text("most".to_owned())),
    ]));
    assert!(gdt_issues(&straightness_fos).is_empty());

    let stacked_bad = node_with_marks(vec![
        rec(vec![
            ("tolerance", Value::Text("position".to_owned())),
            ("value", Value::Number(Quantity::length(0.2))),
            ("to", Value::Text("A".to_owned())),
        ]),
        rec(vec![
            ("tolerance", Value::Text("position".to_owned())),
            ("value", Value::Number(Quantity::length(0.2))),
            ("to", Value::Text("A".to_owned())),
        ]),
    ]);
    assert!(
        gdt_issues(&stacked_bad)
            .iter()
            .any(|i| i.rule == "ISO-1101-13")
    );
}

#[test]
fn stack_1d_empty_and_single_term_exact_identities() {
    let empty = stack_1d(&[]);
    assert_eq!(empty.nominal_mm, 0.0);
    assert_eq!(empty.mean_mm, 0.0);
    assert_eq!(empty.min_mm, 0.0);
    assert_eq!(empty.max_mm, 0.0);
    assert_eq!(empty.rss_min_mm, 0.0);
    assert_eq!(empty.rss_max_mm, 0.0);

    for (nom, lo, hi) in [
        (25.0, -0.05, 0.08),
        (10.0, 0.01, 0.04),
        (50.0, -0.1, -0.02),
        (12.0, 0.0, 0.0),
    ] {
        for add in [true, false] {
            let limits = FitLimits {
                lower_mm: lo,
                upper_mm: hi,
            };
            let term = if add {
                StackTerm::add(nom, limits)
            } else {
                StackTerm::sub(nom, limits)
            };
            let r = stack_1d(&[term]);
            assert_eq!(r.rss_min_mm, r.min_mm);
            assert_eq!(r.rss_max_mm, r.max_mm);
            assert!(r.min_mm <= r.mean_mm && r.mean_mm <= r.max_mm);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        rng_seed: RngSeed::Fixed(0x5EED_4621),
        ..ProptestConfig::default()
    })]

    #[test]
    fn semver_ord_is_transitive_and_supported_is_interval(
        a in (0u16..=3, 0u16..=4, 0u16..=5),
        b in (0u16..=3, 0u16..=4, 0u16..=5),
        c in (0u16..=3, 0u16..=4, 0u16..=5),
    ) {
        let va = ArcVersion::new(a.0, a.1, a.2);
        let vb = ArcVersion::new(b.0, b.1, b.2);
        let vc = ArcVersion::new(c.0, c.1, c.2);
        prop_assert_eq!(va.is_older_than(vb), va < vb);
        if va < vb && vb < vc {
            prop_assert!(va < vc);
        }
        if va <= vb && vb <= va {
            prop_assert_eq!(va, vb);
        }
        prop_assert_eq!(
            va.is_supported(),
            va.major == 0 && SUPPORTED_MIN <= va && va <= SUPPORTED_MAX
        );
    }

    #[test]
    fn stack_1d_rss_interval_always_lies_inside_worst_case(
        raw in prop::collection::vec((-1000i32..=1000, -500i32..=500, 0u32..=500, prop::bool::ANY), 1..=24)
    ) {
        let terms: Vec<StackTerm> = raw
            .iter()
            .map(|&(nom, lo, width, add)| {
                let limits = FitLimits {
                    lower_mm: f64::from(lo) * 1e-3,
                    upper_mm: f64::from(lo + i32::try_from(width).unwrap()) * 1e-3,
                };
                let nom_mm = f64::from(nom) * 0.1;
                if add { StackTerm::add(nom_mm, limits) } else { StackTerm::sub(nom_mm, limits) }
            })
            .collect();
        let r = stack_1d(&terms);
        let eps = 1e-12;
        prop_assert!(r.min_mm <= r.rss_min_mm + eps, "{r:?}");
        prop_assert!(r.rss_min_mm <= r.mean_mm + eps, "{r:?}");
        prop_assert!(r.mean_mm <= r.rss_max_mm + eps, "{r:?}");
        prop_assert!(r.rss_max_mm <= r.max_mm + eps, "{r:?}");
        if terms.len() == 1 {
            prop_assert!((r.rss_min_mm - r.min_mm).abs() <= eps, "{r:?}");
            prop_assert!((r.rss_max_mm - r.max_mm).abs() <= eps, "{r:?}");
        }
    }
}
