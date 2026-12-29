use core::f64::consts::PI;

use crate::units::dims::Dims;
use crate::units::error::UnitError;
use crate::units::quantity::Unit;

const CELSIUS_OFFSET: f64 = 273.15;
const FAHRENHEIT_FACTOR: f64 = 5.0 / 9.0;
const FAHRENHEIT_OFFSET: f64 = 459.67 * 5.0 / 9.0;

#[derive(Clone, Copy)]
struct UnitSpec {
    dims: Dims,
    factor: f64,
    offset: f64,
    prefixable: bool,
}

const fn linear(dims: Dims, factor: f64, prefixable: bool) -> UnitSpec {
    UnitSpec {
        dims,
        factor,
        offset: 0.0,
        prefixable,
    }
}

fn lookup_exact(sym: &str) -> Option<UnitSpec> {
    match sym {
        "m" => Some(linear(Dims::LENGTH, 1.0, true)),
        "g" => Some(linear(Dims::MASS, 1e-3, true)),
        "kg" => Some(linear(Dims::MASS, 1.0, false)),
        "t" => Some(linear(Dims::MASS, 1e3, false)),
        "s" => Some(linear(Dims::TIME, 1.0, true)),
        "min" => Some(linear(Dims::TIME, 60.0, false)),
        "h" | "hr" => Some(linear(Dims::TIME, 3600.0, false)),
        "day" => Some(linear(Dims::TIME, 86400.0, false)),
        "A" => Some(linear(Dims::CURRENT, 1.0, true)),
        "K" => Some(linear(Dims::TEMPERATURE, 1.0, true)),
        "dK" | "dC" | "Δ°C" => Some(linear(Dims::TEMPERATURE, 1.0, false)),
        "dF" | "Δ°F" => Some(linear(Dims::TEMPERATURE, FAHRENHEIT_FACTOR, false)),
        "degC" | "°C" => Some(UnitSpec {
            dims: Dims::TEMPERATURE,
            factor: 1.0,
            offset: CELSIUS_OFFSET,
            prefixable: false,
        }),
        "degF" | "°F" => Some(UnitSpec {
            dims: Dims::TEMPERATURE,
            factor: FAHRENHEIT_FACTOR,
            offset: FAHRENHEIT_OFFSET,
            prefixable: false,
        }),
        "mol" => Some(linear(Dims::AMOUNT, 1.0, true)),
        "cd" => Some(linear(Dims::LUMINOUS, 1.0, true)),
        "rad" => Some(linear(Dims::ANGLE, 1.0, true)),
        "deg" => Some(linear(Dims::ANGLE, PI / 180.0, false)),
        "sr" => Some(linear(Dims::SOLID_ANGLE, 1.0, true)),
        "rev" => Some(linear(Dims::ANGLE, 2.0 * PI, false)),
        "rpm" => Some(linear(Dims::ANGULAR_VELOCITY, 2.0 * PI / 60.0, false)),
        "Hz" => Some(linear(Dims::FREQUENCY, 1.0, true)),
        "N" => Some(linear(Dims::FORCE, 1.0, true)),
        "Nm" => Some(linear(Dims::TORQUE, 1.0, false)),
        "Pa" => Some(linear(Dims::PRESSURE, 1.0, true)),
        "bar" => Some(linear(Dims::PRESSURE, 1e5, true)),
        "atm" => Some(linear(Dims::PRESSURE, 101_325.0, false)),
        "psi" => Some(linear(Dims::PRESSURE, 6_894.757_293_168_361, false)),
        "J" => Some(linear(Dims::ENERGY, 1.0, true)),
        "W" => Some(linear(Dims::POWER, 1.0, true)),
        "C" => Some(linear(Dims::CHARGE, 1.0, true)),
        "V" => Some(linear(Dims::VOLTAGE, 1.0, true)),
        "F" => Some(linear(Dims::CAPACITANCE, 1.0, true)),
        "Ohm" | "ohm" | "Ω" => Some(linear(Dims::RESISTANCE, 1.0, true)),
        "S" => Some(linear(Dims::CONDUCTANCE, 1.0, true)),
        "Wb" => Some(linear(Dims::MAGNETIC_FLUX, 1.0, true)),
        "T" => Some(linear(Dims::MAGNETIC_FLUX_DENSITY, 1.0, true)),
        "H" => Some(linear(Dims::INDUCTANCE, 1.0, true)),
        "L" | "l" => Some(linear(Dims::VOLUME, 1e-3, true)),
        "in" | "inch" => Some(linear(Dims::LENGTH, 0.0254, false)),
        "ft" => Some(linear(Dims::LENGTH, 0.3048, false)),
        "lbm" => Some(linear(Dims::MASS, 0.453_592_37, false)),
        "lbf" => Some(linear(Dims::FORCE, 4.448_221_615_260_5, false)),
        _ => None,
    }
}

