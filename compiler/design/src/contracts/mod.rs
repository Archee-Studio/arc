mod assembly;
mod conservation;
mod drawing;
mod environment;

use std::collections::BTreeSet;
use std::sync::LazyLock;

use arc_syntax::{File, MachineFix, Source, parse};
use serde::{Deserialize, Serialize};

use crate::model::Design;

pub use assembly::{
    AxialStopGap, axial_stop_gap_to_machine_fix, check_axial_stop_gaps,
    check_axial_stop_gaps_with_sources, check_disassembly_openings, check_hub_clamp,
    check_split_line,
};
pub use conservation::{ConservationReport, check_conservation};
pub use drawing::{
    balloon_fix_from_report, check_joint_visibility, check_uncut_hardware, missing_balloon_fixes,
};
pub use environment::{HEAVY_MASS_KG, check_lifting_points, check_wet_enclosure};

#[derive(Debug, Default, Deserialize)]
pub(crate) struct ContractTerms {
    pub(crate) seat_keys: Vec<String>,
    pub(crate) stack_keys: Vec<String>,
    pub(crate) enclosure_words: Vec<String>,
    pub(crate) split_keys: Vec<String>,
    pub(crate) cover_fastener_z_keys: Vec<String>,
    pub(crate) fastener_d_keys: Vec<String>,
    pub(crate) stage_prefixes: Vec<String>,
    pub(crate) ratio_keys: Vec<String>,
    pub(crate) fastener_words: Vec<String>,
    pub(crate) fastener_exclude_words: Vec<String>,
    pub(crate) fastener_label: String,
    pub(crate) key_exclude_words: Vec<String>,
    pub(crate) ring_words: Vec<String>,
    pub(crate) rolling_word: String,
    pub(crate) hardware_exclude: Vec<String>,
    pub(crate) hardware_tokens: Vec<String>,
    pub(crate) rotary_words: Vec<String>,
    pub(crate) lifting_words: Vec<String>,
    pub(crate) lifting_check_words: Vec<String>,
}

static TERMS: LazyLock<ContractTerms> =
    LazyLock::new(|| serde_json::from_str(include_str!("terms.json")).unwrap_or_default());

