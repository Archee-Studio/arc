use serde::Serialize;

use super::check::{declared_adoption, declared_extends};
use super::infer::{AdoptionRelation, Projection, StandardId, UnitSystem};
use super::schema::{DecimalSep, GeneralTol, OilLevelStyle, ProfileId, ToothMark, TorqueUnit};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StandardEnv {
    pub id: StandardId,
    pub language: &'static str,
    pub projection: Projection,
    pub units: UnitSystem,
    pub decimal: DecimalSep,
    pub tooth_mark: ToothMark,
    pub oil_level: OilLevelStyle,
    pub torque_unit: TorqueUnit,
    pub general_tol: GeneralTol,
    pub basic_rack: &'static str,
}

#[must_use]
pub fn infer_env(id: StandardId) -> StandardEnv {
    match id {
        StandardId::Iso => StandardEnv {
            id,
            language: "en",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Iso2768mK,
            basic_rack: "ISO 53",
        },
        StandardId::Tcvn => StandardEnv {
            id,
            language: "vi",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Comma,
            tooth_mark: ToothMark::TwoLine,
            oil_level: OilLevelStyle::Dashed,
            torque_unit: TorqueUnit::Nmm,
            general_tol: GeneralTol::TcvnIt14,
            basic_rack: "TCVN 2258-77",
        },
        StandardId::Din => StandardEnv {
            id,
            language: "de",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Comma,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Iso2768mK,
            basic_rack: "DIN 867",
        },
        StandardId::Asme => StandardEnv {
            id,
            language: "en",
            projection: Projection::Third,
            units: UnitSystem::Imperial,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::LbfIn,
            general_tol: GeneralTol::AsmeY14_5,
            basic_rack: "AGMA 201.02",
        },
        StandardId::Jis => StandardEnv {
            id,
            language: "ja",
            projection: Projection::Third,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Custom("JIS B 0405-m".to_owned()),
            basic_rack: "JIS B 1701",
        },
        StandardId::Gb => StandardEnv {
            id,
            language: "zh",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Custom("GB/T 1804-m".to_owned()),
            basic_rack: "ISO 53",
        },
        StandardId::Gost => StandardEnv {
            id,
            language: "ru",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Comma,
            tooth_mark: ToothMark::TwoLine,
            oil_level: OilLevelStyle::Dashed,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Gost30893,
            basic_rack: "GOST 13755",
        },
        StandardId::Bs => StandardEnv {
            id,
            language: "en",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Iso2768mK,
            basic_rack: "ISO 53",
        },
        StandardId::Is => StandardEnv {
            id,
            language: "en",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Custom("IS 2102-m".to_owned()),
            basic_rack: "ISO 53",
        },
        StandardId::Ks => StandardEnv {
            id,
            language: "ko",
            projection: Projection::Third,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Dot,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Custom("KS B 0412-m".to_owned()),
            basic_rack: "ISO 53",
        },
        StandardId::Nf => StandardEnv {
            id,
            language: "fr",
            projection: Projection::First,
            units: UnitSystem::Metric,
            decimal: DecimalSep::Comma,
            tooth_mark: ToothMark::ThreeLine,
            oil_level: OilLevelStyle::Thin,
            torque_unit: TorqueUnit::Nm,
            general_tol: GeneralTol::Iso2768mK,
            basic_rack: "ISO 53",
        },
    }
}

#[must_use]
pub fn infer_env_for_profile(id: ProfileId) -> StandardEnv {
    infer_env(id.standard_id())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum CompatibilityKind {
    Compatible,
    Warning,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CompatibilityIssue {
    pub field: &'static str,
    pub left: String,
    pub right: String,
    pub fix: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Compatibility {
    pub left: StandardId,
    pub right: StandardId,
    pub adoption: Option<AdoptionRelation>,
    pub kind: CompatibilityKind,
    pub issues: Vec<CompatibilityIssue>,
}

fn direct_adoption(a: StandardId, b: StandardId) -> Option<AdoptionRelation> {
    if a == b {
        return Some(AdoptionRelation::Idt);
    }
    let (ac, bc) = (a.code(), b.code());
    if declared_extends(ac) == Some(bc) {
        return declared_adoption(ac);
    }
    if declared_extends(bc) == Some(ac) {
        return declared_adoption(bc);
    }
    None
}

fn unit_label(units: UnitSystem) -> &'static str {
    match units {
        UnitSystem::Metric => "metric",
        UnitSystem::Imperial => "imperial",
    }
}

fn projection_label(projection: Projection) -> &'static str {
    match projection {
        Projection::First => "first-angle",
        Projection::Third => "third-angle",
    }
}

#[must_use]
pub fn check_compatibility(a: StandardId, b: StandardId) -> Compatibility {
    let adoption = direct_adoption(a, b);
    if a == b {
        return Compatibility {
            left: a,
            right: b,
            adoption,
            kind: CompatibilityKind::Compatible,
            issues: Vec::new(),
        };
    }
    let (ea, eb) = (infer_env(a), infer_env(b));
    let mut issues = Vec::new();
    let mut conflict = false;
    if ea.units != eb.units {
        conflict = true;
        issues.push(CompatibilityIssue {
            field: "units",
            left: unit_label(ea.units).to_owned(),
            right: unit_label(eb.units).to_owned(),
            fix: "convert dimensions between mm and in (1 in = 25.4 mm)".to_owned(),
        });
    }
    if ea.projection != eb.projection {
        conflict = true;
        issues.push(CompatibilityIssue {
            field: "projection",
            left: projection_label(ea.projection).to_owned(),
            right: projection_label(eb.projection).to_owned(),
            fix: "re-project orthographic views and update the projection symbol".to_owned(),
        });
    }
    if !conflict && adoption == Some(AdoptionRelation::Idt) {
        return Compatibility {
            left: a,
            right: b,
            adoption,
            kind: CompatibilityKind::Compatible,
            issues: Vec::new(),
        };
    }
    if ea.decimal != eb.decimal {
        issues.push(CompatibilityIssue {
            field: "decimal",
            left: ea.decimal.code().to_owned(),
            right: eb.decimal.code().to_owned(),
            fix: format!(
                "normalize decimal separator to `{}` for {}",
                ea.decimal.as_char(),
                a.code()
            ),
        });
    }
    if ea.torque_unit != eb.torque_unit {
        issues.push(CompatibilityIssue {
            field: "torque_unit",
            left: ea.torque_unit.code().to_owned(),
            right: eb.torque_unit.code().to_owned(),
            fix: format!(
                "convert torque values to `{}` for {}",
                ea.torque_unit.code(),
                a.code()
            ),
        });
    }
    if ea.tooth_mark != eb.tooth_mark {
        issues.push(CompatibilityIssue {
            field: "tooth_mark",
            left: ea.tooth_mark.code().to_owned(),
            right: eb.tooth_mark.code().to_owned(),
            fix: format!(
                "render tooth lines as `{}` for {}",
                ea.tooth_mark.code(),
                a.code()
            ),
        });
    }
    if ea.oil_level != eb.oil_level {
        issues.push(CompatibilityIssue {
            field: "oil_level",
            left: ea.oil_level.code().to_owned(),
            right: eb.oil_level.code().to_owned(),
            fix: format!(
                "render oil level mark as `{}` for {}",
                ea.oil_level.code(),
                a.code()
            ),
        });
    }
    let kind = if conflict {
        CompatibilityKind::Conflict
    } else if issues.is_empty() {
        CompatibilityKind::Compatible
    } else {
        CompatibilityKind::Warning
    };
    Compatibility {
        left: a,
        right: b,
        adoption,
        kind,
        issues,
    }
}