fn si_prefix(prefix: &str) -> Option<f64> {
    match prefix {
        "f" => Some(1e-15),
        "p" => Some(1e-12),
        "n" => Some(1e-9),
        "u" | "µ" | "μ" => Some(1e-6),
        "m" => Some(1e-3),
        "c" => Some(1e-2),
        "d" => Some(1e-1),
        "k" => Some(1e3),
        "M" => Some(1e6),
        "G" => Some(1e9),
        "T" => Some(1e12),
        _ => None,
    }
}

fn resolve_atom_symbol(sym: &str) -> Option<UnitSpec> {
    if let Some(spec) = lookup_exact(sym) {
        return Some(spec);
    }
    let mut chars = sym.char_indices();
    let (_, first_ch) = chars.next()?;
    let (rest_idx, _) = chars.next()?;
    let prefix = sym.get(..rest_idx)?;
    let rest = sym.get(rest_idx..)?;
    if first_ch == 'd' && (rest == "K" || rest == "C" || rest == "F") {
        return None;
    }
    let mult = si_prefix(prefix)?;
    let base = lookup_exact(rest)?;
    if !base.prefixable {
        return None;
    }
    Some(UnitSpec {
        dims: base.dims,
        factor: base.factor * mult,
        offset: 0.0,
        prefixable: false,
    })
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

#[derive(Clone, Copy)]
struct ParsedFactor {
    dims: Dims,
    factor: f64,
    offset: f64,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn err(&self, reason: &'static str) -> UnitError {
        UnitError::ParseError {
            input: self.input.to_owned(),
            pos: self.pos,
            reason,
        }
    }

    fn remaining(&self) -> &'a str {
        self.input.get(self.pos..).unwrap_or("")
    }

    fn skip_ws(&mut self) {
        for ch in self.remaining().chars() {
            if ch.is_ascii_whitespace() {
                self.pos = self.pos.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
    }

    fn peek_char(&self) -> Option<char> {
        self.remaining().chars().next()
    }

    fn bump_char(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos = self.pos.saturating_add(ch.len_utf8());
        Some(ch)
    }

    fn parse_expr(&mut self) -> Result<ParsedFactor, UnitError> {
        let mut acc = self.parse_term()?;
        loop {
            self.skip_ws();
            let op = match self.peek_char() {
                Some('*' | '·') => {
                    let _ = self.bump_char();
                    '*'
                }
                Some('/') => {
                    let _ = self.bump_char();
                    '/'
                }
                _ => break,
            };
            let rhs = self.parse_term()?;
            if acc.offset != 0.0 {
                return Err(UnitError::AffineMulDiv { dims: acc.dims });
            }
            if rhs.offset != 0.0 {
                return Err(UnitError::AffineMulDiv { dims: rhs.dims });
            }
            acc = match op {
                '*' => ParsedFactor {
                    dims: acc.dims.try_mul(rhs.dims)?,
                    factor: acc.factor * rhs.factor,
                    offset: 0.0,
                },
                _ => ParsedFactor {
                    dims: acc.dims.try_div(rhs.dims)?,
                    factor: acc.factor / rhs.factor,
                    offset: 0.0,
                },
            };
        }
        Ok(acc)
    }

    fn parse_term(&mut self) -> Result<ParsedFactor, UnitError> {
        let base = self.parse_atom()?;
        let (num, den) = if self.peek_char().is_some_and(|c| c.is_ascii_digit()) {
            (self.parse_signed_i16()?, 1)
        } else {
            self.skip_ws();
            if self.peek_char() != Some('^') {
                return Ok(base);
            }
            let _ = self.bump_char();
            self.parse_exponent()?
        };
        if num == 1 && den == 1 {
            return Ok(base);
        }
        if base.offset != 0.0 {
            return Err(UnitError::AffineMulDiv { dims: base.dims });
        }
        let dims = base.dims.checked_pow_rational(num, den)?;
        let exp = f64::from(num) / f64::from(den);
        let factor = base.factor.powf(exp);
        if !factor.is_finite() || factor <= 0.0 {
            return Err(UnitError::NonFiniteValue);
        }
        Ok(ParsedFactor {
            dims,
            factor,
            offset: 0.0,
        })
    }

    fn parse_atom(&mut self) -> Result<ParsedFactor, UnitError> {
        self.skip_ws();
        match self.peek_char() {
            Some('(') => {
                let _ = self.bump_char();
                let inner = self.parse_expr()?;
                self.skip_ws();
                if self.bump_char() != Some(')') {
                    return Err(self.err("expected closing ')'"));
                }
                Ok(inner)
            }
            Some('1') => {
                let _ = self.bump_char();
                if matches!(self.peek_char(), Some('0'..='9')) {
                    return Err(self.err("unexpected numeric literal"));
                }
                Ok(ParsedFactor {
                    dims: Dims::DIMENSIONLESS,
                    factor: 1.0,
                    offset: 0.0,
                })
            }
            Some(_) => {
                let sym = self.parse_ident()?;
                let spec = resolve_atom_symbol(sym).ok_or_else(|| self.err("unknown unit symbol"))?;
                Ok(ParsedFactor {
                    dims: spec.dims,
                    factor: spec.factor,
                    offset: spec.offset,
                })
            }
            None => Err(self.err("unexpected end of input")),
        }
    }

    fn parse_ident(&mut self) -> Result<&'a str, UnitError> {
        let start = self.pos;
        for ch in self.remaining().chars() {
            if ch.is_alphabetic() || ch == '°' || ch == 'Δ' || ch == 'Ω' || ch == 'µ' || ch == 'μ'
            {
                self.pos = self.pos.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(self.err("expected unit symbol"));
        }
        self.input
            .get(start..self.pos)
            .ok_or_else(|| self.err("invalid UTF-8 boundary"))
    }

    fn parse_exponent(&mut self) -> Result<(i16, i16), UnitError> {
        self.skip_ws();
        if self.peek_char() == Some('(') {
            let _ = self.bump_char();
            let num = self.parse_signed_i16()?;
            self.skip_ws();
            let den = if self.peek_char() == Some('/') {
                let _ = self.bump_char();
                let d = self.parse_signed_i16()?;
                if d <= 0 {
                    return Err(self.err("exponent denominator must be positive"));
                }
                d
            } else {
                1
            };
            self.skip_ws();
            if self.bump_char() != Some(')') {
                return Err(self.err("expected closing ')' in exponent"));
            }
            Ok((num, den))
        } else {
            let num = self.parse_signed_i16()?;
            Ok((num, 1))
        }
    }

    fn parse_signed_i16(&mut self) -> Result<i16, UnitError> {
        self.skip_ws();
        let start = self.pos;
        if matches!(self.peek_char(), Some('+' | '-')) {
            let _ = self.bump_char();
        }
        let digit_start = self.pos;
        for ch in self.remaining().chars() {
            if ch.is_ascii_digit() {
                self.pos = self.pos.saturating_add(ch.len_utf8());
            } else {
                break;
            }
        }
        if self.pos == digit_start {
            return Err(self.err("expected integer exponent"));
        }
        let slice = self
            .input
            .get(start..self.pos)
            .ok_or_else(|| self.err("invalid exponent slice"))?;
        slice
            .parse::<i16>()
            .map_err(|parse_err| {
                let _ = parse_err;
                self.err("exponent out of i16 range")
            })
    }
}

pub fn parse_unit(input: &str) -> Result<Unit, UnitError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(UnitError::ParseError {
            input: input.to_owned(),
            pos: 0,
            reason: "empty unit string",
        });
    }
    let mut parser = Parser::new(trimmed);
    let parsed = parser.parse_expr()?;
    parser.skip_ws();
    if parser.pos != trimmed.len() {
        return Err(parser.err("unexpected trailing token"));
    }
    Unit::new(trimmed, parsed.dims, parsed.factor, parsed.offset)
}
