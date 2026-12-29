use std::collections::BTreeSet;

use crate::syntax::{Span, TypeExpr};
use arc_kernel::units::{Dims, parse_unit};

use crate::check::error::CheckError;
use crate::check::hir::Ty;
use crate::check::resolve::SymbolTable;
use crate::check::typeck::units::eval_unit_decl_dims;

pub(crate) const NAMES: [&str; 24] = [
    "Length", "Mass", "Time", "Temperature", "Angle", "Area", "Volume", "Density", "Velocity", "Speed",
    "Acceleration", "AngularVelocity", "Inertia", "Frequency", "Force", "Torque", "Energy", "Pressure",
    "Stress", "Power", "Ratio", "Count", "Bool", "Text",
];

fn lookup_physical_type(name: &str) -> Option<(Dims, &'static str)> {
    match name {
        "length" | "Length" => Some((Dims::LENGTH, "m")),
        "mass" | "Mass" => Some((Dims::MASS, "kg")),
        "time" | "Time" => Some((Dims::TIME, "s")),
        "current" | "Current" => Some((Dims::CURRENT, "A")),
        "temperature" | "temp" | "Temperature" | "Temp" => Some((Dims::TEMPERATURE, "K")),
        "amount" | "Amount" => Some((Dims::AMOUNT, "mol")),
        "luminous" | "Luminous" => Some((Dims::LUMINOUS, "cd")),
        "angle" | "Angle" => Some((Dims::ANGLE, "rad")),
        "area" | "Area" => Some((Dims::AREA, "m^2")),
        "volume" | "Volume" => Some((Dims::VOLUME, "m^3")),
        "density" | "Density" => Some((Dims::DENSITY, "kg/m^3")),
        "velocity" | "Velocity" | "speed" | "Speed" => Some((Dims::VELOCITY, "m/s")),
        "acceleration" | "Acceleration" | "accel" | "Accel" => Some((Dims::ACCELERATION, "m/s^2")),
        "ang_vel" | "angular_velocity" | "AngularVelocity" | "AngVel" => {
            Some((Dims::ANGULAR_VELOCITY, "rad/s"))
        }
        "inertia" | "Inertia" => Some((Dims([12, 6, 0, 0, 0, 0, 0, 0]), "kg*m^2")),
        "viscosity" | "Viscosity" | "dyn_viscosity" | "DynViscosity" => {
            Some((Dims([-6, 6, -6, 0, 0, 0, 0, 0]), "Pa*s"))
        }
        "specific_heat" | "SpecificHeat" => Some((Dims([12, 0, -12, 0, -6, 0, 0, 0]), "J/(kg*K)")),
        "frequency" | "Frequency" => Some((Dims::FREQUENCY, "Hz")),
        "force" | "Force" => Some((Dims::FORCE, "N")),
        "torque" | "Torque" => Some((Dims::TORQUE, "J/rad")),
        "energy" | "Energy" => Some((Dims::ENERGY, "J")),
        "pressure" | "Pressure" | "stress" | "Stress" => Some((Dims::PRESSURE, "Pa")),
        "power" | "Power" => Some((Dims::POWER, "W")),
        "mass_flow" | "MassFlow" => Some((Dims::MASS_FLOW, "kg/s")),
        "heat_flux" | "HeatFlux" => Some((Dims::HEAT_FLUX, "W/m^2")),
        "heat_transfer_coeff" | "HeatTransferCoeff" => {
            Some((Dims::HEAT_TRANSFER_COEFF, "W/(m^2*K)"))
        }
        "thermal_conductivity" | "ThermalConductivity" => {
            Some((Dims::THERMAL_CONDUCTIVITY, "W/(m*K)"))
        }
        "charge" | "Charge" => Some((Dims::CHARGE, "C")),
        "voltage" | "Voltage" => Some((Dims::VOLTAGE, "V")),
        "resistance" | "Resistance" | "impedance" | "Impedance" => Some((Dims::RESISTANCE, "Ohm")),
        "conductance" | "Conductance" => Some((Dims::CONDUCTANCE, "S")),
        "capacitance" | "Capacitance" => Some((Dims::CAPACITANCE, "F")),
        "inductance" | "Inductance" => Some((Dims::INDUCTANCE, "H")),
        "magnetic_flux" | "MagneticFlux" => Some((Dims::MAGNETIC_FLUX, "Wb")),
        "magnetic_flux_density" | "MagneticFluxDensity" => {
            Some((Dims::MAGNETIC_FLUX_DENSITY, "T"))
        }
        "solid_angle" | "SolidAngle" => Some((Dims::SOLID_ANGLE, "sr")),
        "fracture_toughness" | "FractureToughness" => {
            Some((Dims::FRACTURE_TOUGHNESS, "Pa*m^(1/2)"))
        }
        "second_moment_area" | "SecondMomentArea" => Some((Dims::SECOND_MOMENT_AREA, "m^4")),
        "scalar" | "dimensionless" | "Scalar" | "Dimensionless" | "Ratio" => {
            Some((Dims::DIMENSIONLESS, "1"))
        }
        _ => None,
    }
}

fn expand_compound_type_str(spec: &str) -> String {
    let mut out = String::with_capacity(spec.len().saturating_add(16));
    let mut ident = String::new();
    for ch in spec.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            ident.push(ch);
        } else {
            if !ident.is_empty() {
                let token = lookup_physical_type(&ident).map_or(ident.as_str(), |(_, t)| t);
                out.push_str(token);
                ident.clear();
            }
            out.push(ch);
        }
    }
    if !ident.is_empty() {
        let token = lookup_physical_type(&ident).map_or(ident.as_str(), |(_, t)| t);
        out.push_str(token);
    }
    out
}

