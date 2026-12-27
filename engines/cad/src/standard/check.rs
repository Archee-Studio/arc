use std::collections::BTreeMap;

use arc_design::Value;

use super::env::infer_env;
use super::infer::{AdoptionRelation, Projection};
use super::schema::{
    DecimalSep, GeneralTol, OilLevelStyle, ProfileId, SchemaError, StandardProfile, ToothMark,
    TorqueUnit, TypedLayerPen,
};
use super::{FILES, Margins, PENS, READY, resolve_chain, resolve_profile};
use crate::flat::Ink;

const ALLOWED_CAD_KEYS: [&str; 18] = [
    "extends",
    "adoption",
    "language",
    "projection",
    "numbers",
    "shafts",
    "requirements",
    "teeth",
    "defaults",
    "margins",
    "font",
    "style",
    "layers",
    "heading",
    "corner",
    "parts",
    "tooth_mark",
    "oil_level",
];

const ALLOWED_LAYER_KEYS: [&str; 6] = ["name", "dxf_name", "color", "width", "line", "dash"];
const ALLOWED_MARGIN_KEYS: [&str; 4] = ["left", "top", "right", "bottom"];
const ALLOWED_DEFAULT_KEYS: [&str; 2] = ["general", "basic_rack"];
const ALLOWED_SHAFTS_KEYS: [&str; 6] = ["title", "peak", "head", "units", "first", "each"];
const ALLOWED_SHAFTS_UNIT_KEYS: [&str; 3] = ["power", "speed", "torque"];
const ALLOWED_STYLE_KEYS: [&str; 7] = [
    "text", "arrow", "gap", "pitch", "comma", "number", "decimal",
];
const ALLOWED_NUMBER_KEYS: [&str; 10] = [
    "size", "small", "under", "step", "widest", "least", "shelf", "gap", "circle", "space",
];

fn invalid(profile: &str, key: &str, value: String, expected: &'static str) -> SchemaError {
    SchemaError::InvalidValue {
        profile: profile.to_owned(),
        key: key.to_owned(),
        value,
        expected,
    }
}

fn check_allowed_keys(
    profile: &str,
    scope: &str,
    value: &Value,
    allowed: &[&str],
) -> Result<(), SchemaError> {
    let Value::Record(fields) = value else {
        return Err(invalid(profile, scope, format!("{value:?}"), "record"));
    };
    for (key, _) in fields {
        if !allowed.contains(&key.as_str()) {
            return Err(SchemaError::UnknownKey {
                profile: profile.to_owned(),
                scope: scope.to_owned(),
                key: key.clone(),
            });
        }
    }
    Ok(())
}

fn check_non_negative_len(profile: &str, key: &str, value: &Value) -> Result<f64, SchemaError> {
    let Some(q) = value.number() else {
        return Err(invalid(
            profile,
            key,
            format!("{value:?}"),
            "non-negative length",
        ));
    };
    if !q.base.is_finite() || q.base < 0.0 {
        return Err(invalid(
            profile,
            key,
            q.base.to_string(),
            "finite length >= 0",
        ));
    }
    Ok(q.base)
}

fn check_positive_len(profile: &str, key: &str, value: &Value) -> Result<f64, SchemaError> {
    let val = check_non_negative_len(profile, key, value)?;
    if val <= 0.0 {
        return Err(invalid(profile, key, val.to_string(), "finite length > 0"));
    }
    Ok(val)
}

fn check_color(profile: &str, key: &str, value: &Value) -> Result<i16, SchemaError> {
    let base = value.number().map(|q| q.base);
    let found = base.and_then(|v| (1..=255_i16).find(|one| (f64::from(*one) - v).abs() < 1e-9));
    found.ok_or_else(|| {
        invalid(
            profile,
            key,
            format!("{value:?}"),
            "ACI color integer 1..=255",
        )
    })
}

fn check_text<'a>(
    profile: &str,
    key: &str,
    value: &'a Value,
    expected: &'static str,
) -> Result<&'a str, SchemaError> {
    value
        .text()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid(profile, key, format!("{value:?}"), expected))
}

fn check_enum(
    profile: &str,
    key: &str,
    value: &Value,
    expected: &'static str,
    ok: impl Fn(&str) -> bool,
) -> Result<(), SchemaError> {
    let raw = check_text(profile, key, value, expected)?;
    if !ok(raw) {
        return Err(invalid(profile, key, raw.to_owned(), expected));
    }
    Ok(())
}

