pub const DIM_STEP: i16 = 6;

pub type Dims = [i16; 5];

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub name: String,
    pub dims: Dims,
    pub factor: f64,
    pub offset: f64,
}

impl Unit {
    #[must_use]
    pub const fn is_affine(&self) -> bool {
        self.offset.abs() > 0.0
    }

    #[must_use]
    pub fn to_base(&self, value: f64) -> f64 {
        value.mul_add(self.factor, self.offset)
    }

    #[must_use]
    pub fn from_base(&self, base: f64) -> f64 {
        (base - self.offset) / self.factor
    }
}

struct UnitSpec {
    name: &'static str,
    dims: Dims,
    factor: f64,
    offset: f64,
}

const fn linear(name: &'static str, dims: Dims, factor: f64) -> UnitSpec {
    UnitSpec {
        name,
        dims,
        factor,
        offset: 0.0,
    }
}

const fn aliased(
    name: &'static str,
    _aliases: &'static [&'static str],
    dims: Dims,
    factor: f64,
) -> UnitSpec {
    UnitSpec {
        name,
        dims,
        factor,
        offset: 0.0,
    }
}

const fn affine(
    name: &'static str,
    _aliases: &'static [&'static str],
    dims: Dims,
    factor: f64,
    offset: f64,
) -> UnitSpec {
    UnitSpec {
        name,
        dims,
        factor,
        offset,
    }
}

const ONE: Dims = [0; 5];
const LENGTH: Dims = [6, 0, 0, 0, 0];
const MASS: Dims = [0, 6, 0, 0, 0];
const TIME: Dims = [0, 0, 6, 0, 0];
const HEAT: Dims = [0, 0, 0, 6, 0];
const ANGLE: Dims = [0, 0, 0, 0, 6];
const FORCE: Dims = [6, 6, -12, 0, 0];
const TORQUE: Dims = [12, 6, -12, 0, 0];
const ENERGY: Dims = [12, 6, -12, 0, 6];
const STRESS: Dims = [-6, 6, -12, 0, 0];
const POWER: Dims = [12, 6, -18, 0, 0];
const RATE: Dims = [0, 0, -6, 0, 6];
const FREQUENCY: Dims = [0, 0, -6, 0, 0];
const VELOCITY: Dims = [6, 0, -6, 0, 0];
const ACCELERATION: Dims = [6, 0, -12, 0, 0];
const VOLUME: Dims = [18, 0, 0, 0, 0];
const KIN_VISC: Dims = [12, 0, -6, 0, 0];

const UNITS: [UnitSpec; 49] = [
    aliased("um", &["\u{00b5}m", "\u{03bc}m"], LENGTH, 1e-3),
    linear("mm", LENGTH, 1.0),
    linear("cm", LENGTH, 10.0),
    linear("m", LENGTH, 1e3),
    aliased("in", &["inch"], LENGTH, 25.4),
    linear("ft", LENGTH, 304.8),
    linear("g", MASS, 1e-3),
    linear("kg", MASS, 1.0),
    linear("t", MASS, 1e3),
    aliased("lb", &["lbm"], MASS, 0.453_592_37),
    linear("ms", TIME, 1e-3),
    linear("s", TIME, 1.0),
    linear("min", TIME, 60.0),
    linear("h", TIME, 3600.0),
    linear("K", HEAT, 1.0),
    linear("dC", HEAT, 1.0),
    linear("dF", HEAT, 5.0 / 9.0),
    affine("degC", &["\u{00b0}C"], HEAT, 1.0, 273.15),
    affine("degF", &["\u{00b0}F"], HEAT, 5.0 / 9.0, 459.67 * 5.0 / 9.0),
    linear("rad", ANGLE, 1.0),
    aliased("deg", &["\u{00b0}"], ANGLE, std::f64::consts::PI / 180.0),
    linear("turn", ANGLE, std::f64::consts::TAU),
    linear("N", FORCE, 1e3),
    linear("kN", FORCE, 1e6),
    linear("MN", FORCE, 1e9),
    linear("lbf", FORCE, 4_448.221_615_260_5),
    linear("Nmm", TORQUE, 1e3),
    linear("Nm", TORQUE, 1e6),
    linear("kNm", TORQUE, 1e9),
    linear("J", ENERGY, 1e6),
    linear("kJ", ENERGY, 1e9),
    linear("Pa", STRESS, 1e-3),
    linear("kPa", STRESS, 1.0),
    linear("bar", STRESS, 100.0),
    linear("MPa", STRESS, 1e3),
    linear("GPa", STRESS, 1e6),
    linear("psi", STRESS, 6.894_757_293_168_361),
    linear("ksi", STRESS, 6_894.757_293_168_361),
    linear("W", POWER, 1e6),
    linear("kW", POWER, 1e9),
    linear("rpm", RATE, std::f64::consts::TAU / 60.0),
    linear("Hz", FREQUENCY, 1.0),
    linear("kHz", FREQUENCY, 1e3),
    linear("MHz", FREQUENCY, 1e6),
    linear("mps", VELOCITY, 1e3),
    linear("L", VOLUME, 1e6),
    linear("mL", VOLUME, 1e3),
    linear("cSt", KIN_VISC, 1.0),
    linear("percent", ONE, 1e-2),
];

