use crate::units::dims::Dims;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UnitError {
    #[error("SI-8 dimension exponent overflow")]
    DimOverflow,
    #[error("cannot take exact {root}th root of dimension {dims}")]
    NonExactRoot { dims: Dims, root: i16 },
    #[error("zero denominator in rational dimension exponent")]
    ZeroExponentDenominator,
    #[error("dimension mismatch: expected {expected}, got {actual}")]
    DimensionMismatch { expected: Dims, actual: Dims },
    #[error("cannot add two affine quantities of dimension {dims}")]
    AffineAdd { dims: Dims },
    #[error("cannot multiply, divide, or exponentiate affine quantity of dimension {dims}")]
    AffineMulDiv { dims: Dims },
    #[error("cannot mix affine and linear quantities of dimension {dims}")]
    MixedAffineLinear { dims: Dims },
    #[error("invalid unit expression '{input}' at byte {pos}: {reason}")]
    ParseError {
        input: String,
        pos: usize,
        reason: &'static str,
    },
    #[error("non-finite scalar value")]
    NonFiniteValue,
}