fn check_layers(name: &str, layers: &Value) -> Result<(), SchemaError> {
    let Value::Record(entries) = layers else {
        return Err(invalid(name, "cad.layers", format!("{layers:?}"), "record"));
    };
    for (layer_name, spec) in entries {
        if !PENS.iter().any(|(_, known)| known == layer_name) {
            return Err(SchemaError::UnknownKey {
                profile: name.to_owned(),
                scope: "cad.layers".to_owned(),
                key: layer_name.clone(),
            });
        }
        let scope = format!("cad.layers.{layer_name}");
        check_allowed_keys(name, &scope, spec, &ALLOWED_LAYER_KEYS)?;
        if let Some(color) = spec.field("color") {
            check_color(name, &format!("{scope}.color"), color)?;
        }
        if let Some(width) = spec.field("width") {
            check_positive_len(name, &format!("{scope}.width"), width)?;
        }
        if let Some(line) = spec.field("line") {
            check_text(name, &format!("{scope}.line"), line, "linetype name")?;
        }
        if let Some(pen_name) = spec.field("name") {
            check_text(name, &format!("{scope}.name"), pen_name, "layer name")?;
        }
        if let Some(dxf_name) = spec.field("dxf_name") {
            check_text(
                name,
                &format!("{scope}.dxf_name"),
                dxf_name,
                "DXF layer name",
            )?;
        }
        if let Some(dash) = spec.field("dash") {
            let Value::List(parts) = dash else {
                return Err(invalid(
                    name,
                    &format!("{scope}.dash"),
                    format!("{dash:?}"),
                    "list of positive lengths",
                ));
            };
            for part in parts {
                check_positive_len(name, &format!("{scope}.dash"), part)?;
            }
        }
    }
    Ok(())
}

fn check_margins(name: &str, margins: &Value) -> Result<(), SchemaError> {
    check_allowed_keys(name, "cad.margins", margins, &ALLOWED_MARGIN_KEYS)?;
    for side in ALLOWED_MARGIN_KEYS {
        if let Some(val) = margins.field(side) {
            check_non_negative_len(name, &format!("cad.margins.{side}"), val)?;
        }
    }
    Ok(())
}

fn check_defaults(name: &str, defaults: &Value) -> Result<(), SchemaError> {
    check_allowed_keys(name, "cad.defaults", defaults, &ALLOWED_DEFAULT_KEYS)?;
    if let Some(v) = defaults.field("general") {
        check_enum(name, "cad.defaults.general", v, "general tolerance", |s| {
            GeneralTol::parse(s).is_some()
        })?;
    }
    if let Some(v) = defaults.field("basic_rack") {
        check_text(name, "cad.defaults.basic_rack", v, "basic rack name")?;
    }
    Ok(())
}

fn check_shafts(name: &str, shafts: &Value) -> Result<(), SchemaError> {
    check_allowed_keys(name, "cad.shafts", shafts, &ALLOWED_SHAFTS_KEYS)?;
    if let Some(units) = shafts.field("units") {
        check_allowed_keys(name, "cad.shafts.units", units, &ALLOWED_SHAFTS_UNIT_KEYS)?;
        if let Some(v) = units.field("torque") {
            check_enum(
                name,
                "cad.shafts.units.torque",
                v,
                "Nm | N*mm | lbf*in",
                |s| TorqueUnit::parse(s).is_some(),
            )?;
        }
    }
    Ok(())
}

fn check_style(name: &str, style: &Value) -> Result<(), SchemaError> {
    check_allowed_keys(name, "cad.style", style, &ALLOWED_STYLE_KEYS)?;
    if let Some(comma) = style.field("comma")
        && comma.flag().is_none()
    {
        return Err(invalid(
            name,
            "cad.style.comma",
            format!("{comma:?}"),
            "boolean flag",
        ));
    }
    if let Some(v) = style.field("decimal") {
        check_enum(name, "cad.style.decimal", v, "comma | dot", |s| {
            DecimalSep::parse(s).is_some()
        })?;
    }
    if let Some(number) = style.field("number") {
        check_allowed_keys(name, "cad.style.number", number, &ALLOWED_NUMBER_KEYS)?;
    }
    Ok(())
}

