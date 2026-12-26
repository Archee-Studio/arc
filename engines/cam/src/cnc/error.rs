use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum CncError {
    #[error("{what} must be positive, got {value}")]
    NotPositive { what: &'static str, value: f64 },
    #[error("{what} must be finite, got {value}")]
    NotFinite { what: &'static str, value: f64 },
    #[error("stepover {stepover} exceeds the tool diameter {diameter}")]
    StepoverTooLarge { stepover: f64, diameter: f64 },
    #[error("the pocket region is invalid: {reason}")]
    Region { reason: &'static str },
    #[error("the tool leaves no machinable pass in the pocket")]
    NoPass,
    #[error("line {line}: {message}")]
    Program { line: usize, message: String },
    #[error("unsupported g-code `{0}`")]
    Unsupported(String),
    #[error("a feed move has no feed rate")]
    MissingFeed,
    #[error("a rapid move needs a rapid feed for cycle time")]
    MissingRapidFeed,
    #[error("the program is empty")]
    EmptyProgram,
    #[error("the {what} needs more than the supported {limit} steps")]
    BeyondLimit { what: &'static str, limit: usize },
    #[error("the tool centre at ({x}, {y}) is closer than the tool radius to the pocket wall")]
    Gouge { x: f64, y: f64 },
    #[error("an arc is not provable: {reason}")]
    Arc { reason: &'static str },
    #[error("max engagement {0} must be in (0, pi]")]
    Engagement(f64),
}
