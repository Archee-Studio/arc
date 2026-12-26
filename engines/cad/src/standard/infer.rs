use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::schema::{StandardParseError, suggest_standard};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum StandardId {
    Iso,
    Din,
    Tcvn,
    Gost,
    Asme,
    Jis,
    Gb,
    Bs,
    Ks,
    Is,
    Nf,
}

impl StandardId {
    pub const ALL: [Self; 11] = [
        Self::Iso,
        Self::Din,
        Self::Tcvn,
        Self::Gost,
        Self::Asme,
        Self::Jis,
        Self::Gb,
        Self::Bs,
        Self::Ks,
        Self::Is,
        Self::Nf,
    ];

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Din => "DIN",
            Self::Tcvn => "TCVN",
            Self::Gost => "GOST",
            Self::Asme => "ASME",
            Self::Jis => "JIS",
            Self::Gb => "GB",
            Self::Bs => "BS",
            Self::Ks => "KS",
            Self::Is => "IS",
            Self::Nf => "NF",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_uppercase().as_str() {
            "ISO" => Some(Self::Iso),
            "DIN" => Some(Self::Din),
            "TCVN" => Some(Self::Tcvn),
            "GOST" => Some(Self::Gost),
            "ASME" | "ANSI" => Some(Self::Asme),
            "JIS" => Some(Self::Jis),
            "GB" | "GB/T" => Some(Self::Gb),
            "BS" => Some(Self::Bs),
            "KS" => Some(Self::Ks),
            "IS" => Some(Self::Is),
            "NF" => Some(Self::Nf),
            _ => None,
        }
    }
}

