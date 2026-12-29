use crate::mid::air::{AirError, Digest, Dims, PortDomain, SemVer};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortDimMismatch {
    pub from_pkg: String,
    pub from_port: String,
    pub from_effort: Dims,
    pub from_flow: Dims,
    pub to_pkg: String,
    pub to_port: String,
    pub to_effort: Dims,
    pub to_flow: Dims,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortDomainError {
    pub from_pkg: String,
    pub from_port: String,
    pub from_domain: PortDomain,
    pub to_pkg: String,
    pub to_port: String,
    pub to_domain: PortDomain,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum LinkError {
    #[error("air decode failed: {0}")]
    Air(#[from] AirError),
    #[error("empty workspace: no packages provided")]
    EmptyWorkspace,
    #[error("duplicate package `{0}` in workspace")]
    DuplicatePackage(String),
    #[error("package `{from}` depends on missing package `{missing}`")]
    MissingDependency { from: String, missing: String },
    #[error("package `{from}` requires `{dep}` >= {required}, found {found}")]
    VersionConflict {
        from: String,
        dep: String,
        required: SemVer,
        found: SemVer,
    },
    #[error("package `{from}` expected `{dep}` seal {expected}, found {actual}")]
    SealMismatch {
        from: String,
        dep: String,
        expected: Digest,
        actual: Digest,
    },
    #[error("package `{package}` requests unknown capability grant bits 0x{bits:x}")]
    UnknownGrantBits { package: String, bits: u32 },
    #[error("package `{package}` requires unapproved capability grants 0x{missing:x}")]
    UnapprovedGrant { package: String, missing: u32 },
    #[error("package `{package}` requires effect `{service}` with no provider in scope")]
    MissingEffectProvider { package: String, service: String },
    #[error("ambiguous providers for effect `{service}`: `{first}` vs `{second}`")]
    AmbiguousEffectProvider {
        service: String,
        first: String,
        second: String,
    },
    #[error("connection references unknown package `{0}`")]
    UnknownConnectionPackage(String),
    #[error("connection references unknown port `{package}.{port}`")]
    UnknownPort { package: String, port: String },
    #[error(
        "port domain mismatch between `{}.{}` ({:?}) and `{}.{}` ({:?})",
        .0.from_pkg, .0.from_port, .0.from_domain, .0.to_pkg, .0.to_port, .0.to_domain
    )]
    PortDomainMismatch(Box<PortDomainError>),
    #[error(
        "port SI-8 dimension mismatch between `{}.{}` and `{}.{}`",
        .0.from_pkg, .0.from_port, .0.to_pkg, .0.to_port
    )]
    PortDimensionMismatch(Box<PortDimMismatch>),
    #[error(
        "incompatible port directions between `{from_pkg}.{from_port}` and `{to_pkg}.{to_port}`"
    )]
    PortDirectionMismatch {
        from_pkg: String,
        from_port: String,
        to_pkg: String,
        to_port: String,
    },
    #[error("invalid tolerance interval on port `{package}.{port}`")]
    InvalidPortTolerance { package: String, port: String },
    #[error("required port `{package}.{port}` is not connected")]
    UnconnectedRequiredPort { package: String, port: String },
    #[error("port `{package}.{port}` cannot connect to itself")]
    SelfPortConnection { package: String, port: String },
}