pub fn resolve_type_str(spec: &str, table: &SymbolTable, span: Span) -> Result<Ty, CheckError> {
    let empty = BTreeSet::new();
    resolve_type_str_depth(spec, table, &empty, span, 0)
}

fn resolve_type_str_depth(
    spec: &str,
    table: &SymbolTable,
    tparams: &BTreeSet<String>,
    span: Span,
    depth: usize,
) -> Result<Ty, CheckError> {
    if depth >= 16 {
        return Err(CheckError::UnknownType {
            name: spec.to_owned(),
            span,
        });
    }
    let trimmed = spec.trim();
    if tparams.contains(trimmed) {
        return Ok(Ty::Unknown);
    }
    match trimmed {
        "u32" | "Count" | "count" => return Ok(Ty::U32),
        "f64" => return Ok(Ty::F64),
        "bool" | "Bool" => return Ok(Ty::Bool),
        "str" | "Text" | "text" | "NormRef" | "norm_ref" => return Ok(Ty::Str),
        "()" | "unit" => return Ok(Ty::Unit),
        _ => {}
    }
    if let Some((dims, _)) = lookup_physical_type(trimmed) {
        return Ok(Ty::Qty(dims));
    }
    if table.enums.contains_key(trimmed) {
        return Ok(Ty::Enum(trimmed.to_owned()));
    }
    if table.ports.contains_key(trimmed) {
        return Ok(Ty::Port(trimmed.to_owned()));
    }
    if table.parts.contains_key(trimmed) {
        return Ok(Ty::Part(trimmed.to_owned()));
    }
    if table.traits.contains_key(trimmed) {
        return Ok(Ty::Trait(trimmed.to_owned()));
    }
    if let Some(alias) = table.types.get(trimmed) {
        let mut inner_params = tparams.clone();
        for tp in &alias.decl.type_params {
            inner_params.insert(tp.name.clone());
        }
        return resolve_type_expr_depth(&alias.decl.ty, table, &inner_params, depth.saturating_add(1));
    }
    if table.imported.contains_key(trimmed) {
        return Ok(Ty::Unknown);
    }
    let expanded = expand_compound_type_str(trimmed);
    parse_unit(&expanded)
        .map(|u| Ty::Qty(u.dims))
        .map_err(|err| CheckError::UnknownUnit {
            unit: trimmed.to_owned(),
            detail: err.to_string(),
            span,
        })
}

pub fn resolve_type_expr(ty: &TypeExpr, table: &SymbolTable) -> Result<Ty, CheckError> {
    let empty = BTreeSet::new();
    resolve_type_expr_depth(ty, table, &empty, 0)
}

pub(crate) fn resolve_type_expr_with_params(
    ty: &TypeExpr,
    table: &SymbolTable,
    tparams: &BTreeSet<String>,
) -> Result<Ty, CheckError> {
    resolve_type_expr_depth(ty, table, tparams, 0)
}

fn resolve_type_expr_depth(
    ty: &TypeExpr,
    table: &SymbolTable,
    tparams: &BTreeSet<String>,
    depth: usize,
) -> Result<Ty, CheckError> {
    match ty {
        TypeExpr::Unit { .. } => Ok(Ty::Unit),
        TypeExpr::Measure { value, .. } => {
            eval_unit_decl_dims(value, table, depth.saturating_add(1)).map(Ty::Qty)
        }
        TypeExpr::Error { .. } => Ok(Ty::Unknown),
        TypeExpr::Part { params, ret, .. } | TypeExpr::Fn { params, ret, .. } => {
            let mut ps = Vec::with_capacity(params.len());
            for p in params {
                ps.push(resolve_type_expr_depth(
                    p,
                    table,
                    tparams,
                    depth.saturating_add(1),
                )?);
            }
            let rty = match ret {
                Some(r) => resolve_type_expr_depth(r, table, tparams, depth.saturating_add(1))?,
                None => Ty::Unit,
            };
            Ok(Ty::Fn {
                params: ps,
                ret: Box::new(rty),
            })
        }
        TypeExpr::Tuple { items, .. } => {
            let mut resolved = Vec::with_capacity(items.len());
            for item in items {
                resolved.push(resolve_type_expr_depth(
                    item,
                    table,
                    tparams,
                    depth.saturating_add(1),
                )?);
            }
            Ok(Ty::Tuple(resolved))
        }
        TypeExpr::Path { path, args, span } => {
            let Some(last) = path.segments.last() else {
                return Err(CheckError::UnknownType {
                    name: String::new(),
                    span: *span,
                });
            };
            if last == "Interval" || last == "interval" {
                return match args.first() {
                    Some(a) => resolve_type_expr_depth(a, table, tparams, depth.saturating_add(1)),
                    None => Ok(Ty::Qty(Dims::DIMENSIONLESS)),
                };
            }
            if last == "Range" || last == "range" {
                let inner = match args.first() {
                    Some(a) => resolve_type_expr_depth(a, table, tparams, depth.saturating_add(1))?,
                    None => Ty::Unknown,
                };
                return Ok(Ty::Range(Box::new(inner)));
            }
            if last == "List" || last == "list" {
                let inner = match args.first() {
                    Some(a) => resolve_type_expr_depth(a, table, tparams, depth.saturating_add(1))?,
                    None => Ty::Unknown,
                };
                return Ok(Ty::List(Box::new(inner)));
            }
            if path.segments.len() > 1
                && path
                    .segments
                    .first()
                    .is_some_and(|h| table.imported.contains_key(h))
            {
                return Ok(Ty::Unknown);
            }
            resolve_type_str_depth(last, table, tparams, *span, depth)
        }
    }
}