pub fn validate_raw_profile(name: &str, cad: &Value) -> Result<(), SchemaError> {
    check_allowed_keys(name, "cad", cad, &ALLOWED_CAD_KEYS)?;
    if let Some(v) = cad.field("extends") {
        check_enum(name, "cad.extends", v, "registered profile name", |s| {
            ProfileId::parse(s).is_some()
        })?;
    }
    if let Some(v) = cad.field("adoption") {
        check_enum(name, "cad.adoption", v, "IDT | MOD | COR", |s| {
            AdoptionRelation::parse(s).is_some()
        })?;
    }
    if let Some(v) = cad.field("projection") {
        check_enum(name, "cad.projection", v, "first | third", |s| {
            Projection::parse(s).is_some()
        })?;
    }
    if let Some(v) = cad.field("tooth_mark") {
        check_enum(name, "cad.tooth_mark", v, "three_line | two_line", |s| {
            ToothMark::parse(s).is_some()
        })?;
    }
    if let Some(v) = cad.field("oil_level") {
        check_enum(name, "cad.oil_level", v, "dashed | thin", |s| {
            OilLevelStyle::parse(s).is_some()
        })?;
    }
    if let Some(margins) = cad.field("margins") {
        check_margins(name, margins)?;
    }
    if let Some(defaults) = cad.field("defaults") {
        check_defaults(name, defaults)?;
    }
    if let Some(shafts) = cad.field("shafts") {
        check_shafts(name, shafts)?;
    }
    if let Some(style) = cad.field("style") {
        check_style(name, style)?;
    }
    if let Some(layers) = cad.field("layers") {
        check_layers(name, layers)?;
    }
    Ok(())
}

pub(super) fn declared_adoption(name: &str) -> Option<AdoptionRelation> {
    let cad = READY.get(name)?;
    cad.field("adoption")
        .and_then(Value::text)
        .and_then(AdoptionRelation::parse)
}

pub(super) fn declared_extends(name: &str) -> Option<&'static str> {
    let cad = READY.get(name)?;
    let raw = cad.field("extends").and_then(Value::text)?;
    FILES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(raw))
        .map(|(known, _)| *known)
}

fn validate_layer_pen(
    profile: &str,
    layer_name: &'static str,
    spec: &Value,
) -> Result<TypedLayerPen, SchemaError> {
    let scope = format!("cad.layers.{layer_name}");
    let need = |field: &'static str| {
        spec.field(field).ok_or_else(|| SchemaError::MissingField {
            profile: profile.to_owned(),
            key: field,
        })
    };
    let name = check_text(
        profile,
        &format!("{scope}.name"),
        need("name")?,
        "layer name",
    )?
    .to_owned();
    let color = check_color(profile, &format!("{scope}.color"), need("color")?)?;
    let width_mm = check_positive_len(profile, &format!("{scope}.width"), need("width")?)?;
    let line = spec
        .field("line")
        .and_then(Value::text)
        .unwrap_or("Continuous")
        .to_owned();
    let dash_mm = match spec.field("dash") {
        Some(Value::List(parts)) => parts
            .iter()
            .map(|p| check_positive_len(profile, &format!("{scope}.dash"), p))
            .collect::<Result<Vec<_>, _>>()?,
        Some(other) => {
            return Err(invalid(
                profile,
                &format!("{scope}.dash"),
                format!("{other:?}"),
                "list of positive lengths",
            ));
        }
        None => Vec::new(),
    };
    Ok(TypedLayerPen {
        name,
        color,
        width_mm,
        line,
        dash_mm,
    })
}

fn need_text<'a>(
    profile: &str,
    val: Option<&'a Value>,
    field: &'static str,
) -> Result<&'a str, SchemaError> {
    val.and_then(Value::text)
        .ok_or_else(|| SchemaError::MissingField {
            profile: profile.to_owned(),
            key: field,
        })
}

fn opt_parsed<T>(
    profile: &str,
    key: &str,
    raw: Option<&str>,
    default: T,
    expected: &'static str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<T, SchemaError> {
    match raw {
        Some(text) => parse(text).ok_or_else(|| invalid(profile, key, text.to_owned(), expected)),
        None => Ok(default),
    }
}

fn read_adoption(
    id: ProfileId,
    key: &str,
    raw: &Value,
) -> Result<Option<AdoptionRelation>, SchemaError> {
    if id == ProfileId::Iso {
        return Ok(None);
    }
    let rel =
        raw.field("adoption")
            .and_then(Value::text)
            .ok_or_else(|| SchemaError::MissingField {
                profile: key.to_owned(),
                key: "cad.adoption",
            })?;
    AdoptionRelation::parse(rel)
        .map(Some)
        .ok_or_else(|| invalid(key, "cad.adoption", rel.to_owned(), "IDT | MOD | COR"))
}

