mod discharge;
mod infer;

use std::collections::BTreeMap;
use std::sync::LazyLock;

use arc_syntax::MachineFix;
use serde::{Deserialize, Serialize};

pub use discharge::{
    CheckRef, check_refs_from_design, check_refs_from_file, discharge_design, discharge_effects,
    discharge_file,
};
pub use infer::{infer_effects, infer_effects_file, infer_effects_library};

#[derive(Debug, Default, Deserialize)]
pub(crate) struct EffectVocab {
    pub(crate) keywords: BTreeMap<String, Vec<String>>,
    pub(crate) rotating_parts: Vec<String>,
    pub(crate) fastener_parts: Vec<String>,
}

static VOCAB: LazyLock<EffectVocab> =
    LazyLock::new(|| serde_json::from_str(include_str!("vocab.json")).unwrap_or_default());

pub(crate) fn vocab() -> &'static EffectVocab {
    &VOCAB
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StandardId {
    Iso,
    Din,
    Tcvn,
    Astm,
    Ansi,
}

impl StandardId {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Din => "DIN",
            Self::Tcvn => "TCVN",
            Self::Astm => "ASTM",
            Self::Ansi => "ANSI",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Capability {
    MaterialCatalog,
    Standard(StandardId),
    ToolAccess,
    ToleranceStack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Cast,
    Machined,
    Lubricated,
    Rotating,
    Fastened,
    Thermal,
    Sealed,
}

impl Effect {
    pub const ALL: [Self; 7] = [
        Self::Cast,
        Self::Machined,
        Self::Lubricated,
        Self::Rotating,
        Self::Fastened,
        Self::Thermal,
        Self::Sealed,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cast => "cast",
            Self::Machined => "machined",
            Self::Lubricated => "lubricated",
            Self::Rotating => "rotating",
            Self::Fastened => "fastened",
            Self::Thermal => "thermal",
            Self::Sealed => "sealed",
        }
    }

    #[must_use]
    pub const fn required_capabilities(self) -> &'static [Capability] {
        match self {
            Self::Cast => &[
                Capability::MaterialCatalog,
                Capability::Standard(StandardId::Iso),
                Capability::ToleranceStack,
            ],
            Self::Machined => &[
                Capability::MaterialCatalog,
                Capability::ToleranceStack,
                Capability::ToolAccess,
            ],
            Self::Lubricated => &[Capability::Standard(StandardId::Iso)],
            Self::Rotating => &[
                Capability::Standard(StandardId::Iso),
                Capability::ToleranceStack,
            ],
            Self::Fastened => &[
                Capability::Standard(StandardId::Iso),
                Capability::ToolAccess,
            ],
            Self::Thermal => &[Capability::MaterialCatalog, Capability::ToleranceStack],
            Self::Sealed => &[
                Capability::Standard(StandardId::Iso),
                Capability::ToleranceStack,
            ],
        }
    }

    #[must_use]
    pub fn keywords(self) -> &'static [String] {
        vocab()
            .keywords
            .get(self.as_str())
            .map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub const fn requirement_hint(self) -> &'static str {
        match self {
            Self::Cast => "wall thickness or draft angle check",
            Self::Machined => "tolerance, fit, or surface roughness check",
            Self::Lubricated => "oil level, bath, or breather check",
            Self::Rotating => "rolling element, tooth mesh, or spindle check",
            Self::Fastened => "fastener engagement, clamp load, or tool reach check",
            Self::Thermal => "temperature rise or thermal expansion check",
            Self::Sealed => "seal squeeze, groove, or clearance fit check",
        }
    }

    #[must_use]
    pub const fn stub_check_line(self) -> &'static str {
        match self {
            Self::Cast => "  check cast_wall_ok: true, \"cast_wall_ok\"\n",
            Self::Machined => "  check machined_fit_ok: true, \"machined_fit_ok\"\n",
            Self::Lubricated => "  check oil_level_ok: true, \"oil_level_ok\"\n",
            Self::Rotating => "  check rotating_life_ok: true, \"rotating_life_ok\"\n",
            Self::Fastened => "  check fastener_engage_ok: true, \"fastener_engage_ok\"\n",
            Self::Thermal => "  check thermal_rise_ok: true, \"thermal_rise_ok\"\n",
            Self::Sealed => "  check seal_fit_ok: true, \"seal_fit_ok\"\n",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub file: String,
    pub line: usize,
    pub span_start: usize,
    pub span_end: usize,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectTag {
    pub part: String,
    pub effect: Effect,
    pub capabilities: Vec<Capability>,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DischargedEffect {
    pub part: String,
    pub effect: Effect,
    pub handler: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnhandledEffect {
    pub part: String,
    pub effect: Effect,
    pub capabilities: Vec<Capability>,
    pub provenance: Provenance,
    pub message: String,
    pub fix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_fix: Option<MachineFix>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectReport {
    pub inferred: Vec<EffectTag>,
    pub discharged: Vec<DischargedEffect>,
    pub unhandled: Vec<UnhandledEffect>,
}

#[cfg(test)]
#[path = "effects.test.rs"]
mod tests;
