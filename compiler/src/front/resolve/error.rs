use std::fmt;

use crate::mid::air::{Digest, GrantSet, SemVer};
use arc_sys::fs::FsError;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PkgError {
    #[error("workspace has no members")]
    EmptyWorkspace,

    #[error("duplicate workspace member '{package}'")]
    DuplicateMember { package: String },

    #[error("duplicate manifest for '{package}' at version {version}")]
    DuplicateManifest { package: String, version: SemVer },

    #[error("missing package '{package}' (required by {req})", req = format_opt_parent(.required_by.as_deref()))]
    MissingPackage {
        package: String,
        required_by: Option<String>,
    },

    #[error("ambiguous workspace member '{package}': found {count} versions")]
    AmbiguousMember { package: String, count: usize },

    #[error("no compatible version for '{package}' required by '{required_by}' (>= {required})")]
    NoCompatibleVersion {
        package: String,
        required_by: String,
        required: SemVer,
    },

    #[error("single physical truth violation for '{package}': conflicting versions {first} and {second}")]
    StandardTruthConflict {
        package: String,
        first: SemVer,
        second: SemVer,
    },

    #[error("incompatible versions for '{package}' required by '{required_by}': {first} and {second}")]
    IncompatibleVersion {
        package: String,
        required_by: String,
        first: SemVer,
        second: SemVer,
    },

    #[error("conflicting sources for '{package}': '{first}' vs '{second}'")]
    ConflictingSource {
        package: String,
        first: String,
        second: String,
    },

    #[error("dependency cycle detected: {chain}", chain = format_cycle(.cycle))]
    DependencyCycle { cycle: Vec<String> },

    #[error("unknown grant bits {bits:#x} requested by '{package}'")]
    UnknownGrantBits { package: String, bits: u32 },

    #[error("unapproved grants for '{package}': {names}", names = format_grants(*.missing))]
    UnapprovedGrant { package: String, missing: GrantSet },

    #[error("missing package root path for '{package}'")]
    MissingPackageRoot { package: String },

    #[error("invalid lockfile at line {line}: {reason}")]
    InvalidLockFormat { line: usize, reason: String },

    #[error("unsupported lockfile version '{version}', expected '0.1.0'")]
    UnsupportedLockVersion { version: String },

    #[error("lockfile digest mismatch: expected {expected}, actual {actual}")]
    LockDigestMismatch { expected: Digest, actual: Digest },

    #[error("package digest mismatch for '{package}': expected {expected}, actual {actual}")]
    PackageDigestMismatch {
        package: String,
        expected: Digest,
        actual: Digest,
    },

    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),
}

fn format_opt_parent(parent: Option<&str>) -> &str {
    parent.unwrap_or("workspace")
}

fn format_cycle(cycle: &[String]) -> String {
    cycle.join(" -> ")
}

#[must_use]
pub fn format_grants(grants: GrantSet) -> String {
    let mut names = Vec::new();
    if (grants.0 & GrantSet::FS_READ.0) != 0 {
        names.push("FsRead");
    }
    if (grants.0 & GrantSet::FS_WRITE.0) != 0 {
        names.push("FsWrite");
    }
    if (grants.0 & GrantSet::GPU_COMPUTE.0) != 0 {
        names.push("GpuCompute");
    }
    if (grants.0 & GrantSet::NATIVE_FFI.0) != 0 {
        names.push("NativeFfi");
    }
    if (grants.0 & GrantSet::PROCESS.0) != 0 {
        names.push("Process");
    }
    let unknown = grants.0 & !GrantSet::ALL_KNOWN;
    if unknown != 0 {
        let mut out = names.join(",");
        if !out.is_empty() {
            out.push(',');
        }
        let _written = fmt::Write::write_fmt(&mut out, format_args!("Unknown({unknown:#x})"));
        return out;
    }
    if names.is_empty() {
        return String::from("None");
    }
    names.join(",")
}
