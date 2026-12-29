use std::collections::BTreeMap;

use crate::error::ProvenanceError;
use crate::graph::{ProvId, ProvenanceGraph};
use crate::norm_ref::{NormRef, parse_norm_ref};
use crate::origin::Origin;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StandardId {
    pub body: String,
    pub code: String,
    pub edition: Option<String>,
    pub seal_id: Option<[u8; 32]>,
}

impl StandardId {
    #[must_use]
    pub fn new(body: impl Into<String>, code: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            code: code.into(),
            edition: None,
            seal_id: None,
        }
    }

    #[must_use]
    pub fn from_norm_ref(reference: &NormRef) -> Self {
        Self {
            body: reference.body.clone(),
            code: reference.code.clone(),
            edition: reference.edition.clone(),
            seal_id: reference.source_digest,
        }
    }

    #[must_use]
    pub fn with_edition(mut self, edition: impl Into<String>) -> Self {
        self.edition = Some(edition.into());
        self
    }

    #[must_use]
    pub fn with_seal_id(mut self, seal_id: [u8; 32]) -> Self {
        self.seal_id = Some(seal_id);
        self
    }

    #[must_use]
    pub fn family_key(&self) -> (String, String) {
        (
            self.body.to_ascii_uppercase(),
            self.code.to_ascii_uppercase(),
        )
    }

    #[must_use]
    pub fn matches_family(&self, other: &Self) -> bool {
        self.family_key() == other.family_key()
    }

    #[must_use]
    pub fn matches_norm_ref(&self, reference: &NormRef) -> bool {
        self.family_key() == reference.family_key()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StandardBridgeRecord {
    pub from: StandardId,
    pub to: StandardId,
    pub note: String,
}

impl StandardBridgeRecord {
    #[must_use]
    pub fn new(from: StandardId, to: StandardId, note: impl Into<String>) -> Self {
        Self {
            from,
            to,
            note: note.into(),
        }
    }

    #[must_use]
    pub fn matches_scope(&self, primary: &StandardId, citation: &NormRef) -> bool {
        let primary_key = primary.family_key();
        let citation_key = citation.family_key();
        let from_key = self.from.family_key();
        let to_key = self.to.family_key();
        (from_key == primary_key && to_key == citation_key)
            || (to_key == primary_key && from_key == citation_key)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OriginMetadata {
    pub sample_count: Option<u32>,
    pub sigma: Option<f64>,
    pub until_gate: Option<String>,
    pub owner: Option<String>,
    pub bridge: Option<StandardBridgeRecord>,
}

impl OriginMetadata {
    #[must_use]
    pub fn measured(sample_count: u32, sigma: f64) -> Self {
        Self {
            sample_count: Some(sample_count),
            sigma: Some(sigma),
            until_gate: None,
            owner: None,
            bridge: None,
        }
    }

    #[must_use]
    pub fn assumed(until_gate: impl Into<String>, owner: impl Into<String>) -> Self {
        Self {
            sample_count: None,
            sigma: None,
            until_gate: Some(until_gate.into()),
            owner: Some(owner.into()),
            bridge: None,
        }
    }

    #[must_use]
    pub fn with_sample_count(mut self, sample_count: u32) -> Self {
        self.sample_count = Some(sample_count);
        self
    }

    #[must_use]
    pub fn with_sigma(mut self, sigma: f64) -> Self {
        self.sigma = Some(sigma);
        self
    }

    #[must_use]
    pub fn with_until_gate(mut self, until_gate: impl Into<String>) -> Self {
        self.until_gate = Some(until_gate.into());
        self
    }

    #[must_use]
    pub fn with_owner(mut self, owner: impl Into<String>) -> Self {
        self.owner = Some(owner.into());
        self
    }

    #[must_use]
    pub fn with_bridge(mut self, bridge: StandardBridgeRecord) -> Self {
        self.bridge = Some(bridge);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoverningScope {
    pub primary: StandardId,
    pub allowed_bridges: Vec<StandardBridgeRecord>,
}

impl GoverningScope {
    #[must_use]
    pub fn new(primary: StandardId) -> Self {
        Self {
            primary,
            allowed_bridges: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_bridge(mut self, bridge: StandardBridgeRecord) -> Self {
        self.allowed_bridges.push(bridge);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgedNode {
    pub id: ProvId,
    pub reference: NormRef,
    pub bridge: StandardBridgeRecord,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoherenceConflict {
    pub id: ProvId,
    pub reference: NormRef,
    pub primary: StandardId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoherenceReport {
    pub primary: StandardId,
    pub aligned_nodes: Vec<ProvId>,
    pub bridged_nodes: Vec<BridgedNode>,
    pub conflicts: Vec<CoherenceConflict>,
}

impl CoherenceReport {
    #[must_use]
    pub fn is_coherent(&self) -> bool {
        self.conflicts.is_empty()
    }

    #[must_use]
    pub fn has_conflicts(&self) -> bool {
        !self.conflicts.is_empty()
    }
}

#[must_use]
pub fn check_governing_coherence(
    graph: &ProvenanceGraph,
    scope: &GoverningScope,
    meta: &BTreeMap<ProvId, OriginMetadata>,
) -> CoherenceReport {
    let mut aligned_nodes = Vec::new();
    let mut bridged_nodes = Vec::new();
    let mut conflicts = Vec::new();

    for (idx, origin) in graph.origins.iter().enumerate() {
        let Origin::Normative(reference) = origin else {
            continue;
        };
        let Ok(raw_id) = u32::try_from(idx) else {
            continue;
        };
        let id = ProvId(raw_id);

        if scope.primary.matches_norm_ref(reference) {
            aligned_nodes.push(id);
            continue;
        }

        let node_bridge = meta
            .get(&id)
            .and_then(|entry| entry.bridge.as_ref())
            .filter(|bridge| bridge.matches_scope(&scope.primary, reference));
        let scope_bridge = scope
            .allowed_bridges
            .iter()
            .find(|bridge| bridge.matches_scope(&scope.primary, reference));

        if let Some(bridge) = node_bridge.or(scope_bridge) {
            bridged_nodes.push(BridgedNode {
                id,
                reference: reference.clone(),
                bridge: bridge.clone(),
            });
        } else {
            conflicts.push(CoherenceConflict {
                id,
                reference: reference.clone(),
                primary: scope.primary.clone(),
            });
        }
    }

    CoherenceReport {
        primary: scope.primary.clone(),
        aligned_nodes,
        bridged_nodes,
        conflicts,
    }
}

pub fn parse_multi_norm_refs(inputs: &[&str]) -> Result<Vec<NormRef>, ProvenanceError> {
    let mut parsed = Vec::with_capacity(inputs.len());
    for raw in inputs {
        parsed.push(parse_norm_ref(raw)?);
    }
    Ok(parsed)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(byte.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Some(byte.wrapping_sub(b'A').wrapping_add(10)),
        _ => None,
    }
}

pub fn parse_pinned_norm_ref(input: &str, hex_digest: &str) -> Result<NormRef, ProvenanceError> {
    let reference = parse_norm_ref(input)?;
    let bytes = hex_digest.as_bytes();
    if bytes.len() != 64 {
        return Err(ProvenanceError::InvalidNormRef {
            input: input.to_owned(),
            reason: "blake3 digest must be exactly 64 hex characters".to_owned(),
        });
    }
    let mut digest = [0u8; 32];
    for (idx, slot) in digest.iter_mut().enumerate() {
        let hi_idx = idx.saturating_mul(2);
        let lo_idx = hi_idx.saturating_add(1);
        let hi = bytes
            .get(hi_idx)
            .copied()
            .and_then(hex_nibble)
            .ok_or_else(|| ProvenanceError::InvalidNormRef {
                input: input.to_owned(),
                reason: "blake3 digest contains non-hex character".to_owned(),
            })?;
        let lo = bytes
            .get(lo_idx)
            .copied()
            .and_then(hex_nibble)
            .ok_or_else(|| ProvenanceError::InvalidNormRef {
                input: input.to_owned(),
                reason: "blake3 digest contains non-hex character".to_owned(),
            })?;
        *slot = (hi << 4) | lo;
    }
    Ok(reference.with_source_digest(digest))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateStatus {
    DueAtGate,
    Unset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateAssumptionFinding {
    pub id: ProvId,
    pub note: String,
    pub until_gate: Option<String>,
    pub owner: Option<String>,
    pub status: GateStatus,
    pub direct_dependents: u32,
    pub downstream_count: u32,
    pub downstream_ids: Vec<ProvId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseGateAudit {
    pub gate: String,
    pub open_assumptions: Vec<GateAssumptionFinding>,
    pub deferred_assumptions: Vec<ProvId>,
}

impl ReleaseGateAudit {
    #[must_use]
    pub fn is_clear(&self) -> bool {
        self.open_assumptions.is_empty()
    }

    #[must_use]
    pub fn has_open(&self) -> bool {
        !self.open_assumptions.is_empty()
    }
}

#[must_use]
pub fn release_gate_audit(
    graph: &ProvenanceGraph,
    meta: &BTreeMap<ProvId, OriginMetadata>,
    current_gate: &str,
) -> ReleaseGateAudit {
    let target_gate = current_gate.trim();
    let mut open_assumptions = Vec::new();
    let mut deferred_assumptions = Vec::new();

    for impact in graph.rank_assumptions() {
        let entry = meta.get(&impact.id);
        let until_gate = entry
            .and_then(|m| m.until_gate.as_deref())
            .map(str::trim)
            .filter(|g| !g.is_empty());
        let owner = entry
            .and_then(|m| m.owner.as_deref())
            .map(ToOwned::to_owned);

        let status = match until_gate {
            None => Some(GateStatus::Unset),
            Some(gate) if gate.eq_ignore_ascii_case(target_gate) => Some(GateStatus::DueAtGate),
            Some(_) => None,
        };

        if let Some(status) = status {
            open_assumptions.push(GateAssumptionFinding {
                id: impact.id,
                note: impact.note,
                until_gate: until_gate.map(ToOwned::to_owned),
                owner,
                status,
                direct_dependents: impact.direct_dependents,
                downstream_count: impact.downstream_count,
                downstream_ids: impact.downstream_ids,
            });
        } else {
            deferred_assumptions.push(impact.id);
        }
    }

    ReleaseGateAudit {
        gate: target_gate.to_owned(),
        open_assumptions,
        deferred_assumptions,
    }
}
