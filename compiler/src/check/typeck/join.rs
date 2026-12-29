use std::collections::BTreeMap;

use crate::eval::PLACE_OPTIONS;
use crate::syntax::{Expr, JoinOption, Span};
use arc_kernel::units::Dims;

use crate::check::error::CheckError;
use crate::check::near::{listed, meant};
use crate::check::say;
use crate::check::typeck::words::join_setting;
use crate::check::typeck::Checker;
use crate::check::typeck::inputs::taught;
use crate::check::hir::Ty;

pub const JOIN_WORDS: [&str; 37] = [
    "left", "right", "front", "back", "top", "bottom", "centred", "pitch", "from", "at",
    "across", "lift", "around", "r", "mirror", "grid", "step", "mesh", "travel", "fit",
    "flush", "tangent", "facing", "pad", "carries", "gap", "axis", "nut", "washer", "centre",
    "angle", "tilt", "yaw", "count", "flip", "overlap", "round",
];
const MOVING: [&str; 6] = ["when", "kind", "range", "ratio", "torque_limit", "speed_limit"];

fn option_kind(name: &str) -> Option<Dims> {
    match name {
        "at" | "across" | "lift" | "r" | "pad" | "gap" | "round" | "centre" => Some(Dims::LENGTH),
        "angle" | "tilt" | "yaw" => Some(Dims::ANGLE),
        _ => None,
    }
}

fn check_option_unit(option: &JoinOption, ty: &Ty) -> Result<(), CheckError> {
    let mut inner = ty;
    while let Ty::List(item) = inner {
        inner = item;
    }
    match (option_kind(&option.name), inner) {
        (Some(want), Ty::Qty(got)) if want != *got && !got.is_dimensionless() => Err(taught(
            format!("`{}` of a join is {}; this is {}", option.name, say::wanted(&Ty::Qty(want)), say::kind(inner)),
            option.value.span(),
        )),
        _ => Ok(()),
    }
}

impl Checker<'_> {
    pub(crate) fn check_options(
        &mut self,
        file: &str,
        label: &str,
        options: &[JoinOption],
        env: &BTreeMap<String, Ty>,
    ) -> Result<(), CheckError> {
        let mut tys = Vec::with_capacity(options.len());
        for option in options {
            let name = option.name.as_str();
            if self.program.is_none() {
                tys.push(self.check_expr(file, label, &option.value, env)?);
                continue;
            }
            if !JOIN_WORDS.contains(&name) && !MOVING.contains(&name) {
                let near = meant(name, JOIN_WORDS);
                let more = if near.is_empty() { format!("; it takes {}", listed(JOIN_WORDS)) } else { near };
                self.keep(Err(taught(format!("a join takes no `{name}`{more}"), option.span)))?;
            }
            if PLACE_OPTIONS.contains(&name) {
                self.check_place(file, label, &option.value, env)?;
                tys.push(Ty::Unknown);
                continue;
            }
            let ty = self.check_expr(file, label, &option.value, env)?;
            self.keep(check_option_unit(option, &ty))?;
            self.keep(join_setting(name, &option.value).map_or(Ok(()), Err))?;
            tys.push(ty);
        }
        check_join_options(options, &tys)
    }
}

pub(crate) fn is_builtin_struct_target(path: &crate::syntax::Path) -> bool {
    matches!(path.segments.as_slice(), [name] if is_descriptor_name(name))
}

pub(crate) fn is_descriptor_name(name: &str) -> bool {
    matches!(
        name,
        "revolve"
            | "extrude"
            | "loft"
            | "sweep"
            | "cut"
            | "fillet"
            | "chamfer"
            | "material"
            | "finish"
            | "pose"
            | "motion"
            | "Revolve"
            | "Extrude"
            | "Loft"
            | "Sweep"
            | "Cut"
            | "Fillet"
            | "Chamfer"
            | "Material"
            | "Finish"
            | "Pose"
            | "Motion"
    )
}

