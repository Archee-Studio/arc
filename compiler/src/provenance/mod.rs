mod analysis;
mod codec;
mod error;
mod governance;
mod graph;
mod norm_ref;
mod origin;

pub use analysis::{
    CitationAudit, CitationRecord, EditionConflict, EditionUsage,
};
pub use codec::{
    PROVENANCE_DOMAIN, PROVENANCE_FORMAT_MAJOR, PROVENANCE_FORMAT_MINOR, PROVENANCE_FORMAT_PATCH,
    PROVENANCE_MAGIC, PROVENANCE_SCHEMA_VERSION, PROVENANCE_SECTION_KIND, decode_provenance,
    encode_provenance, provenance_digest,
};
pub use error::ProvenanceError;
pub use governance::{
    BridgedNode, CoherenceConflict, CoherenceReport, GoverningScope, OriginMetadata,
    StandardBridgeRecord, StandardId, check_governing_coherence, parse_multi_norm_refs,
    parse_pinned_norm_ref,
};
pub use graph::{ProvId, ProvenanceGraph};
pub use norm_ref::{FIRST_CLASS_BODIES, NormBody, NormRef, cites_standard, parse_norm_ref};
pub use origin::Origin;
