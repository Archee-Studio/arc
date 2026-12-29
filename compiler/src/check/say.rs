use arc_kernel::units::Dims;

use crate::check::hir::Ty;

const KINDS: [(Dims, &str, &str); 19] = [
    (Dims::LENGTH, "a length", "40 mm"),
    (Dims::MASS, "a mass", "2 kg"),
    (Dims::TIME, "a time", "8 h"),
    (Dims::TEMPERATURE, "a temperature", "293 K"),
    (Dims::ANGLE, "an angle", "30 deg"),
    (Dims::AREA, "an area", "12 mm^2"),
    (Dims::VOLUME, "a volume", "2 L"),
    (Dims::DENSITY, "a density", "7850 kg/m^3"),
    (Dims::VELOCITY, "a speed", "3 m/s"),
    (Dims::ACCELERATION, "an acceleration", "9.81 m/s^2"),
    (Dims::ANGULAR_VELOCITY, "a turning speed", "1450 rpm"),
    (Dims::FREQUENCY, "a frequency", "50 Hz"),
    (Dims::FORCE, "a force", "5 kN"),
    (Dims::TORQUE, "a torque", "50 Nm"),
    (Dims::ENERGY, "an energy", "50 J"),
    (Dims::PRESSURE, "a stress or pressure", "210 MPa"),
    (Dims::POWER, "a power", "4 kW"),
    (Dims::DIMENSIONLESS, "a plain number", "2"),
    (Dims::MASS_FLOW, "a mass flow", "3 kg/s"),
];

pub(crate) fn dims(of: Dims) -> String {
    KINDS
        .iter()
        .find(|(known, ..)| *known == of)
        .map_or_else(|| format!("a size in {of}"), |(_, name, _)| (*name).to_owned())
}

pub(crate) fn kind(ty: &Ty) -> String {
    match ty {
        Ty::Qty(of) | Ty::AffineQty(of) => dims(*of),
        Ty::U32 => "a whole number".to_owned(),
        Ty::F64 => "a plain number".to_owned(),
        Ty::Bool => "true or false".to_owned(),
        Ty::Str => "a text".to_owned(),
        Ty::Unit => "nothing".to_owned(),
        Ty::Enum(name) | Ty::Part(name) | Ty::Port(name) | Ty::Trait(name) => format!("a `{name}`"),
        Ty::Fn { .. } => "a function".to_owned(),
        Ty::Tuple(_) => "a group of values".to_owned(),
        Ty::Range(inner) => format!("a range, each end {}", kind(inner)),
        Ty::List(inner) if **inner == Ty::Unknown => "a list".to_owned(),
        Ty::List(inner) => format!("a list, each item {}", kind(inner)),
        Ty::Unknown => "a value".to_owned(),
    }
}

pub(crate) fn wanted(ty: &Ty) -> String {
    let example = match ty {
        Ty::Qty(of) | Ty::AffineQty(of) => KINDS
            .iter()
            .find(|(known, ..)| known == of)
            .map(|(.., example)| *example),
        _ => None,
    };
    let named = kind(ty);
    example.map_or_else(|| named.clone(), |example| format!("{named}, such as `{example}`"))
}