fn extract_kind_literal(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Str { value, .. } => Some(value.as_str()),
        Expr::DotVariant { name, .. } => Some(name.as_str()),
        Expr::Paren { inner, .. } => extract_kind_literal(inner),
        _ => None,
    }
}

fn check_kind_option(opt: &JoinOption, ty: &Ty) -> Result<Option<&'static str>, CheckError> {
    if let Some(raw) = extract_kind_literal(&opt.value) {
        let canonical = match raw {
            "fixed" => "fixed",
            "revolute" => "revolute",
            "prismatic" => "prismatic",
            "continuous" => "continuous",
            "cylindrical" => "cylindrical",
            "spherical" => "spherical",
            "coupled" => "coupled",
            other => {
                return Err(CheckError::TypeMismatch {
                    expected: "joint kind (fixed, revolute, prismatic, continuous, cylindrical, spherical, coupled)".to_owned(),
                    found: other.to_owned(),
                    span: opt.value.span(),
                });
            }
        };
        return Ok(Some(canonical));
    }
    match ty {
        Ty::Str | Ty::Unknown => Ok(None),
        other => Err(CheckError::TypeMismatch {
            expected: "joint kind string or variant".to_owned(),
            found: other.display_name(),
            span: opt.value.span(),
        }),
    }
}

fn check_axis_option(opt: &JoinOption, ty: &Ty) -> Result<(), CheckError> {
    if let Expr::List { items, span } = &opt.value
        && items.len() != 3
    {
        return Err(CheckError::TypeMismatch {
            expected: "3-element numeric axis vector [x, y, z]".to_owned(),
            found: format!("{}-element list", items.len()),
            span: *span,
        });
    }
    match ty {
        Ty::List(elem) => {
            check_axis_elem(elem, opt.value.span())?;
            Ok(())
        }
        Ty::Tuple(items) => {
            if items.len() != 3 {
                return Err(CheckError::TypeMismatch {
                    expected: "3-element numeric axis vector [x, y, z]".to_owned(),
                    found: format!("{}-element tuple", items.len()),
                    span: opt.value.span(),
                });
            }
            for item in items {
                check_axis_elem(item, opt.value.span())?;
            }
            Ok(())
        }
        Ty::Unknown => Ok(()),
        other => Err(CheckError::TypeMismatch {
            expected: "3-element numeric axis vector [x, y, z]".to_owned(),
            found: other.display_name(),
            span: opt.value.span(),
        }),
    }
}

fn check_axis_elem(elem: &Ty, span: Span) -> Result<(), CheckError> {
    match elem {
        Ty::Unknown | Ty::U32 | Ty::F64 => Ok(()),
        Ty::Qty(d) if *d == Dims::DIMENSIONLESS => Ok(()),
        Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
            op: "axis",
            lhs: *d,
            rhs: Dims::DIMENSIONLESS,
            span,
        }),
        other => Err(CheckError::TypeMismatch {
            expected: "numeric axis component".to_owned(),
            found: other.display_name(),
            span,
        }),
    }
}