fn read_layers(
    key: &str,
    resolved: &Value,
) -> Result<BTreeMap<String, TypedLayerPen>, SchemaError> {
    let layers_val = resolved
        .field("layers")
        .ok_or_else(|| SchemaError::MissingField {
            profile: key.to_owned(),
            key: "cad.layers",
        })?;
    let mut layers = BTreeMap::new();
    for (ink, layer_name) in PENS {
        let Some(spec) = layers_val.field(layer_name) else {
            if matches!(ink, Ink::Cut | Ink::Phantom) {
                continue;
            }
            return Err(SchemaError::MissingLayer {
                profile: key.to_owned(),
                layer: layer_name,
            });
        };
        layers.insert(
            layer_name.to_owned(),
            validate_layer_pen(key, layer_name, spec)?,
        );
    }
    Ok(layers)
}

pub fn validate_profile(name: &str) -> Result<StandardProfile, SchemaError> {
    let id = ProfileId::parse(name).ok_or_else(|| SchemaError::UnknownProfile(name.to_owned()))?;
    let key = id.code();
    let raw = READY
        .get(key)
        .ok_or_else(|| SchemaError::UnknownProfile(name.to_owned()))?;
    validate_raw_profile(key, raw)?;
    resolve_chain(key).map_err(|error| SchemaError::Chain {
        profile: key.to_owned(),
        error,
    })?;
    let resolved = resolve_profile(key).map_err(|error| SchemaError::Chain {
        profile: key.to_owned(),
        error,
    })?;
    let env = infer_env(id.standard_id());
    let adoption = read_adoption(id, key, raw)?;
    let projection = opt_parsed(
        key,
        "cad.projection",
        resolved.field("projection").and_then(Value::text),
        Projection::First,
        "first | third",
        Projection::parse,
    )?;
    let decimal = match resolved
        .field("style")
        .and_then(|s| s.field("comma"))
        .and_then(Value::flag)
    {
        Some(true) => DecimalSep::Comma,
        Some(false) | None => DecimalSep::Dot,
    };
    let tooth_mark = opt_parsed(
        key,
        "cad.tooth_mark",
        resolved.field("tooth_mark").and_then(Value::text),
        env.tooth_mark,
        "three_line | two_line",
        ToothMark::parse,
    )?;
    let oil_level = opt_parsed(
        key,
        "cad.oil_level",
        resolved.field("oil_level").and_then(Value::text),
        env.oil_level,
        "dashed | thin",
        OilLevelStyle::parse,
    )?;
    let torque_unit = opt_parsed(
        key,
        "cad.shafts.units.torque",
        resolved
            .field("shafts")
            .and_then(|s| s.field("units"))
            .and_then(|u| u.field("torque"))
            .and_then(Value::text),
        env.torque_unit,
        "Nm | N*mm | lbf*in",
        TorqueUnit::parse,
    )?;
    let general_raw = need_text(
        key,
        resolved.field("defaults").and_then(|d| d.field("general")),
        "cad.defaults.general",
    )?;
    let general_tol = GeneralTol::parse(general_raw).ok_or_else(|| {
        invalid(
            key,
            "cad.defaults.general",
            general_raw.to_owned(),
            "non-empty general tolerance",
        )
    })?;
    let basic_rack = need_text(
        key,
        resolved
            .field("defaults")
            .and_then(|d| d.field("basic_rack")),
        "cad.defaults.basic_rack",
    )?
    .to_owned();
    let font = need_text(key, resolved.field("font"), "cad.font")?.to_owned();
    let numbers = need_text(key, resolved.field("numbers"), "cad.numbers")?.to_owned();
    let language = resolved
        .field("language")
        .and_then(Value::text)
        .unwrap_or(env.language)
        .to_owned();
    let layers = read_layers(key, &resolved)?;
    Ok(StandardProfile {
        id,
        adoption,
        language,
        projection,
        decimal,
        tooth_mark,
        oil_level,
        torque_unit,
        general_tol,
        basic_rack,
        margins: Margins::of(&resolved),
        font,
        numbers,
        layers,
    })
}

pub fn validate_all_profiles() -> Result<Vec<StandardProfile>, SchemaError> {
    FILES
        .into_iter()
        .map(|(name, _)| validate_profile(name))
        .collect()
}
