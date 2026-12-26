use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum CamError {
    #[error("a part id is empty")]
    EmptyId,
    #[error("{what} must be positive, got {value}")]
    NotPositive { what: &'static str, value: f64 },
    #[error("{what} must be finite, got {value}")]
    NotFinite { what: &'static str, value: f64 },
    #[error("{what} must not be negative, got {value}")]
    Negative { what: &'static str, value: f64 },
    #[error("the stock envelope is empty or inverted")]
    StockEnvelope,
    #[error("a fixture has no jaws or clamps")]
    FixtureEmpty,
    #[error("the fixture block {name} is empty or inverted")]
    FixtureBlock { name: String },
    #[error("the setup clearance {clearance} is below the retract plane {retract}")]
    ClearanceBelowRetract { clearance: f64, retract: f64 },
    #[error("a toolpath move is not finite")]
    NonFiniteMove,
    #[error("a feed move has no feed rate")]
    MissingFeed,
    #[error("an arc has no preceding point")]
    ArcWithoutStart,
    #[error("an arc leaves its Z plane")]
    ArcNotPlanar,
    #[error("an arc radius changes from {start} to {end}")]
    ArcRadius { start: f64, end: f64 },
}

impl CamError {
    pub fn as_message(&self) -> String {
        self.to_string()
    }
}