fn check_range_option(
    opt: &JoinOption,
    ty: &Ty,
    joint_kind: Option<&str>,
) -> Result<(), CheckError> {
    let inner = match ty {
        Ty::List(elem) => {
            if let Expr::List { items, span } = &opt.value
                && items.len() != 2
            {
                return Err(CheckError::TypeMismatch {
                    expected: "2-element range [min, max]".to_owned(),
                    found: format!("{}-element list", items.len()),
                    span: *span,
                });
            }
            elem.as_ref()
        }
        Ty::Range(elem) => elem.as_ref(),
        Ty::Unknown => return Ok(()),
        other => {
            return Err(CheckError::TypeMismatch {
                expected: "range or 2-element list [min, max]".to_owned(),
                found: other.display_name(),
                span: opt.value.span(),
            });
        }
    };

    let span = opt.value.span();
    match (joint_kind, inner) {
        (_, Ty::Unknown) => Ok(()),
        (Some("revolute" | "continuous" | "spherical"), Ty::Qty(d) | Ty::AffineQty(d))
            if *d != Dims::ANGLE =>
        {
            Err(CheckError::DimensionMismatch {
                op: "range",
                lhs: *d,
                rhs: Dims::ANGLE,
                span,
            })
        }
        (Some("prismatic"), Ty::Qty(d) | Ty::AffineQty(d)) if *d != Dims::LENGTH => {
            Err(CheckError::DimensionMismatch {
                op: "range",
                lhs: *d,
                rhs: Dims::LENGTH,
                span,
            })
        }
        (Some("cylindrical"), Ty::Qty(d) | Ty::AffineQty(d))
            if *d != Dims::ANGLE && *d != Dims::LENGTH =>
        {
            Err(CheckError::DimensionMismatch {
                op: "range",
                lhs: *d,
                rhs: Dims::ANGLE,
                span,
            })
        }
        (Some("coupled"), Ty::Qty(d) | Ty::AffineQty(d))
            if *d != Dims::ANGLE && *d != Dims::LENGTH && *d != Dims::DIMENSIONLESS =>
        {
            Err(CheckError::DimensionMismatch {
                op: "range",
                lhs: *d,
                rhs: Dims::ANGLE,
                span,
            })
        }
        (Some("revolute" | "continuous" | "spherical"), other)
            if !matches!(other, Ty::Qty(_)) =>
        {
            Err(CheckError::TypeMismatch {
                expected: "qty[rad]".to_owned(),
                found: other.display_name(),
                span,
            })
        }
        (Some("prismatic"), other) if !matches!(other, Ty::Qty(_)) => {
            Err(CheckError::TypeMismatch {
                expected: "qty[m]".to_owned(),
                found: other.display_name(),
                span,
            })
        }
        _ => Ok(()),
    }
}

fn check_ratio_option(opt: &JoinOption, ty: &Ty) -> Result<(), CheckError> {
    match ty {
        Ty::Unknown | Ty::U32 | Ty::F64 => Ok(()),
        Ty::Qty(d) if *d == Dims::DIMENSIONLESS => Ok(()),
        Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
            op: "ratio",
            lhs: *d,
            rhs: Dims::DIMENSIONLESS,
            span: opt.value.span(),
        }),
        other => Err(CheckError::TypeMismatch {
            expected: "dimensionless ratio or rational".to_owned(),
            found: other.display_name(),
            span: opt.value.span(),
        }),
    }
}

fn check_torque_limit_option(opt: &JoinOption, ty: &Ty) -> Result<(), CheckError> {
    match ty {
        Ty::Unknown => Ok(()),
        Ty::Qty(d) if *d == Dims::TORQUE => Ok(()),
        Ty::Qty(d) | Ty::AffineQty(d) => Err(CheckError::DimensionMismatch {
            op: "torque_limit",
            lhs: *d,
            rhs: Dims::TORQUE,
            span: opt.value.span(),
        }),
        other => Err(CheckError::TypeMismatch {
            expected: "qty[m^2*kg/s^2/rad] (Torque)".to_owned(),
            found: other.display_name(),
            span: opt.value.span(),
        }),
    }
}