pub(crate) fn terms() -> &'static ContractTerms {
    &TERMS
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractSeverity {
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractKind {
    SpecCoverage,
    Conservation,
    AxialStopGap,
    HubClamp,
    DisassemblyOpening,
    SplitLine,
    WetHousing,
    LiftingPoint,
    BalloonBijection,
    JointVisibility,
    UncutHardware,
}

impl ContractKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SpecCoverage => "spec_coverage",
            Self::Conservation => "conservation",
            Self::AxialStopGap => "axial_stop_gap",
            Self::HubClamp => "hub_clamp",
            Self::DisassemblyOpening => "disassembly_opening",
            Self::SplitLine => "split_line",
            Self::WetHousing => "wet_enclosure",
            Self::LiftingPoint => "lifting_point",
            Self::BalloonBijection => "balloon_bijection",
            Self::JointVisibility => "joint_visibility",
            Self::UncutHardware => "uncut_hardware",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractFinding {
    pub kind: ContractKind,
    pub severity: ContractSeverity,
    pub part: String,
    pub message: String,
    pub fix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_fix: Option<MachineFix>,
}

impl ContractFinding {
    #[must_use]
    pub const fn is_error(&self) -> bool {
        matches!(self.severity, ContractSeverity::Error)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecContractReport {
    pub sealed_names: Vec<String>,
    pub bound_names: Vec<String>,
    pub checked_names: Vec<String>,
    pub unbound: Vec<String>,
    pub unchecked: Vec<String>,
    pub findings: Vec<ContractFinding>,
}

impl SpecContractReport {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.findings.iter().all(|finding| !finding.is_error())
    }
}

pub(crate) fn has_ident_token(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let is_ident = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    let mut start = 0_usize;
    while let Some(rel) = haystack.get(start..).and_then(|s| s.find(needle)) {
        let abs = start + rel;
        let end = abs + needle.len();
        let left_ok = haystack
            .get(..abs)
            .and_then(|s| s.chars().next_back())
            .is_none_or(|ch| !is_ident(ch));
        let right_ok = haystack
            .get(end..)
            .and_then(|s| s.chars().next())
            .is_none_or(|ch| !is_ident(ch));
        if left_ok && right_ok {
            return true;
        }
        start = abs + needle.len().max(1);
    }
    false
}

fn collect_bound_and_resting(design: &Design, sealed: &str) -> (bool, BTreeSet<String>) {
    let mut bound = false;
    let mut aliases = BTreeSet::new();
    aliases.insert(sealed.to_owned());
    for node in design.root.walk() {
        for fact in &node.facts {
            let exact = fact.name == sealed;
            let in_formula = has_ident_token(&fact.formula, sealed);
            let in_rests = fact.rests.iter().any(|item| has_ident_token(item, sealed));
            if exact || in_formula || in_rests {
                bound = true;
                aliases.insert(fact.name.clone());
                if !node.path.is_empty() {
                    aliases.insert(format!("{}.{}", node.path, fact.name));
                }
            }
        }
    }
    (bound, aliases)
}

fn check_mentions_any(design: &Design, aliases: &BTreeSet<String>) -> bool {
    design.checks.iter().any(|check| {
        aliases.iter().any(|alias| {
            has_ident_token(&check.test, alias)
                || has_ident_token(&check.detail, alias)
                || check
                    .label
                    .as_deref()
                    .is_some_and(|label| has_ident_token(label, alias))
                || check
                    .say
                    .as_deref()
                    .is_some_and(|say| has_ident_token(say, alias))
                || check.rests.iter().any(|item| has_ident_token(item, alias))
        })
    })
}

fn collect_sealed_names(spec: &File) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    for constant in &spec.consts {
        if constant.sealed && seen.insert(constant.field.name.text.clone()) {
            names.push(constant.field.name.text.clone());
        }
    }
    names
}

#[must_use]
pub fn verify_spec_contract(design: &Design, spec: &File) -> SpecContractReport {
    let sealed_names = collect_sealed_names(spec);
    let mut bound_names = Vec::new();
    let mut checked_names = Vec::new();
    let mut unbound = Vec::new();
    let mut unchecked = Vec::new();
    let mut findings = Vec::new();
    let root_name = if design.root.path.is_empty() {
        design.root.name.clone()
    } else {
        design.root.path.clone()
    };

    for name in &sealed_names {
        let (is_bound, aliases) = collect_bound_and_resting(design, name);
        let is_checked = check_mentions_any(design, &aliases);
        if is_bound {
            bound_names.push(name.clone());
        } else {
            unbound.push(name.clone());
            findings.push(ContractFinding {
                kind: ContractKind::SpecCoverage,
                severity: ContractSeverity::Error,
                part: root_name.clone(),
                message: format!("sealed spec requirement `{name}` is not bound in the design"),
                fix: format!(
                    "bind `{name}` in `{root_name}` and verify it with a `check` assertion"
                ),
                machine_fix: None,
            });
        }
        if is_checked {
            checked_names.push(name.clone());
        } else {
            unchecked.push(name.clone());
            findings.push(ContractFinding {
                kind: ContractKind::SpecCoverage,
                severity: ContractSeverity::Error,
                part: root_name.clone(),
                message: format!(
                    "sealed spec requirement `{name}` has no backing `check` assertion"
                ),
                fix: format!("add `check {name}_ok: ...` referencing `{name}` in `{root_name}`"),
                machine_fix: None,
            });
        }
    }

    SpecContractReport {
        sealed_names,
        bound_names,
        checked_names,
        unbound,
        unchecked,
        findings,
    }
}

pub fn verify_spec_source(
    design: &Design,
    spec_path: &str,
    spec_text: &str,
) -> Result<SpecContractReport, String> {
    let source = Source::new(spec_path, spec_text);
    let (file, reports) = parse(&source);
    if !reports.is_empty() {
        let msg = reports
            .iter()
            .map(arc_syntax::Report::show)
            .collect::<Vec<_>>()
            .join("");
        return Err(msg);
    }
    Ok(verify_spec_contract(design, &file))
}

#[must_use]
pub fn check_assembly_contracts(design: &Design) -> Vec<ContractFinding> {
    let mut out = Vec::new();
    out.extend(check_axial_stop_gaps(design));
    out.extend(check_hub_clamp(design));
    out.extend(check_disassembly_openings(design));
    out.extend(check_split_line(design));
    out.extend(check_wet_enclosure(design));
    out.extend(check_lifting_points(design));
    out.extend(check_joint_visibility(design));
    out.extend(check_uncut_hardware(design));
    out
}

#[must_use]
pub fn evaluate_all(design: &Design) -> Vec<ContractFinding> {
    let mut findings = check_conservation(design).findings;
    findings.extend(check_assembly_contracts(design));
    findings
}

#[cfg(test)]
#[path = "contracts.test.rs"]
mod tests;
