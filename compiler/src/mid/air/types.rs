use std::fmt;

use crate::mid::air::Dims;

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Digest(pub [u8; 32]);

impl Digest {
    pub const ZERO: Self = Self([0_u8; 32]);

    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    #[must_use]
    pub fn from_hash(hash: blake3::Hash) -> Self {
        Self(*hash.as_bytes())
    }
}

impl fmt::Debug for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Phase {
    Unit = 0,
    Linked = 1,
    Solved = 2,
}

impl Phase {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Unit),
            1 => Some(Self::Linked),
            2 => Some(Self::Solved),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Unit => 0,
            Self::Linked => 1,
            Self::Solved => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitPhase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkedPhase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SolvedPhase;

pub trait AirPhase {
    const PHASE: Phase;
}

impl AirPhase for UnitPhase {
    const PHASE: Phase = Phase::Unit;
}

impl AirPhase for LinkedPhase {
    const PHASE: Phase = Phase::Linked;
}

impl AirPhase for SolvedPhase {
    const PHASE: Phase = Phase::Solved;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Interval {
    pub lo: f64,
    pub hi: f64,
}

impl Interval {
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.lo.is_finite() && self.hi.is_finite() && self.lo <= self.hi
    }

    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.lo <= other.hi && other.lo <= self.hi
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    #[must_use]
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    #[must_use]
    pub const fn compatible_with(self, required: Self) -> bool {
        if self.major != required.major {
            return false;
        }
        if self.major == 0 {
            return self.minor == required.minor && self.patch >= required.patch;
        }
        self.minor > required.minor
            || (self.minor == required.minor && self.patch >= required.patch)
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GrantSet(pub u32);

impl GrantSet {
    pub const NONE: Self = Self(0);
    pub const FS_READ: Self = Self(1 << 0);
    pub const FS_WRITE: Self = Self(1 << 1);
    pub const GPU_COMPUTE: Self = Self(1 << 2);
    pub const NATIVE_FFI: Self = Self(1 << 3);
    pub const PROCESS: Self = Self(1 << 4);
    pub const ALL_KNOWN: u32 = (1 << 5) - 1;

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn missing_from(self, approved: Self) -> Self {
        Self(self.0 & !approved.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn has_unknown_bits(self) -> bool {
        (self.0 & !Self::ALL_KNOWN) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PortDomain {
    Mechanical = 0,
    Fluid = 1,
    Thermal = 2,
    Electrical = 3,
    Signal = 4,
}

impl PortDomain {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Mechanical),
            1 => Some(Self::Fluid),
            2 => Some(Self::Thermal),
            3 => Some(Self::Electrical),
            4 => Some(Self::Signal),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Mechanical => 0,
            Self::Fluid => 1,
            Self::Thermal => 2,
            Self::Electrical => 3,
            Self::Signal => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum PortDirection {
    In = 0,
    Out = 1,
    Bidirectional = 2,
}

impl PortDirection {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::In),
            1 => Some(Self::Out),
            2 => Some(Self::Bidirectional),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::In => 0,
            Self::Out => 1,
            Self::Bidirectional => 2,
        }
    }

    #[must_use]
    pub const fn can_connect(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::Out, Self::In)
                | (Self::Out, Self::Bidirectional)
                | (Self::Bidirectional, Self::In)
                | (Self::Bidirectional, Self::Bidirectional)
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PortSignature {
    pub name: String,
    pub domain: PortDomain,
    pub direction: PortDirection,
    pub effort_dims: Dims,
    pub flow_dims: Dims,
    pub tolerance: Option<Interval>,
    pub required: bool,
    pub topo_id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum SymbolKind {
    Part = 0,
    Port = 1,
    Type = 2,
    Enum = 3,
    Layer = 4,
    Rule = 5,
    Const = 6,
}

impl SymbolKind {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Part),
            1 => Some(Self::Port),
            2 => Some(Self::Type),
            3 => Some(Self::Enum),
            4 => Some(Self::Layer),
            5 => Some(Self::Rule),
            6 => Some(Self::Const),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Part => 0,
            Self::Port => 1,
            Self::Type => 2,
            Self::Enum => 3,
            Self::Layer => 4,
            Self::Rule => 5,
            Self::Const => 6,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub dims: Dims,
    pub tolerance: Option<Interval>,
    pub envelope_mm: Option<[f64; 6]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectNeed {
    pub service: String,
    pub constraint: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectProvide {
    pub service: String,
    pub layer: String,
    pub digest: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepSeal {
    pub package: String,
    pub min_version: SemVer,
    pub expected_seal: Option<Digest>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodyInstance {
    pub name: String,
    pub body_digest: Digest,
    pub transform: [f64; 16],
}

#[derive(Clone, Debug, PartialEq)]
pub struct PackageInterface {
    pub package: String,
    pub version: SemVer,
    pub is_standard_truth: bool,
    pub exports: Vec<ExportedSymbol>,
    pub ports: Vec<PortSignature>,
    pub dep_seals: Vec<DepSeal>,
    pub needs: Vec<EffectNeed>,
    pub provides: Vec<EffectProvide>,
    pub grants: GrantSet,
    pub body_instances: Vec<BodyInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub from_pkg: String,
    pub from_port: String,
    pub to_pkg: String,
    pub to_port: String,
}
