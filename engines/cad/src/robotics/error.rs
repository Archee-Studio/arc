use arc_kernel::geom::GeomError;
use arc_kernel::math::MathError;
use arc_sys::fs::FsError;
use arc_kernel::units::{Dims, UnitError};
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum RoboticsError {
    #[error("empty {field}")]
    EmptyName { field: &'static str },

    #[error("robot model contains no links")]
    NoLinks,

    #[error("duplicate {kind} name '{name}'")]
    DuplicateName { kind: &'static str, name: String },

    #[error("joint '{joint}' references unknown link '{link}'")]
    UnknownLink { joint: String, link: String },

    #[error("{owner} references unknown site '{site}'")]
    UnknownSite { owner: String, site: String },

    #[error("link '{link}' has multiple parent joints: '{first_joint}' and '{second_joint}'")]
    MultipleParents {
        link: String,
        first_joint: String,
        second_joint: String,
    },

    #[error("kinematic tree has no root link (contains a cycle)")]
    NoRootLink,

    #[error("kinematic tree has multiple root links: {roots:?}")]
    MultipleRoots { roots: Vec<String> },

    #[error("kinematic cycle detected at link '{link}'")]
    KinematicCycle { link: String },

    #[error("orphan link '{link}' is disconnected from root")]
    OrphanLink { link: String },

    #[error("link '{link}' has non-positive or non-finite mass {mass_kg} kg")]
    NonPositiveMass { link: String, mass_kg: f64 },

    #[error("link '{link}' has non-finite inertial property")]
    NonFiniteInertia { link: String },

    #[error("link '{link}' inertia tensor is asymmetric (max delta {delta})")]
    AsymmetricInertia { link: String, delta: f64 },

    #[error("link '{link}' inertia tensor failed Sylvester minor {minor} with value {value}")]
    NonPositiveDefiniteInertia {
        link: String,
        minor: u8,
        value: f64,
    },

    #[error("link '{link}' inertia tensor violates principal moment triangle inequality: {detail}")]
    InertiaTriangleViolation { link: String, detail: &'static str },

    #[error("link '{link}' has invalid visual geometry")]
    InvalidVisualGeom { link: String },

    #[error("joint '{joint}' has invalid axis: {detail}")]
    InvalidJointAxis { joint: String, detail: &'static str },

    #[error("joint '{joint}' requires limits")]
    MissingJointLimits { joint: String },

    #[error("joint '{joint}' has invalid limits: {detail}")]
    InvalidJointLimits { joint: String, detail: &'static str },

    #[error("joint '{joint}' has invalid actuator spec: {detail}")]
    InvalidActuator { joint: String, detail: &'static str },

    #[error("loop constraint '{name}' is invalid: {detail}")]
    InvalidLoopConstraint { name: String, detail: &'static str },

    #[error("tendon '{name}' is invalid: {detail}")]
    InvalidTendon { name: String, detail: &'static str },

    #[error("sensor '{name}' is invalid: {detail}")]
    InvalidSensor { name: String, detail: &'static str },

    #[error("unknown joint '{joint}' in configuration")]
    UnknownJointInConfig { joint: String },

    #[error("joint '{joint}' value {value} exceeds limits [{lower}, {upper}]")]
    JointLimitExceeded {
        joint: String,
        value: f64,
        lower: f64,
        upper: f64,
    },

    #[error("non-finite configuration value {value} for joint '{joint}'")]
    NonFiniteConfig { joint: String, value: f64 },

    #[error("gravity vector must be finite")]
    InvalidGravity,

    #[error("payload mass {mass_kg} kg or offset is invalid")]
    InvalidPayload { mass_kg: f64 },

    #[error("joint '{joint}' required torque {required_nm} N*m exceeds limit {limit_nm} N*m")]
    TorqueLimitExceeded {
        joint: String,
        required_nm: f64,
        limit_nm: f64,
    },

    #[error("invalid delta parameters: {detail}")]
    InvalidDeltaParams { detail: &'static str },

    #[error("delta target ({x}, {y}, {z}) is unreachable: {detail}")]
    UnreachableTarget {
        x: f64,
        y: f64,
        z: f64,
        detail: &'static str,
    },

    #[error("delta kinematics encountered singularity: {detail}")]
    DeltaSingularity { detail: &'static str },

    #[error("invalid path '{path}'")]
    InvalidPath { path: String },

    #[error("unit dimension mismatch: expected {expected:?}, got {actual:?}")]
    UnitDimensionMismatch { expected: Dims, actual: Dims },

    #[error("geometry error: {0}")]
    Geom(#[from] GeomError),

    #[error("math error: {0}")]
    Math(#[from] MathError),

    #[error("filesystem error: {0}")]
    Fs(#[from] FsError),

    #[error("unit error: {0}")]
    Unit(#[from] UnitError),
}