fn atom_index(bytes: &[u8]) -> Option<usize> {
    match bytes.len() {
        1 => match bytes.first()? {
            b'm' => Some(3),
            b'g' => Some(6),
            b't' => Some(8),
            b's' => Some(11),
            b'h' => Some(13),
            b'K' => Some(14),
            b'N' => Some(22),
            b'J' => Some(29),
            b'W' => Some(38),
            b'L' => Some(45),
            _ => None,
        },
        2 => match bytes {
            b"um" => Some(0),
            b"mm" => Some(1),
            b"cm" => Some(2),
            b"in" => Some(4),
            b"ft" => Some(5),
            b"kg" => Some(7),
            b"lb" => Some(9),
            b"ms" => Some(10),
            b"dC" => Some(15),
            b"dF" => Some(16),
            b"kN" => Some(23),
            b"MN" => Some(24),
            b"Nm" => Some(27),
            b"kJ" => Some(30),
            b"Pa" => Some(31),
            b"kW" => Some(39),
            b"Hz" => Some(41),
            b"mL" => Some(46),
            [0xc2, 0xb0] => Some(20),
            _ => None,
        },
        3 => match bytes {
            b"min" => Some(12),
            b"rad" => Some(19),
            b"deg" => Some(20),
            b"lbf" => Some(25),
            b"lbm" => Some(9),
            b"Nmm" => Some(26),
            b"kNm" => Some(28),
            b"kPa" => Some(32),
            b"bar" => Some(33),
            b"MPa" => Some(34),
            b"GPa" => Some(35),
            b"psi" => Some(36),
            b"ksi" => Some(37),
            b"rpm" => Some(40),
            b"kHz" => Some(42),
            b"MHz" => Some(43),
            b"mps" => Some(44),
            b"cSt" => Some(47),
            [0xc2, 0xb5, b'm'] | [0xce, 0xbc, b'm'] => Some(0),
            [0xc2, 0xb0, b'C'] => Some(17),
            [0xc2, 0xb0, b'F'] => Some(18),
            _ => None,
        },
        4 => match bytes {
            b"degC" => Some(17),
            b"degF" => Some(18),
            b"turn" => Some(21),
            b"inch" => Some(4),
            _ => None,
        },
        7 if bytes == b"percent" => Some(48),
        _ => None,
    }
}

pub(crate) fn atom_bytes(bytes: &[u8]) -> Option<(Dims, f64, f64)> {
    let spec = UNITS.get(atom_index(bytes)?)?;
    Some((spec.dims, spec.factor, spec.offset))
}

pub(crate) fn accumulate(sum: i16, power: i16, dim: i16) -> Option<i16> {
    sum.checked_add(power.checked_mul(dim)?)
}

fn apply_scaled(
    dims: &mut Dims,
    factor: &mut f64,
    term_dims: Dims,
    term_factor: f64,
    exp: i16,
) -> Option<()> {
    for (sum, dim) in dims.iter_mut().zip(term_dims) {
        *sum = accumulate(*sum, exp, dim)?;
    }
    *factor *= term_factor.powi(i32::from(exp));
    (factor.is_finite() && *factor > 0.0).then_some(())
}

fn parse_unit_power_bytes(bytes: &[u8]) -> Option<(i16, &[u8])> {
    let Some((&b'^', after)) = bytes.split_first() else {
        return Some((1, bytes));
    };
    let end = after
        .iter()
        .position(|b| !b.is_ascii_digit() && *b != b'-')
        .unwrap_or(after.len());
    let digits = after.get(..end)?;
    let tail = after.get(end..)?;
    if digits.is_empty() || digits.starts_with(b"--") {
        return None;
    }
    let power = if digits.len() <= 4 {
        let (neg, body) = match digits.split_first() {
            Some((&b'-', rest)) => (true, rest),
            _ => (false, digits),
        };
        if body.is_empty() {
            return None;
        }
        let mut val = 0_i16;
        for &b in body {
            if !b.is_ascii_digit() {
                return None;
            }
            val = val.checked_mul(10)?.checked_add(i16::from(b - b'0'))?;
        }
        if neg { -val } else { val }
    } else {
        std::str::from_utf8(digits).ok()?.parse::<i16>().ok()?
    };
    (-6..=6).contains(&power).then_some((power, tail))
}

