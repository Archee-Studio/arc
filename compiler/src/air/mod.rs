pub mod container;
pub mod header;
pub mod hot_view;
pub mod types;
pub mod unit_codec;
mod wire;

pub use container::{HotSections, encode_air, hash_tier, read_hot_sections, read_section, verify_file_digest};
pub use arc_kernel::units::{DIM_STEP, Dims};
pub use header::{
    AirError, AirHeader, AirPacket, ENDIAN_MARK, FILE_DIGEST_START, FLAG_HAS_PROOFS,
    FLAG_HAS_SPANS, FLAG_ZSTD_COLD, FORMAT_MAJOR, FORMAT_MINOR, FORMAT_PATCH, FORMAT_SEMVER,
    HEADER_SIZE, MAGIC, SECTION_ENTRY_SIZE, SectionCodec, SectionEntry, SectionKind,
    SectionPayload, parse_directory, parse_header, section_slice,
};
pub use hot_view::{
    BodyInstanceView, DepSealView, EffectNeedView, EffectProvideView, HotUnitView, PortView,
    decode_unit_hot_view,
};
pub use types::{
    AirPhase, BodyInstance, Connection, DepSeal, Digest, EffectNeed, EffectProvide, ExportedSymbol,
    GrantSet, Interval, LinkedPhase, PackageInterface, Phase, PortDirection, PortDomain,
    PortSignature, SemVer, SolvedPhase, SymbolKind, UnitPhase,
};
pub use unit_codec::{
    DecodedHotUnit, decode_body_instances, decode_unit_hot, encode_body_instances, encode_unit,
};

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