impl FromStr for StandardId {
    type Err = StandardParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| StandardParseError {
            input: s.trim().to_owned(),
            suggestion: suggest_standard(s),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AdoptionRelation {
    Idt,
    Mod,
    Cor,
}

impl AdoptionRelation {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Idt => "IDT",
            Self::Mod => "MOD",
            Self::Cor => "COR",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_uppercase().as_str() {
            "IDT" => Some(Self::Idt),
            "MOD" => Some(Self::Mod),
            "COR" => Some(Self::Cor),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitSystem {
    Metric,
    Imperial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaperKind {
    IsoA,
    Ansi,
}

impl PaperKind {
    #[must_use]
    pub fn from_sheet(name: &str) -> Option<Self> {
        let upper = name.trim().to_ascii_uppercase();
        if upper.starts_with("ANSI") {
            return Some(Self::Ansi);
        }
        match upper.as_str() {
            "A0" | "A1" | "A2" | "A3" | "A4" | "2A0" => Some(Self::IsoA),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Projection {
    First,
    Third,
}

impl Projection {
    #[must_use]
    pub const fn is_first_angle(self) -> bool {
        matches!(self, Self::First)
    }

    #[must_use]
    pub const fn is_third_angle(self) -> bool {
        matches!(self, Self::Third)
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "first" => Some(Self::First),
            "third" => Some(Self::Third),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GridKind {
    Iso,
    Gost,
    Tcvn,
    Gb,
    Asme,
    Jis,
}

impl GridKind {
    #[must_use]
    pub const fn standard(self) -> StandardId {
        match self {
            Self::Iso => StandardId::Iso,
            Self::Gost => StandardId::Gost,
            Self::Tcvn => StandardId::Tcvn,
            Self::Gb => StandardId::Gb,
            Self::Asme => StandardId::Asme,
            Self::Jis => StandardId::Jis,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Evidence {
    ExplicitConfig,
    WorkspaceDefault,
    DxfUnits(UnitSystem),
    PaperSeries(PaperKind),
    ProjectionAngle(Projection),
    TitleBlockGrid(GridKind),
    AstUnits(UnitSystem),
    CatalogImport(StandardId),
    ShopTooling(UnitSystem),
    GlobalDefault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum InferTier {
    ProjectProfile,
    ReferenceGeometry,
    TypedAst,
    ShopTarget,
    Fallback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ResolvedStandard {
    pub id: StandardId,
    pub tier: InferTier,
    pub evidence: Evidence,
}

impl ResolvedStandard {
    #[must_use]
    pub fn with_base_chain(self, base_chain: Vec<StandardId>) -> StandardProvenance {
        StandardProvenance {
            standard: self.id,
            tier: self.tier,
            evidence: self.evidence,
            base_chain,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StandardProvenance {
    pub standard: StandardId,
    pub tier: InferTier,
    pub evidence: Evidence,
    pub base_chain: Vec<StandardId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StandardSignals {
    pub explicit: Option<StandardId>,
    pub workspace_default: Option<StandardId>,
    pub dxf_units: Option<UnitSystem>,
    pub paper: Option<PaperKind>,
    pub projection: Option<Projection>,
    pub title_grid: Option<GridKind>,
    pub ast_units: Option<UnitSystem>,
    pub catalog_imports: Vec<StandardId>,
    pub shop_tooling: Option<UnitSystem>,
}

fn dominant_import(imports: &[StandardId]) -> Option<StandardId> {
    if imports.is_empty() {
        return None;
    }
    let mut counts: BTreeMap<StandardId, usize> = BTreeMap::new();
    for &id in imports.iter().filter(|id| **id != StandardId::Iso) {
        *counts.entry(id).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(id, count)| (*count, Reverse(*id)))
        .map(|(id, _)| id)
        .or(Some(StandardId::Iso))
}

#[must_use]
pub fn infer(signals: &StandardSignals) -> ResolvedStandard {
    if let Some(id) = signals.explicit {
        return ResolvedStandard {
            id,
            tier: InferTier::ProjectProfile,
            evidence: Evidence::ExplicitConfig,
        };
    }
    if let Some(id) = signals.workspace_default {
        return ResolvedStandard {
            id,
            tier: InferTier::ProjectProfile,
            evidence: Evidence::WorkspaceDefault,
        };
    }
    if let Some(units @ UnitSystem::Imperial) = signals.dxf_units {
        return ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::DxfUnits(units),
        };
    }
    if let Some(paper @ PaperKind::Ansi) = signals.paper {
        return ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::PaperSeries(paper),
        };
    }
    if let Some(grid) = signals.title_grid {
        return ResolvedStandard {
            id: grid.standard(),
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::TitleBlockGrid(grid),
        };
    }
    if let Some(angle) = signals.projection {
        let id = match angle {
            Projection::Third => StandardId::Asme,
            Projection::First => StandardId::Iso,
        };
        return ResolvedStandard {
            id,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::ProjectionAngle(angle),
        };
    }
    if let Some(paper @ PaperKind::IsoA) = signals.paper {
        return ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::PaperSeries(paper),
        };
    }
    if let Some(units @ UnitSystem::Metric) = signals.dxf_units {
        return ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::ReferenceGeometry,
            evidence: Evidence::DxfUnits(units),
        };
    }
    if let Some(units @ UnitSystem::Imperial) = signals.ast_units {
        return ResolvedStandard {
            id: StandardId::Asme,
            tier: InferTier::TypedAst,
            evidence: Evidence::AstUnits(units),
        };
    }
    if let Some(id) = dominant_import(&signals.catalog_imports) {
        return ResolvedStandard {
            id,
            tier: InferTier::TypedAst,
            evidence: Evidence::CatalogImport(id),
        };
    }
    if let Some(units @ UnitSystem::Metric) = signals.ast_units {
        return ResolvedStandard {
            id: StandardId::Iso,
            tier: InferTier::TypedAst,
            evidence: Evidence::AstUnits(units),
        };
    }
    if let Some(units) = signals.shop_tooling {
        let id = match units {
            UnitSystem::Imperial => StandardId::Asme,
            UnitSystem::Metric => StandardId::Iso,
        };
        return ResolvedStandard {
            id,
            tier: InferTier::ShopTarget,
            evidence: Evidence::ShopTooling(units),
        };
    }
    ResolvedStandard {
        id: StandardId::Iso,
        tier: InferTier::Fallback,
        evidence: Evidence::GlobalDefault,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainError {
    UnknownProfile,
    UnknownBase,
    Cycle,
}

pub fn resolve_chain_from<'a>(
    start: &str,
    lookup: impl Fn(&str) -> Option<&'a str>,
    base_of: impl Fn(&'a str) -> Option<&'a str>,
) -> Result<Vec<&'a str>, ChainError> {
    let mut current = lookup(start).ok_or(ChainError::UnknownProfile)?;
    let mut chain = Vec::new();
    while !chain.contains(&current) {
        chain.push(current);
        let Some(parent) = base_of(current) else {
            chain.reverse();
            return Ok(chain);
        };
        current = lookup(parent).ok_or(ChainError::UnknownBase)?;
    }
    Err(ChainError::Cycle)
}

#[cfg(test)]
#[path = "infer.test.rs"]
mod tests;
