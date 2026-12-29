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
        self.offset != 0.0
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
    aliases: &'static [&'static str],
    dims: Dims,
    factor: f64,
    offset: f64,
}

const fn linear(name: &'static str, dims: Dims, factor: f64) -> UnitSpec {
    UnitSpec {
        name,
        aliases: &[],
        dims,
        factor,
        offset: 0.0,
    }
}

const fn aliased(
    name: &'static str,
    aliases: &'static [&'static str],
    dims: Dims,
    factor: f64,
) -> UnitSpec {
    UnitSpec {
        name,
        aliases,
        dims,
        factor,
        offset: 0.0,
    }
}

const fn affine(
    name: &'static str,
    aliases: &'static [&'static str],
    dims: Dims,
    factor: f64,
    offset: f64,
) -> UnitSpec {
    UnitSpec {
        name,
        aliases,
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

fn atom(name: &str) -> Option<&'static UnitSpec> {
    UNITS
        .iter()
        .find(|spec| spec.name == name || spec.aliases.contains(&name))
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

fn parse_unit_power(rest: &str) -> Option<(i16, &str)> {
    let Some(after) = rest.strip_prefix('^') else {
        return Some((1, rest));
    };
    let end = after
        .find(|c: char| !c.is_ascii_digit() && c != '-')
        .unwrap_or(after.len());
    let (digits, tail) = after.split_at_checked(end)?;
    if digits.is_empty() || digits.starts_with("--") {
        return None;
    }
    let power = digits.parse::<i16>().ok()?;
    (-6..=6).contains(&power).then_some((power, tail))
}

fn parse_unit_group(text: &str, depth: usize) -> Option<(Dims, f64, &str)> {
    if depth > 8 || text.is_empty() {
        return None;
    }
    let mut dims = ONE;
    let mut factor = 1.0;
    let mut sign = 1_i16;
    let mut rest = text;
    loop {
        let (item_dims, item_factor, after_item) = if let Some(inner) = rest.strip_prefix('(') {
            let (d, f, rem) = parse_unit_group(inner, depth + 1)?;
            (d, f, rem.strip_prefix(')')?)
        } else {
            let end = rest.find(['*', '/', '^', ')']).unwrap_or(rest.len());
            let (name, rem) = rest.split_at_checked(end)?;
            if name.is_empty() {
                return None;
            }
            let spec = atom(name)?;
            if spec.offset != 0.0 {
                return None;
            }
            (spec.dims, spec.factor, rem)
        };
        let (power, tail) = parse_unit_power(after_item)?;
        apply_scaled(&mut dims, &mut factor, item_dims, item_factor, sign * power)?;
        let Some(op) = tail.chars().next() else {
            return Some((dims, factor, ""));
        };
        match op {
            ')' if depth > 0 => return Some((dims, factor, tail)),
            '/' => sign = -1,
            '*' => sign = 1,
            _ => return None,
        }
        rest = tail.get(op.len_utf8()..)?;
        if rest.is_empty() {
            return None;
        }
    }
}

#[must_use]
pub fn unit(text: &str) -> Option<Unit> {
    if let Some(spec) = atom(text) {
        return Some(Unit {
            name: text.to_owned(),
            dims: spec.dims,
            factor: spec.factor,
            offset: spec.offset,
        });
    }
    let (dims, factor, tail) = parse_unit_group(text, 0)?;
    if !tail.is_empty() {
        return None;
    }
    Some(Unit {
        name: text.to_owned(),
        dims,
        factor,
        offset: 0.0,
    })
}

const KINDS: [(&str, Dims, &str); 15] = [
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
];

#[must_use]
pub fn kind(name: &str) -> Option<Dims> {
    KINDS
        .iter()
        .find(|(known, ..)| *known == name)
        .map(|(_, dims, _)| *dims)
}

#[must_use]
pub fn usual(kind: &str) -> Option<&'static str> {
    KINDS
        .iter()
        .find(|(known, ..)| *known == kind)
        .map(|(.., unit)| *unit)
}

#[must_use]
pub fn describe(dims: Dims) -> String {
    const BASE: [&str; 5] = ["mm", "kg", "s", "K", "rad"];
    if let Some((name, ..)) = KINDS.iter().find(|(_, known, _)| *known == dims) {
        return (*name).to_owned();
    }
    let has_physical = dims[0] != 0 || dims[1] != 0 || dims[2] != 0 || dims[3] != 0;
    let shown = if has_physical && dims[4] != 0 {
        let stripped = [dims[0], dims[1], dims[2], dims[3], 0];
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
