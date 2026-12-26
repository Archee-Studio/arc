use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

const DOMAIN_RULES: &str = include_str!("domain_rules.tsv");

fn rule_text(key: &str) -> String {
    DOMAIN_RULES
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once('\t')?;
            (k == key).then(|| v.to_owned())
        })
        .unwrap_or_else(|| key.to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialClass {
    CastIron,
    CastAluminum,
    WroughtSteel,
    WroughtAluminum,
    SheetSteel,
    Polymer,
    Other,
}

impl MaterialClass {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::CastIron => "cast_iron",
            Self::CastAluminum => "cast_aluminum",
            Self::WroughtSteel => "wrought_steel",
            Self::WroughtAluminum => "wrought_aluminum",
            Self::SheetSteel => "sheet_steel",
            Self::Polymer => "polymer",
            Self::Other => "other",
        }
    }

    #[must_use]
    pub const fn is_cast_or_mould(self) -> bool {
        matches!(self, Self::CastIron | Self::CastAluminum | Self::Polymer)
    }

    #[must_use]
    pub const fn is_wrought(self) -> bool {
        matches!(self, Self::WroughtSteel | Self::WroughtAluminum)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignEffect {
    Draft,
    Revolve,
    DriveSlot,
    Bend,
    Weld,
    OilBath,
    MeshedPair,
    RollingSupport,
    Fastener,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignSignals {
    pub material_class: Option<MaterialClass>,
    pub effects: BTreeSet<DesignEffect>,
}

impl DesignSignals {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn with_material(mut self, material_class: MaterialClass) -> Self {
        self.material_class = Some(material_class);
        self
    }

    #[must_use]
    pub fn with_effect(mut self, effect: DesignEffect) -> Self {
        self.effects.insert(effect);
        self
    }

    #[must_use]
    pub fn has(&self, effect: DesignEffect) -> bool {
        self.effects.contains(&effect)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DfmDomain {
    DfmCast,
    DfmCnc,
    DfmSheet,
    DfmWeld,
    DfmAsm,
    Thermal,
    Lubrication,
}

impl DfmDomain {
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::DfmCast => "dfm_cast",
            Self::DfmCnc => "dfm_cnc",
            Self::DfmSheet => "dfm_sheet",
            Self::DfmWeld => "dfm_weld",
            Self::DfmAsm => "dfm_asm",
            Self::Thermal => "thermal",
            Self::Lubrication => "lubrication",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainReason {
    pub domain: DfmDomain,
    pub rule: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InferredDomains {
    pub domains: BTreeSet<DfmDomain>,
    pub reasons: Vec<DomainReason>,
}

impl InferredDomains {
    #[must_use]
    pub fn contains(&self, domain: DfmDomain) -> bool {
        self.domains.contains(&domain)
    }

    #[must_use]
    pub fn domain_ids(&self) -> Vec<&'static str> {
        self.domains.iter().copied().map(DfmDomain::id).collect()
    }
}

fn activate(
    domains: &mut BTreeSet<DfmDomain>,
    reasons: &mut Vec<DomainReason>,
    domain: DfmDomain,
    rule: String,
) {
    domains.insert(domain);
    reasons.push(DomainReason { domain, rule });
}

#[must_use]
pub fn infer_dfm_domains(signals: &DesignSignals) -> InferredDomains {
    let mut domains = BTreeSet::new();
    let mut reasons = Vec::new();

    if signals.has(DesignEffect::Draft)
        && let Some(mat) = signals.material_class
        && mat.is_cast_or_mould()
    {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmCast,
            format!("draft + {} -> dfm_cast", mat.id()),
        );
    }

    if signals.has(DesignEffect::Revolve) && signals.has(DesignEffect::DriveSlot) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmCnc,
            rule_text("revolve_slot_cnc"),
        );
    } else if signals.has(DesignEffect::Revolve)
        && let Some(mat) = signals.material_class
        && mat.is_wrought()
    {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmCnc,
            format!("revolve + {} -> dfm_cnc", mat.id()),
        );
    }

    if signals.has(DesignEffect::Bend) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmSheet,
            "bend -> dfm_sheet".to_owned(),
        );
    }

    if signals.has(DesignEffect::Weld) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmWeld,
            "weld -> dfm_weld".to_owned(),
        );
    }

    if signals.has(DesignEffect::DriveSlot) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmAsm,
            rule_text("slot_asm"),
        );
    }
    if signals.has(DesignEffect::RollingSupport) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmAsm,
            rule_text("support_asm"),
        );
    }
    if signals.has(DesignEffect::Fastener) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::DfmAsm,
            "fastener -> dfm_asm".to_owned(),
        );
    }

    if signals.has(DesignEffect::MeshedPair) && signals.has(DesignEffect::OilBath) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::Lubrication,
            rule_text("mesh_bath_lube"),
        );
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::Thermal,
            rule_text("mesh_bath_thermal"),
        );
    } else if signals.has(DesignEffect::OilBath) {
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::Lubrication,
            "oil_bath -> lubrication".to_owned(),
        );
        activate(
            &mut domains,
            &mut reasons,
            DfmDomain::Thermal,
            "oil_bath -> thermal".to_owned(),
        );
    }

    InferredDomains { domains, reasons }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BoughtItem {
    pub label: String,
    pub standard: String,
    pub catalog_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogMiss {
    pub label: String,
    pub standard: String,
    pub catalog_code: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogReport {
    pub passed: bool,
    pub checked_count: usize,
    pub matched_count: usize,
    pub missing: Vec<CatalogMiss>,
    pub reason: Option<String>,
}

#[must_use]
pub fn prove_catalog_conformance(
    items: &[BoughtItem],
    catalog_codes: &BTreeSet<String>,
) -> CatalogReport {
    let mut matched_count = 0usize;
    let mut missing = Vec::new();

    for item in items {
        let code = item.catalog_code.trim();
        if code.is_empty() {
            missing.push(CatalogMiss {
                label: item.label.clone(),
                standard: item.standard.clone(),
                catalog_code: item.catalog_code.clone(),
                reason: "empty catalog code".to_owned(),
            });
        } else if catalog_codes.contains(code) {
            matched_count += 1;
        } else {
            missing.push(CatalogMiss {
                label: item.label.clone(),
                standard: item.standard.clone(),
                catalog_code: item.catalog_code.clone(),
                reason: format!("catalog code `{code}` not found in official catalog"),
            });
        }
    }

    missing.sort_by(|left, right| {
        left.label
            .cmp(&right.label)
            .then_with(|| left.standard.cmp(&right.standard))
            .then_with(|| left.catalog_code.cmp(&right.catalog_code))
    });

    let passed = missing.is_empty();
    let reason = if passed {
        None
    } else {
        Some(format!(
            "{} of {} bought items missing from catalog",
            missing.len(),
            items.len()
        ))
    };

    CatalogReport {
        passed,
        checked_count: items.len(),
        matched_count,
        missing,
        reason,
    }
}
