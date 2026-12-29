use crate::units::dims::{Dims, gcd_i16};
use crate::units::error::UnitError;

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub name: String,
    pub dims: Dims,
    pub factor: f64,
    pub offset: f64,
}

impl Unit {
    pub fn new(name: impl Into<String>, dims: Dims, factor: f64, offset: f64) -> Result<Self, UnitError> {
        if !factor.is_finite() || factor <= 0.0 || !offset.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        Ok(Self {
            name: name.into(),
            dims,
            factor,
            offset,
        })
    }

    #[must_use]
    pub fn is_affine(&self) -> bool {
        self.offset != 0.0
    }

    #[must_use]
    pub fn to_base(&self, value: f64) -> f64 {
        value * self.factor + self.offset
    }

    #[must_use]
    pub fn from_base(&self, base: f64) -> f64 {
        (base - self.offset) / self.factor
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantity {
    pub base: f64,
    pub dims: Dims,
    pub is_affine: bool,
}

impl Quantity {
    pub fn new(base: f64, dims: Dims, is_affine: bool) -> Result<Self, UnitError> {
        if !base.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        Ok(Self {
            base,
            dims,
            is_affine,
        })
    }

    pub fn dimensionless(value: f64) -> Result<Self, UnitError> {
        Self::new(value, Dims::DIMENSIONLESS, false)
    }

    pub fn from_unit(value: f64, unit: &Unit) -> Result<Self, UnitError> {
        if !value.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        let base = unit.to_base(value);
        Self::new(base, unit.dims, unit.is_affine())
    }

    pub fn from_absolute_temp_kelvin(kelvin: f64) -> Result<Self, UnitError> {
        Self::new(kelvin, Dims::TEMPERATURE, true)
    }

    pub fn as_affine_temp(self) -> Result<Self, UnitError> {
        if self.dims != Dims::TEMPERATURE {
            return Err(UnitError::DimensionMismatch {
                expected: Dims::TEMPERATURE,
                actual: self.dims,
            });
        }
        Ok(Self {
            base: self.base,
            dims: self.dims,
            is_affine: true,
        })
    }

    pub fn in_unit(self, unit: &Unit) -> Result<f64, UnitError> {
        if self.dims != unit.dims {
            return Err(UnitError::DimensionMismatch {
                expected: unit.dims,
                actual: self.dims,
            });
        }
        if unit.is_affine() && !self.is_affine {
            return Err(UnitError::MixedAffineLinear { dims: self.dims });
        }
        let val = unit.from_base(self.base);
        if !val.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        Ok(val)
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, UnitError> {
        if self.dims != rhs.dims {
            return Err(UnitError::DimensionMismatch {
                expected: self.dims,
                actual: rhs.dims,
            });
        }
        match (self.is_affine, rhs.is_affine) {
            (true, true) => Err(UnitError::AffineAdd { dims: self.dims }),
            (true, false) | (false, true) => Self::new(self.base + rhs.base, self.dims, true),
            (false, false) => Self::new(self.base + rhs.base, self.dims, false),
        }
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, UnitError> {
        if self.dims != rhs.dims {
            return Err(UnitError::DimensionMismatch {
                expected: self.dims,
                actual: rhs.dims,
            });
        }
        match (self.is_affine, rhs.is_affine) {
            (true, true) => Self::new(self.base - rhs.base, self.dims, false),
            (true, false) => Self::new(self.base - rhs.base, self.dims, true),
            (false, true) => Err(UnitError::MixedAffineLinear { dims: self.dims }),
            (false, false) => Self::new(self.base - rhs.base, self.dims, false),
        }
    }

    pub fn checked_mul(self, rhs: Self) -> Result<Self, UnitError> {
        if self.is_affine {
            return Err(UnitError::AffineMulDiv { dims: self.dims });
        }
        if rhs.is_affine {
            return Err(UnitError::AffineMulDiv { dims: rhs.dims });
        }
        let dims = self.dims.try_mul(rhs.dims)?;
        Self::new(self.base * rhs.base, dims, false)
    }

    pub fn checked_div(self, rhs: Self) -> Result<Self, UnitError> {
        if self.is_affine {
            return Err(UnitError::AffineMulDiv { dims: self.dims });
        }
        if rhs.is_affine {
            return Err(UnitError::AffineMulDiv { dims: rhs.dims });
        }
        let dims = self.dims.try_div(rhs.dims)?;
        Self::new(self.base / rhs.base, dims, false)
    }

    pub fn checked_pow_int(self, exp: i16) -> Result<Self, UnitError> {
        if self.is_affine {
            return Err(UnitError::AffineMulDiv { dims: self.dims });
        }
        let dims = self.dims.try_pow_int(exp)?;
        Self::new(self.base.powi(i32::from(exp)), dims, false)
    }

    pub fn checked_pow_rational(self, num: i16, den: i16) -> Result<Self, UnitError> {
        if self.is_affine {
            return Err(UnitError::AffineMulDiv { dims: self.dims });
        }
        if !self.base.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        let dims = self.dims.checked_pow_rational(num, den)?;
        let (n, d) = if den < 0 {
            let neg_n = num.checked_neg().ok_or(UnitError::DimOverflow)?;
            let neg_d = den.checked_neg().ok_or(UnitError::DimOverflow)?;
            (neg_n, neg_d)
        } else {
            (num, den)
        };
        let g = gcd_i16(n, d);
        let rn = n / g;
        let rd = d / g;
        if rn == 0 {
            return Self::new(1.0, dims, false);
        }
        if self.base == 0.0 {
            return if rn < 0 {
                Err(UnitError::NonFiniteValue)
            } else {
                Self::new(0.0, dims, false)
            };
        }
        let val = if self.base < 0.0 {
            if rd % 2 == 0 {
                return Err(UnitError::NonFiniteValue);
            }
            let mag = pow_pos_rational(-self.base, rn, rd);
            if rn.unsigned_abs() % 2 == 1 { -mag } else { mag }
        } else {
            pow_pos_rational(self.base, rn, rd)
        };
        Self::new(val, dims, false)
    }

    pub fn scale(self, scalar: f64) -> Result<Self, UnitError> {
        if self.is_affine {
            return Err(UnitError::AffineMulDiv { dims: self.dims });
        }
        if !scalar.is_finite() {
            return Err(UnitError::NonFiniteValue);
        }
        Self::new(self.base * scalar, self.dims, false)
    }
}

fn pow_pos_rational(base: f64, rn: i16, rd: i16) -> f64 {
    let mag = match rd {
        1 => base.powi(i32::from(rn.unsigned_abs())),
        2 => base.sqrt().powi(i32::from(rn.unsigned_abs())),
        3 => base.cbrt().powi(i32::from(rn.unsigned_abs())),
        _ => base.powf(f64::from(rn.unsigned_abs()) / f64::from(rd)),
    };
    if rn < 0 { 1.0 / mag } else { mag }
}
