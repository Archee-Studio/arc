use core::fmt;

use crate::units::error::UnitError;

pub const DIM_STEP: i16 = 6;

const BASE_SYMBOLS: [&str; 8] = ["m", "kg", "s", "A", "K", "mol", "cd", "rad"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dims(pub [i16; 8]);

impl Dims {
    pub const DIMENSIONLESS: Self = Self([0, 0, 0, 0, 0, 0, 0, 0]);
    pub const LENGTH: Self = Self([6, 0, 0, 0, 0, 0, 0, 0]);
    pub const MASS: Self = Self([0, 6, 0, 0, 0, 0, 0, 0]);
    pub const TIME: Self = Self([0, 0, 6, 0, 0, 0, 0, 0]);
    pub const CURRENT: Self = Self([0, 0, 0, 6, 0, 0, 0, 0]);
    pub const TEMPERATURE: Self = Self([0, 0, 0, 0, 6, 0, 0, 0]);
    pub const AMOUNT: Self = Self([0, 0, 0, 0, 0, 6, 0, 0]);
    pub const LUMINOUS: Self = Self([0, 0, 0, 0, 0, 0, 6, 0]);
    pub const ANGLE: Self = Self([0, 0, 0, 0, 0, 0, 0, 6]);

    pub const AREA: Self = Self([12, 0, 0, 0, 0, 0, 0, 0]);
    pub const VOLUME: Self = Self([18, 0, 0, 0, 0, 0, 0, 0]);
    pub const DENSITY: Self = Self([-18, 6, 0, 0, 0, 0, 0, 0]);
    pub const VELOCITY: Self = Self([6, 0, -6, 0, 0, 0, 0, 0]);
    pub const ACCELERATION: Self = Self([6, 0, -12, 0, 0, 0, 0, 0]);
    pub const ANGULAR_VELOCITY: Self = Self([0, 0, -6, 0, 0, 0, 0, 6]);
    pub const FREQUENCY: Self = Self([0, 0, -6, 0, 0, 0, 0, 0]);
    pub const FORCE: Self = Self([6, 6, -12, 0, 0, 0, 0, 0]);
    pub const TORQUE: Self = Self([12, 6, -12, 0, 0, 0, 0, -6]);
    pub const ENERGY: Self = Self([12, 6, -12, 0, 0, 0, 0, 0]);
    pub const PRESSURE: Self = Self([-6, 6, -12, 0, 0, 0, 0, 0]);
    pub const POWER: Self = Self([12, 6, -18, 0, 0, 0, 0, 0]);
    pub const MASS_FLOW: Self = Self([0, 6, -6, 0, 0, 0, 0, 0]);
    pub const HEAT_FLUX: Self = Self([0, 6, -18, 0, 0, 0, 0, 0]);
    pub const HEAT_TRANSFER_COEFF: Self = Self([0, 6, -18, 0, -6, 0, 0, 0]);
    pub const THERMAL_CONDUCTIVITY: Self = Self([6, 6, -18, 0, -6, 0, 0, 0]);
    pub const CHARGE: Self = Self([0, 0, 6, 6, 0, 0, 0, 0]);
    pub const VOLTAGE: Self = Self([12, 6, -18, -6, 0, 0, 0, 0]);
    pub const RESISTANCE: Self = Self([12, 6, -18, -12, 0, 0, 0, 0]);
    pub const CONDUCTANCE: Self = Self([-12, -6, 18, 12, 0, 0, 0, 0]);
    pub const CAPACITANCE: Self = Self([-12, -6, 24, 12, 0, 0, 0, 0]);
    pub const INDUCTANCE: Self = Self([12, 6, -12, -12, 0, 0, 0, 0]);
    pub const MAGNETIC_FLUX: Self = Self([12, 6, -12, -6, 0, 0, 0, 0]);
    pub const MAGNETIC_FLUX_DENSITY: Self = Self([0, 6, -12, -6, 0, 0, 0, 0]);
    pub const SOLID_ANGLE: Self = Self([0, 0, 0, 0, 0, 0, 0, 12]);
    pub const FRACTURE_TOUGHNESS: Self = Self([-3, 6, -12, 0, 0, 0, 0, 0]);
    pub const SECOND_MOMENT_AREA: Self = Self([24, 0, 0, 0, 0, 0, 0, 0]);

    #[must_use]
    pub const fn is_dimensionless(self) -> bool {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = self.0;
        a0 == 0 && a1 == 0 && a2 == 0 && a3 == 0 && a4 == 0 && a5 == 0 && a6 == 0 && a7 == 0
    }

    #[must_use]
    pub const fn checked_mul(self, other: Self) -> Option<Self> {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = self.0;
        let [b0, b1, b2, b3, b4, b5, b6, b7] = other.0;
        let (Some(c0), Some(c1), Some(c2), Some(c3)) = (
            a0.checked_add(b0),
            a1.checked_add(b1),
            a2.checked_add(b2),
            a3.checked_add(b3),
        ) else {
            return None;
        };
        let (Some(c4), Some(c5), Some(c6), Some(c7)) = (
            a4.checked_add(b4),
            a5.checked_add(b5),
            a6.checked_add(b6),
            a7.checked_add(b7),
        ) else {
            return None;
        };
        Some(Self([c0, c1, c2, c3, c4, c5, c6, c7]))
    }

    #[must_use]
    pub const fn checked_div(self, other: Self) -> Option<Self> {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = self.0;
        let [b0, b1, b2, b3, b4, b5, b6, b7] = other.0;
        let (Some(c0), Some(c1), Some(c2), Some(c3)) = (
            a0.checked_sub(b0),
            a1.checked_sub(b1),
            a2.checked_sub(b2),
            a3.checked_sub(b3),
        ) else {
            return None;
        };
        let (Some(c4), Some(c5), Some(c6), Some(c7)) = (
            a4.checked_sub(b4),
            a5.checked_sub(b5),
            a6.checked_sub(b6),
            a7.checked_sub(b7),
        ) else {
            return None;
        };
        Some(Self([c0, c1, c2, c3, c4, c5, c6, c7]))
    }

    #[must_use]
    pub const fn checked_pow_int(self, exp: i16) -> Option<Self> {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = self.0;
        let (Some(c0), Some(c1), Some(c2), Some(c3)) = (
            a0.checked_mul(exp),
            a1.checked_mul(exp),
            a2.checked_mul(exp),
            a3.checked_mul(exp),
        ) else {
            return None;
        };
        let (Some(c4), Some(c5), Some(c6), Some(c7)) = (
            a4.checked_mul(exp),
            a5.checked_mul(exp),
            a6.checked_mul(exp),
            a7.checked_mul(exp),
        ) else {
            return None;
        };
        Some(Self([c0, c1, c2, c3, c4, c5, c6, c7]))
    }

    #[must_use]
    pub const fn checked_nth_root(self, root: i16) -> Option<Self> {
        if root <= 0 {
            return None;
        }
        let [a0, a1, a2, a3, a4, a5, a6, a7] = self.0;
        if a0 % root != 0
            || a1 % root != 0
            || a2 % root != 0
            || a3 % root != 0
            || a4 % root != 0
            || a5 % root != 0
            || a6 % root != 0
            || a7 % root != 0
        {
            return None;
        }
        Some(Self([
            a0 / root,
            a1 / root,
            a2 / root,
            a3 / root,
            a4 / root,
            a5 / root,
            a6 / root,
            a7 / root,
        ]))
    }

    pub fn checked_pow_rational(self, num: i16, den: i16) -> Result<Self, UnitError> {
        if den == 0 {
            return Err(UnitError::ZeroExponentDenominator);
        }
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
        let rooted = self.try_nth_root(rd)?;
        rooted.try_pow_int(rn)
    }

    pub fn try_mul(self, other: Self) -> Result<Self, UnitError> {
        self.checked_mul(other).ok_or(UnitError::DimOverflow)
    }

    pub fn try_div(self, other: Self) -> Result<Self, UnitError> {
        self.checked_div(other).ok_or(UnitError::DimOverflow)
    }

    pub fn try_pow_int(self, exp: i16) -> Result<Self, UnitError> {
        self.checked_pow_int(exp).ok_or(UnitError::DimOverflow)
    }

    pub fn try_nth_root(self, root: i16) -> Result<Self, UnitError> {
        self.checked_nth_root(root)
            .ok_or(UnitError::NonExactRoot { dims: self, root })
    }

    #[must_use]
    pub const fn to_le_bytes(self) -> [u8; 16] {
        let [a0, a1, a2, a3, a4, a5, a6, a7] = self.0;
        let [b0, b1] = a0.to_le_bytes();
        let [b2, b3] = a1.to_le_bytes();
        let [b4, b5] = a2.to_le_bytes();
        let [b6, b7] = a3.to_le_bytes();
        let [b8, b9] = a4.to_le_bytes();
        let [b10, b11] = a5.to_le_bytes();
        let [b12, b13] = a6.to_le_bytes();
        let [b14, b15] = a7.to_le_bytes();
        [
            b0, b1, b2, b3, b4, b5, b6, b7, b8, b9, b10, b11, b12, b13, b14, b15,
        ]
    }

    #[must_use]
    pub const fn from_le_bytes(bytes: [u8; 16]) -> Self {
        let [
            b0,
            b1,
            b2,
            b3,
            b4,
            b5,
            b6,
            b7,
            b8,
            b9,
            b10,
            b11,
            b12,
            b13,
            b14,
            b15,
        ] = bytes;
        Self([
            i16::from_le_bytes([b0, b1]),
            i16::from_le_bytes([b2, b3]),
            i16::from_le_bytes([b4, b5]),
            i16::from_le_bytes([b6, b7]),
            i16::from_le_bytes([b8, b9]),
            i16::from_le_bytes([b10, b11]),
            i16::from_le_bytes([b12, b13]),
            i16::from_le_bytes([b14, b15]),
        ])
    }
}

pub(crate) fn gcd_i16(a: i16, b: i16) -> i16 {
    let mut x = a.unsigned_abs();
    let mut y = b.unsigned_abs();
    while y != 0 {
        let t = x % y;
        x = y;
        y = t;
    }
    i16::try_from(x).unwrap_or(1)
}

fn fmt_dim_factor(f: &mut fmt::Formatter<'_>, sym: &str, mag: i16) -> fmt::Result {
    let g = gcd_i16(mag, DIM_STEP);
    let num = mag / g;
    let den = DIM_STEP / g;
    if den == 1 {
        if num == 1 {
            write!(f, "{sym}")
        } else {
            write!(f, "{sym}^{num}")
        }
    } else {
        write!(f, "{sym}^({num}/{den})")
    }
}

impl fmt::Display for Dims {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut pos_count = 0usize;
        let mut neg_count = 0usize;
        for (sym, &exp) in BASE_SYMBOLS.iter().zip(self.0.iter()) {
            if exp > 0 {
                if pos_count > 0 {
                    write!(f, "*")?;
                }
                fmt_dim_factor(f, sym, exp)?;
                pos_count = pos_count.saturating_add(1);
            } else if exp < 0 {
                neg_count = neg_count.saturating_add(1);
            }
        }
        if pos_count == 0 && neg_count == 0 {
            return write!(f, "1");
        }
        if pos_count == 0 {
            write!(f, "1")?;
        }
        if neg_count > 0 {
            for (sym, &exp) in BASE_SYMBOLS.iter().zip(self.0.iter()) {
                if exp < 0 {
                    write!(f, "/")?;
                    let mag = exp.checked_abs().unwrap_or(i16::MAX);
                    fmt_dim_factor(f, sym, mag)?;
                }
            }
        }
        Ok(())
    }
}
