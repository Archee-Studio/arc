use arc_kernel::geom::GeomError;
use arc_kernel::math::MathError;
use arc_kernel::units::UnitError;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum EvalError {
    #[error("parse error: {message}")]
    Parse { message: String },

    #[error("unknown name '{name}'")]
    UnknownName { name: String },

    #[error("unknown part '{name}'")]
    UnknownPart { name: String },

    #[error("unknown function '{name}'")]
    UnknownFunction { name: String },

    #[error("there is no file '{path}'")]
    MissingFile { path: String },

    #[error("'{name}' is used from '{path}', and there is no such file")]
    MissingImport { name: String, path: String },

    #[error("'{target}' has no input '{param}'")]
    UnknownParameter { target: String, param: String },

    #[error("'{target}' is given '{param}' twice")]
    RepeatedParameter { target: String, param: String },

    #[error("a {what} cannot be written in text; divide it by its unit, as in ${{size / (1 mm)}}")]
    Unwritable { what: &'static str },

    #[error("unknown layer '{name}'")]
    UnknownLayer { name: String },

    #[error("`{target}` needs `{wanted}`; choose a layer with `provide {{ ... }}`, layers that fit: {layers}")]
    MissingLayer {
        target: String,
        wanted: String,
        layers: String,
    },

    #[error("`{part}.{name}` is an unknown: {why}")]
    Unsolved {
        part: String,
        name: String,
        why: String,
    },

    #[error("cyclic binding detected involving '{name}'")]
    CyclicBinding { name: String },

    #[error("duplicate binding '{name}' in scope")]
    DuplicateBinding { name: String },

    #[error("recursion limit exceeded expanding part '{part}' at depth {depth} (max {max_depth})")]
    RecursionLimit {
        part: String,
        depth: usize,
        max_depth: usize,
    },

    #[error("evaluation fuel exhausted after {steps} steps (max {max_steps})")]
    StepLimit { steps: usize, max_steps: usize },

    #[error("arity mismatch calling '{target}': expected {expected}, got {actual}")]
    ArityMismatch {
        target: String,
        expected: usize,
        actual: usize,
    },

    #[error("`{target}` needs `{param}`")]
    MissingParameter { target: String, param: String },

    #[error("type mismatch: expected {expected}, got {actual}")]
    TypeMismatch {
        expected: &'static str,
        actual: &'static str,
    },

    #[error("invalid literal '{raw}'")]
    InvalidLiteral { raw: String },

    #[error("invalid operator '{op}' for operands")]
    InvalidOperator { op: &'static str },

    #[error("{message}")]
    NoLimits { message: String },

    #[error("division by zero")]
    DivisionByZero,

    #[error("index {index} out of bounds for list of length {len}")]
    IndexOutOfBounds { index: i64, len: usize },

    #[error("`{option}` gives {places} places for the {parts} parts of `{list}`; give one for each part, or one for all")]
    PlacesMissing {
        option: String,
        places: usize,
        list: String,
        parts: usize,
    },

    #[error("`{name}` is absent because `{cond}` is false; {fix}")]
    Absent {
        name: String,
        cond: String,
        fix: String,
    },

    #[error("missing field '{field}' on '{target}'")]
    MissingField { target: String, field: String },

    #[error("require failed at '{path}': {message}")]
    InvariantFailed { path: String, message: String },

    #[error("FEA not run: {reason}")]
    FeaNotRun { reason: String },

    #[error("no match arm matched scrutinee")]
    NoMatchingArm,

    #[error("empty path")]
    EmptyPath,

    #[error("unsupported expression: {what}")]
    Unsupported { what: &'static str },

    #[error(transparent)]
    Unit(#[from] UnitError),

    #[error(transparent)]
    Math(#[from] MathError),

    #[error(transparent)]
    Geom(#[from] GeomError),
}
