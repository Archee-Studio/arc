use super::{
    AdoptionRelation, ChainError, Evidence, GridKind, InferTier, PaperKind, Projection,
    ResolvedStandard, StandardId, StandardSignals, UnitSystem, infer, resolve_chain_from,
};

#[test]
fn empty_signals_fall_back_to_iso() {
    let got = infer(&StandardSignals::default());
    assert_eq!(
        got,
        ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::Fallback,
            evidence: Evidence::GlobalDefault,
        }
    );
}

#[test]
fn explicit_config_overrides_every_lower_tier() {
    let signals = StandardSignals {
        explicit: Some(StandardId::Jis),
        workspace_default: Some(StandardId::Tcvn),
        dxf_units: Some(UnitSystem::Imperial),
        paper: Some(PaperKind::Ansi),
        projection: Some(Projection::Third),
        title_grid: Some(GridKind::Gost),
        ast_units: Some(UnitSystem::Imperial),
        catalog_imports: vec![StandardId::Din],
        shop_tooling: Some(UnitSystem::Imperial),
    };
    assert_eq!(
        infer(&signals),
        ResolvedStandard {
            id: StandardId::Jis,
            tier: InferTier::ProjectProfile,
            evidence: Evidence::ExplicitConfig,
        }
    );
}

#[test]
fn workspace_default_beats_reference_geometry() {
    let signals = StandardSignals {
        workspace_default: Some(StandardId::Tcvn),
        paper: Some(PaperKind::Ansi),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&signals),
        ResolvedStandard {
            id: StandardId::Tcvn,
            tier: InferTier::ProjectProfile,
            evidence: Evidence::WorkspaceDefault,
        }
    );
}

#[test]
fn reference_geometry_precedence_and_imperial_override() {
    let dxf_inch = StandardSignals {
        dxf_units: Some(UnitSystem::Imperial),
        title_grid: Some(GridKind::Tcvn),
        ast_units: Some(UnitSystem::Metric),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&dxf_inch),
        ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::DxfUnits(UnitSystem::Imperial),
        }
    );

    let ansi_sheet = StandardSignals {
        paper: Some(PaperKind::Ansi),
        projection: Some(Projection::First),
        ast_units: Some(UnitSystem::Metric),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&ansi_sheet),
        ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::PaperSeries(PaperKind::Ansi),
        }
    );

    let gost_metric = StandardSignals {
        dxf_units: Some(UnitSystem::Metric),
        title_grid: Some(GridKind::Gost),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&gost_metric),
        ResolvedStandard {
            id: StandardId::Gost,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::TitleBlockGrid(GridKind::Gost),
        }
    );

    let third_angle = StandardSignals {
        projection: Some(Projection::Third),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&third_angle),
        ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::ProjectionAngle(Projection::Third),
        }
    );

    let first_angle = StandardSignals {
        projection: Some(Projection::First),
        ast_units: Some(UnitSystem::Imperial),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&first_angle),
        ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::ProjectionAngle(Projection::First),
        }
    );

    let iso_paper = StandardSignals {
        paper: Some(PaperKind::IsoA),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&iso_paper),
        ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::PaperSeries(PaperKind::IsoA),
        }
    );

    let metric_dxf = StandardSignals {
        dxf_units: Some(UnitSystem::Metric),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&metric_dxf),
        ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::DxfUnits(UnitSystem::Metric),
        }
    );
}

#[test]
fn typed_ast_and_catalog_tie_breaking() {
    let imperial_ast = StandardSignals {
        ast_units: Some(UnitSystem::Imperial),
        catalog_imports: vec![StandardId::Din],
        shop_tooling: Some(UnitSystem::Metric),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&imperial_ast),
        ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::TypedAst,
            evidence: Evidence::AstUnits(UnitSystem::Imperial),
        }
    );

    let metric_with_din = StandardSignals {
        ast_units: Some(UnitSystem::Metric),
        catalog_imports: vec![StandardId::Iso, StandardId::Din],
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&metric_with_din),
        ResolvedStandard {
            id: StandardId::Din,
            tier: InferTier::TypedAst,
            evidence: Evidence::CatalogImport(StandardId::Din),
        }
    );

    let majority = StandardSignals {
        catalog_imports: vec![StandardId::Din, StandardId::Jis, StandardId::Jis],
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&majority),
        ResolvedStandard {
            id: StandardId::Jis,
            tier: InferTier::TypedAst,
            evidence: Evidence::CatalogImport(StandardId::Jis),
        }
    );

    let tie = StandardSignals {
        catalog_imports: vec![StandardId::Jis, StandardId::Din],
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&tie),
        ResolvedStandard {
            id: StandardId::Din,
            tier: InferTier::TypedAst,
            evidence: Evidence::CatalogImport(StandardId::Din),
        }
    );

    let iso_only = StandardSignals {
        catalog_imports: vec![StandardId::Iso],
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&iso_only),
        ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::TypedAst,
            evidence: Evidence::CatalogImport(StandardId::Iso),
        }
    );
}

#[test]
fn shop_target_applies_when_higher_tiers_are_absent() {
    let inch = StandardSignals {
        shop_tooling: Some(UnitSystem::Imperial),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&inch),
        ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::ShopTarget,
            evidence: Evidence::ShopTooling(UnitSystem::Imperial),
        }
    );

    let mm = StandardSignals {
        shop_tooling: Some(UnitSystem::Metric),
        ..StandardSignals::default()
    };
    assert_eq!(
        infer(&mm),
        ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::ShopTarget,
            evidence: Evidence::ShopTooling(UnitSystem::Metric),
        }
    );
}

#[test]
fn parsers_and_chain_cycle_detection() {
    assert_eq!(StandardId::parse("ansi"), Some(StandardId::Asme));
    assert_eq!(StandardId::parse("GB/T"), Some(StandardId::Gb));
    assert_eq!(StandardId::parse("unknown"), None);
    assert_eq!(AdoptionRelation::parse("mod"), Some(AdoptionRelation::Mod));
    assert_eq!(PaperKind::from_sheet("ANSI D"), Some(PaperKind::Ansi));
    assert_eq!(PaperKind::from_sheet("A3"), Some(PaperKind::IsoA));
    assert_eq!(Projection::parse("third"), Some(Projection::Third));

    let lookup = |name: &str| match name {
        "ISO" => Some("ISO"),
        "DIN" => Some("DIN"),
        "SHOP" => Some("SHOP"),
        "A" => Some("A"),
        "B" => Some("B"),
        _ => None,
    };
    let chain = resolve_chain_from("SHOP", lookup, |name| match name {
        "SHOP" => Some("DIN"),
        "DIN" => Some("ISO"),
        _ => None,
    });
    assert_eq!(chain, Ok(vec!["ISO", "DIN", "SHOP"]));

    let cycle = resolve_chain_from("A", lookup, |name| match name {
        "A" => Some("B"),
        "B" => Some("A"),
        _ => None,
    });
    assert_eq!(cycle, Err(ChainError::Cycle));

    let missing = resolve_chain_from("SHOP", lookup, |name| match name {
        "SHOP" => Some("MISSING"),
        _ => None,
    });
    assert_eq!(missing, Err(ChainError::UnknownBase));
    assert_eq!(
        resolve_chain_from("MISSING", lookup, |_| None),
        Err(ChainError::UnknownProfile)
    );
}
