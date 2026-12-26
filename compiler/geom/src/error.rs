use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeomError {
    BadShape(&'static str),
    NoCut,
    NoBoundary,
    NoSolution(&'static str),
    Unsupported(&'static str),
}

impl fmt::Display for GeomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadShape(why) => write!(f, "not a valid shape: {why}"),
            Self::NoCut => f.write_str("no edge cuts the shape"),
            Self::NoBoundary => f.write_str("no boundary lies beyond the end"),
            Self::NoSolution(why) => write!(f, "no solution: {why}"),
            Self::Unsupported(what) => write!(f, "not supported: {what}"),
        }
    }
}

impl std::error::Error for GeomError {}