fn parse_unit_group_bytes(bytes: &[u8], depth: usize) -> Option<(Dims, f64, &[u8])> {
    if depth > 8 || bytes.is_empty() {
        return None;
    }
    let mut dims = ONE;
    let mut factor = 1.0;
    let mut sign = 1_i16;
    let mut rest = bytes;
    loop {
        let (item_dims, item_factor, after_item) = match rest.split_first() {
            Some((&b'(', inner)) => {
                let (d, f, rem) = parse_unit_group_bytes(inner, depth + 1)?;
                let (&b')', after) = rem.split_first()? else {
                    return None;
                };
                (d, f, after)
            }
            _ => {
                let end = rest
                    .iter()
                    .position(|b| matches!(*b, b'*' | b'/' | b'^' | b')'))
                    .unwrap_or(rest.len());
                let name = rest.get(..end)?;
                let rem = rest.get(end..)?;
                if name.is_empty() {
                    return None;
                }
                let (d, f, offset) = atom_bytes(name)?;
                if offset.abs() > 0.0 {
                    return None;
                }
                (d, f, rem)
            }
        };
        let (power, tail) = parse_unit_power_bytes(after_item)?;
        apply_scaled(&mut dims, &mut factor, item_dims, item_factor, sign * power)?;
        let Some((&op, next)) = tail.split_first() else {
            return Some((dims, factor, &[]));
        };
        match op {
            b')' if depth > 0 => return Some((dims, factor, tail)),
            b'/' => sign = -1,
            b'*' => sign = 1,
            _ => return None,
        }
        rest = next;
        if rest.is_empty() {
            return None;
        }
    }
}

pub(crate) fn parse_unit_bytes(bytes: &[u8]) -> Option<(Dims, f64, f64)> {
    if let Some(found) = atom_bytes(bytes) {
        return Some(found);
    }
    let (dims, factor, tail) = parse_unit_group_bytes(bytes, 0)?;
    if !tail.is_empty() {
        return None;
    }
    Some((dims, factor, 0.0))
}

#[must_use]
pub fn unit(text: &str) -> Option<Unit> {
    let (dims, factor, offset) = parse_unit_bytes(text.as_bytes())?;
    Some(Unit {
        name: text.to_owned(),
        dims,
        factor,
        offset,
    })
}

const KINDS: [(&str, Dims, &str); 16] = [
    ("number", ONE, ""),
    ("length", LENGTH, "mm"),
    ("mass", MASS, "kg"),
    ("time", TIME, "h"),
    ("temperature", HEAT, "K"),
    ("angle", ANGLE, "deg"),
    ("force", FORCE, "N"),
    ("torque", TORQUE, "Nm"),
    ("energy", ENERGY, "J"),
    ("stress", STRESS, "MPa"),
    ("power", POWER, "kW"),
    ("rate", RATE, "rpm"),
    ("frequency", FREQUENCY, "Hz"),
    ("velocity", VELOCITY, "mps"),
    ("volume", VOLUME, "L"),
    ("acceleration", ACCELERATION, "m/s^2"),
];

fn kind_index(name: &str) -> Option<usize> {
    match name.as_bytes() {
        b"number" => Some(0),
        b"length" => Some(1),
        b"mass" => Some(2),
        b"time" => Some(3),
        b"temperature" => Some(4),
        b"angle" => Some(5),
        b"force" => Some(6),
        b"torque" => Some(7),
        b"energy" => Some(8),
        b"stress" => Some(9),
        b"power" => Some(10),
        b"rate" => Some(11),
        b"frequency" => Some(12),
        b"velocity" => Some(13),
        b"volume" => Some(14),
        b"acceleration" => Some(15),
        _ => None,
    }
}

#[must_use]
pub fn kind(name: &str) -> Option<Dims> {
    KINDS.get(kind_index(name)?).map(|(_, dims, _)| *dims)
}

#[must_use]
pub fn usual(kind: &str) -> Option<&'static str> {
    KINDS.get(kind_index(kind)?).map(|(.., unit)| *unit)
}

#[must_use]
pub fn describe(dims: Dims) -> String {
    const BASE: [&str; 5] = ["mm", "kg", "s", "K", "rad"];
    if let Some((name, ..)) = KINDS.iter().find(|(_, known, _)| *known == dims) {
        return (*name).to_owned();
    }
    let [d0, d1, d2, d3, d4] = dims;
    let has_physical = d0 != 0 || d1 != 0 || d2 != 0 || d3 != 0;
    let shown = if has_physical && d4 != 0 {
        let stripped = [d0, d1, d2, d3, 0];
        if let Some((name, ..)) = KINDS.iter().find(|(_, known, _)| *known == stripped) {
            return (*name).to_owned();
        }
        stripped
    } else {
        dims
    };
    shown
        .iter()
        .zip(BASE)
        .filter(|(power, _)| **power != 0)
        .map(|(power, base)| {
            if power % DIM_STEP == 0 {
                format!("{base}^{}", power / DIM_STEP)
            } else {
                format!("{base}^({power}/{DIM_STEP})")
            }
        })
        .collect::<Vec<_>>()
        .join("*")
}

pub fn units() -> impl Iterator<Item = (&'static str, String)> {
    UNITS.iter().map(|spec| (spec.name, describe(spec.dims)))
}

#[cfg(test)]
#[path = "unit.test.rs"]
mod tests;