fn check_speed_limit_option(
    opt: &JoinOption,
    ty: &Ty,
    joint_kind: Option<&str>,
) -> Result<(), CheckError> {
    let span = opt.value.span();
    match (joint_kind, ty) {
        (_, Ty::Unknown) => Ok(()),
        (Some("revolute" | "continuous" | "spherical" | "coupled"), Ty::Qty(d) | Ty::AffineQty(d))
            if *d != Dims::ANGULAR_VELOCITY =>
        {
            Err(CheckError::DimensionMismatch {
                op: "speed_limit",
                lhs: *d,
                rhs: Dims::ANGULAR_VELOCITY,
                span,
            })
        }
        (Some("prismatic"), Ty::Qty(d) | Ty::AffineQty(d)) if *d != Dims::VELOCITY => {
            Err(CheckError::DimensionMismatch {
                op: "speed_limit",
                lhs: *d,
                rhs: Dims::VELOCITY,
                span,
            })
        }
        (_, Ty::Qty(d) | Ty::AffineQty(d))
            if *d != Dims::ANGULAR_VELOCITY && *d != Dims::VELOCITY =>
        {
            Err(CheckError::DimensionMismatch {
                op: "speed_limit",
                lhs: *d,
                rhs: Dims::ANGULAR_VELOCITY,
                span,
            })
        }
        (Some("prismatic"), other) if !matches!(other, Ty::Qty(_)) => {
            Err(CheckError::TypeMismatch {
                expected: "qty[m/s] (Velocity)".to_owned(),
                found: other.display_name(),
                span,
            })
        }
        (_, other) if !matches!(other, Ty::Qty(_)) => Err(CheckError::TypeMismatch {
            expected: "AngularVelocity or Velocity".to_owned(),
            found: other.display_name(),
            span,
        }),
        _ => Ok(()),
    }
}

pub(crate) fn check_join_options(options: &[JoinOption], opt_tys: &[Ty]) -> Result<(), CheckError> {
    let mut joint_kind: Option<&'static str> = None;
    for (opt, ty) in options.iter().zip(opt_tys.iter()) {
        if opt.name == "kind" {
            joint_kind = check_kind_option(opt, ty)?;
        }
    }
    for (opt, ty) in options.iter().zip(opt_tys.iter()) {
        match opt.name.as_str() {
            "axis" => check_axis_option(opt, ty)?,
            "range" => check_range_option(opt, ty, joint_kind)?,
            "ratio" => check_ratio_option(opt, ty)?,
            "torque_limit" => check_torque_limit_option(opt, ty)?,
            "speed_limit" => check_speed_limit_option(opt, ty, joint_kind)?,
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn check_descriptor_field(
    op_name: &str,
    field_name: &str,
    ty: &Ty,
    span: Span,
) -> Result<(), CheckError> {
    if !is_descriptor_name(op_name) {
        return Ok(());
    }
    match (field_name, ty) {
        (_, Ty::Unknown) => Ok(()),
        ("angle", Ty::Qty(d) | Ty::AffineQty(d)) if *d != Dims::ANGLE => {
            Err(CheckError::DimensionMismatch {
                op: "angle",
                lhs: *d,
                rhs: Dims::ANGLE,
                span,
            })
        }
        (
            "height" | "depth" | "distance" | "radius" | "thickness" | "length",
            Ty::Qty(d) | Ty::AffineQty(d),
        ) if *d != Dims::LENGTH => Err(CheckError::DimensionMismatch {
            op: "length",
            lhs: *d,
            rhs: Dims::LENGTH,
            span,
        }),
        ("density", Ty::Qty(d) | Ty::AffineQty(d)) if *d != Dims::DENSITY => {
            Err(CheckError::DimensionMismatch {
                op: "density",
                lhs: *d,
                rhs: Dims::DENSITY,
                span,
            })
        }
        ("duration", Ty::Qty(d) | Ty::AffineQty(d)) if *d != Dims::TIME => {
            Err(CheckError::DimensionMismatch {
                op: "duration",
                lhs: *d,
                rhs: Dims::TIME,
                span,
            })
        }
        ("roughness", Ty::Qty(d) | Ty::AffineQty(d))
            if *d != Dims::LENGTH && *d != Dims::DIMENSIONLESS =>
        {
            Err(CheckError::DimensionMismatch {
                op: "roughness",
                lhs: *d,
                rhs: Dims::LENGTH,
                span,
            })
        }
        _ => Ok(()),
    }
}
