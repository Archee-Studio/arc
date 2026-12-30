use std::collections::BTreeMap;

use crate::provenance::error::ProvenanceError;
use crate::provenance::graph::{ProvId, ProvenanceGraph};
use crate::provenance::norm_ref::{NormRef, parse_norm_ref};
use crate::provenance::origin::Origin;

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
    pub bridge: Option<StandardBridgeRecord>,
}

impl OriginMetadata {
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

pub fn parse_pinned_norm_ref(input: &str, hex_digest: &str) -> Result<NormRef, ProvenanceError> {
    let reference = parse_norm_ref(input)?;
    if hex_digest.len() != 64 {
        return Err(ProvenanceError::InvalidNormRef {
            input: input.to_owned(),
            reason: "blake3 digest must be exactly 64 hex characters".to_owned(),
        });
    }
    let digest = arc_sys::io::hash::hex_decode_32(hex_digest).map_err(|_err| {
        ProvenanceError::InvalidNormRef {
            input: input.to_owned(),
            reason: "blake3 digest contains non-hex character".to_owned(),
        }
    })?;
    Ok(reference.with_source_digest(digest))
}
