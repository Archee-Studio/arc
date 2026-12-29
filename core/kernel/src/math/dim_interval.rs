use crate::units::{Dims, UnitError};

use crate::math::error::MathError;
use crate::math::interval::Interval;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DimInterval {
    pub interval: Interval,
    pub dims: Dims,
}

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum DimMathError {
    #[error(transparent)]
    Unit(#[from] UnitError),
    #[error(transparent)]
    Math(#[from] MathError),
}

impl DimInterval {
    #[must_use]
    pub const fn new(interval: Interval, dims: Dims) -> Self {
        Self { interval, dims }
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, DimMathError> {
        if self.dims != rhs.dims {
            return Err(UnitError::DimensionMismatch {
                expected: self.dims,
                actual: rhs.dims,
            }
            .into());
        }
        Ok(Self {
            interval: self.interval + rhs.interval,
            dims: self.dims,
        })
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, DimMathError> {
        if self.dims != rhs.dims {
            return Err(UnitError::DimensionMismatch {
                expected: self.dims,
                actual: rhs.dims,
            }
            .into());
        }
        Ok(Self {
            interval: self.interval - rhs.interval,
            dims: self.dims,
        })
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, DimMathError> {
        let dims = self.dims.try_mul(rhs.dims)?;
        Ok(Self {
            interval: self.interval * rhs.interval,
            dims,
        })
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, DimMathError> {
        let dims = self.dims.try_div(rhs.dims)?;
        let interval = self.interval.try_div(rhs.interval)?;
        Ok(Self { interval, dims })
    }

    pub fn sqrt(self) -> Result<Self, DimMathError> {
        let dims = self.dims.try_nth_root(2)?;
        let interval = self.interval.sqrt()?;
        Ok(Self { interval, dims })
    }
}
