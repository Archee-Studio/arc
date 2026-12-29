use std::collections::BTreeMap;

use arc_units::Dims;

use crate::drafting::lower::{
    BreakoutHint, BreakoutModeHint, DraftPartKind, DraftingHints, FluidMediumHint, HelixHint,
    HexHint, KnurlHint, RollingHint, RollingKind, SheetSpecHint, ThreadHint,
};
use crate::ops::lit::i64_to_f64;
use crate::rational::rational_to_f64;
use crate::value::Value;

pub(crate) fn parse_cad_fields(fields: &BTreeMap<String, Value>) -> DraftingHints {
    let whole = get_bool(fields, "whole").unwrap_or(false);
    let kind = get_str(fields, "kind")
        .and_then(DraftPartKind::parse)
        .unwrap_or_default();
    let hatch = get_bool(fields, "hatch");
    let hex = parse_hex(fields);
    let thread = parse_thread(fields);
    let helix = parse_helix(fields, kind);
    let rolling = parse_rolling(fields);
    let split_washer = get_bool(fields, "split")
        .or_else(|| get_bool(fields, "split_washer"))
        .unwrap_or(false);
    let knurl = get_str(fields, "knurl").and_then(KnurlHint::parse);
    let circles_m = parse_lengths_list(fields.get("circles"));
    let breakouts = parse_breakouts(fields);
    let media = parse_media(fields);
    let sheet = fields.get("sheet").and_then(parse_sheet);

    DraftingHints {
        whole,
        kind,
        hatch,
        hex,
        thread,
        helix,
        rolling,
        split_washer,
        knurl,
        circles_m,
        breakouts,
        media,
        sheet,
    }
}

fn parse_hex(fields: &BTreeMap<String, Value>) -> Option<HexHint> {
    let val = fields.get("hex")?;
    let double_flag = get_bool(fields, "hex_both")
        .or_else(|| get_bool(fields, "double_chamfered"))
        .unwrap_or(false);
    match val {
        Value::PartInstance(rec) => {
            let across_flats_m = get_length_m(&rec.fields, "across_flats")
                .or_else(|| get_length_m(&rec.fields, "across_flats_m"))
                .or_else(|| get_length_m(&rec.fields, "s"))
                .or_else(|| get_length_m(&rec.fields, "size"))?;
            let double_chamfered = get_bool(&rec.fields, "double_chamfered")
                .or_else(|| get_bool(&rec.fields, "hex_both"))
                .or_else(|| get_bool(&rec.fields, "both"))
                .unwrap_or(double_flag);
            Some(HexHint {
                across_flats_m,
                double_chamfered,
            })
        }
        other => Some(HexHint {
            across_flats_m: value_to_length_m(other)?,
            double_chamfered: double_flag,
        }),
    }
}

fn parse_thread(fields: &BTreeMap<String, Value>) -> Option<ThreadHint> {
    let val = fields.get("thread")?;
    let fallback_internal = get_bool(fields, "thread_internal")
        .or_else(|| get_bool(fields, "internal"))
        .unwrap_or(false);
    let fallback_cone = get_bool(fields, "blind_cone").unwrap_or(false);
    let fallback_len = get_length_m(fields, "thread_length");
    match val {
        Value::Text(s) | Value::Variant(s) => {
            let (major_d_m, pitch_m) = parse_metric_thread(s);
            Some(ThreadHint {
                spec_name: Some(s.clone()),
                major_d_m,
                pitch_m,
                length_m: fallback_len,
                internal: fallback_internal,
                blind_cone: fallback_cone,
            })
        }
        Value::PartInstance(rec) => {
            let spec_name = get_str(&rec.fields, "spec")
                .or_else(|| get_str(&rec.fields, "spec_name"))
                .or_else(|| get_str(&rec.fields, "name"))
                .map(str::to_owned);
            let (parsed_d, parsed_p) = spec_name
                .as_deref()
                .map_or((None, None), parse_metric_thread);
            let major_d_m = get_length_m(&rec.fields, "major_d")
                .or_else(|| get_length_m(&rec.fields, "major_d_m"))
                .or_else(|| get_length_m(&rec.fields, "d"))
                .or(parsed_d);
            let pitch_m = get_length_m(&rec.fields, "pitch")
                .or_else(|| get_length_m(&rec.fields, "pitch_m"))
                .or_else(|| get_length_m(&rec.fields, "p"))
                .or(parsed_p);
            let length_m = get_length_m(&rec.fields, "length")
                .or_else(|| get_length_m(&rec.fields, "length_m"))
                .or_else(|| get_length_m(&rec.fields, "len"))
                .or(fallback_len);
            let internal = get_bool(&rec.fields, "internal").unwrap_or(fallback_internal);
            let blind_cone = get_bool(&rec.fields, "blind_cone").unwrap_or(fallback_cone);
            Some(ThreadHint {
                spec_name,
                major_d_m,
                pitch_m,
                length_m,
                internal,
                blind_cone,
            })
        }
        _ => None,
    }
}

fn parse_metric_thread(spec: &str) -> (Option<f64>, Option<f64>) {
    let trimmed = spec.trim();
    let Some(rest) = trimmed
        .strip_prefix('M')
        .or_else(|| trimmed.strip_prefix('m'))
    else {
        return (None, None);
    };
    let (d_str, p_opt) = if let Some((a, b)) = rest.split_once(['x', 'X', '×']) {
        (a.trim(), Some(b.trim()))
    } else {
        (rest.trim(), None)
    };
    let major_d_m = take_leading_number(d_str)
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v / 1000.0);
    let pitch_m = p_opt
        .map(take_leading_number)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v / 1000.0);
    (major_d_m, pitch_m)
}

fn take_leading_number(s: &str) -> &str {
    let end = s
        .bytes()
        .position(|b| !(b.is_ascii_digit() || b == b'.'))
        .unwrap_or(s.len());
    s.get(..end).unwrap_or("")
}

fn parse_helix(fields: &BTreeMap<String, Value>, kind: DraftPartKind) -> Option<HelixHint> {
    let default_worm = kind == DraftPartKind::Worm;
    if let Some(Value::PartInstance(rec)) = fields.get("helix") {
        let slant_rad = get_angle_rad(&rec.fields, "slant")
            .or_else(|| get_angle_rad(&rec.fields, "slant_rad"))
            .or_else(|| get_angle_rad(&rec.fields, "angle"))
            .unwrap_or(0.0);
        let is_worm = get_bool(&rec.fields, "is_worm")
            .or_else(|| get_bool(&rec.fields, "worm"))
            .unwrap_or(default_worm);
        let pitch_d_m = get_length_m(&rec.fields, "pitch_d")
            .or_else(|| get_length_m(&rec.fields, "pitch_d_m"));
        let throat_r_m = get_length_m(&rec.fields, "throat_r")
            .or_else(|| get_length_m(&rec.fields, "throat_r_m"));
        return Some(HelixHint {
            slant_rad,
            is_worm,
            pitch_d_m,
            throat_r_m,
        });
    }
    let slant_rad =
        get_angle_rad(fields, "slant").or_else(|| get_angle_rad(fields, "slant_rad"))?;
    let is_worm = get_bool(fields, "is_worm").unwrap_or(default_worm);
    let pitch_d_m = get_length_m(fields, "pitch_d").or_else(|| get_length_m(fields, "pitch_d_m"));
    let throat_r_m =
        get_length_m(fields, "throat_r").or_else(|| get_length_m(fields, "throat_r_m"));
    Some(HelixHint {
        slant_rad,
        is_worm,
        pitch_d_m,
        throat_r_m,
    })
}

fn parse_rolling(fields: &BTreeMap<String, Value>) -> Option<RollingHint> {
    let val = fields.get("rolling")?;
    let outer_slope =
        get_angle_rad(fields, "slope").or_else(|| get_angle_rad(fields, "slope_rad"));
    match val {
        Value::Text(s) | Value::Variant(s) => Some(RollingHint {
            kind: RollingKind::parse(s)?,
            slope_rad: outer_slope,
        }),
        Value::PartInstance(rec) => {
            let kind = get_str(&rec.fields, "kind")
                .or_else(|| get_str(&rec.fields, "type"))
                .and_then(RollingKind::parse)?;
            let slope_rad = get_angle_rad(&rec.fields, "slope")
                .or_else(|| get_angle_rad(&rec.fields, "slope_rad"))
                .or(outer_slope);
            Some(RollingHint { kind, slope_rad })
        }
        _ => None,
    }
}

fn parse_breakouts(fields: &BTreeMap<String, Value>) -> Vec<BreakoutHint> {
    let val = fields
        .get("open")
        .or_else(|| fields.get("breakouts"))
        .or_else(|| fields.get("breakout"));
    match val {
        Some(Value::List(items)) => items.iter().filter_map(parse_single_breakout).collect(),
        Some(single @ Value::PartInstance(_)) => parse_single_breakout(single).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn parse_single_breakout(val: &Value) -> Option<BreakoutHint> {
    let Value::PartInstance(rec) = val else {
        return None;
    };
    let of = get_str(&rec.fields, "of").map(str::to_owned);
    let view = get_str(&rec.fields, "view").map(str::to_owned);
    let polygon_2d_m = rec
        .fields
        .get("polygon")
        .or_else(|| rec.fields.get("polygon_2d"))
        .or_else(|| rec.fields.get("poly"))
        .or_else(|| rec.fields.get("points"))
        .or_else(|| rec.fields.get("pts"))
        .map(parse_points_2d)
        .unwrap_or_default();
    let slice = get_length_m(&rec.fields, "slice")
        .or_else(|| get_length_m(&rec.fields, "depth"))
        .or_else(|| get_length_m(&rec.fields, "z"));
    let exclude = parse_string_list(rec.fields.get("exclude"));
    let mode = get_str(&rec.fields, "mode")
        .and_then(BreakoutModeHint::parse)
        .unwrap_or_default();
    Some(BreakoutHint {
        of,
        view,
        polygon_2d_m,
        slice,
        exclude,
        mode,
    })
}

fn parse_media(fields: &BTreeMap<String, Value>) -> Vec<FluidMediumHint> {
    let val = fields.get("media").or_else(|| fields.get("medium"));
    match val {
        Some(Value::List(items)) => items.iter().filter_map(parse_single_medium).collect(),
        Some(single @ Value::PartInstance(_)) => parse_single_medium(single).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn parse_single_medium(val: &Value) -> Option<FluidMediumHint> {
    let Value::PartInstance(rec) = val else {
        return None;
    };
    let kind = get_str(&rec.fields, "kind")
        .or_else(|| get_str(&rec.fields, "name"))
        .unwrap_or("fluid")
        .to_owned();
    let low_m = get_length_m(&rec.fields, "low").or_else(|| get_length_m(&rec.fields, "low_m"));
    let high_m = get_length_m(&rec.fields, "high").or_else(|| get_length_m(&rec.fields, "high_m"));
    let views = parse_string_list(rec.fields.get("views").or_else(|| rec.fields.get("view")));
    Some(FluidMediumHint {
        kind,
        low_m,
        high_m,
        views,
    })
}

fn parse_sheet(val: &Value) -> Option<SheetSpecHint> {
    let Value::PartInstance(rec) = val else {
        return None;
    };
    let mut spec = SheetSpecHint::default();
    if let Some(size) = get_str(&rec.fields, "size") {
        spec.size = size.to_owned();
    }
    if let Some(std_name) = get_str(&rec.fields, "standard") {
        spec.standard = std_name.to_owned();
    }
    if let Some(lang) = get_str(&rec.fields, "language").or_else(|| get_str(&rec.fields, "lang")) {
        spec.language = lang.to_owned();
    }
    let default_comma = matches!(
        spec.standard.to_ascii_uppercase().as_str(),
        "TCVN" | "DIN" | "GOST"
    );
    spec.decimal_comma = get_bool(&rec.fields, "decimal_comma").unwrap_or(default_comma);
    if let Some((num, den)) = rec.fields.get("scale").and_then(parse_scale) {
        spec.scale_num = num;
        spec.scale_den = den;
    }
    if let Some(num) = rec.fields.get("scale_num").and_then(value_to_pos_u32) {
        spec.scale_num = num;
    }
    if let Some(den) = rec.fields.get("scale_den").and_then(value_to_pos_u32) {
        spec.scale_den = den;
    }
    spec.views = parse_string_list(rec.fields.get("views"));
    Some(spec)
}

fn parse_scale(val: &Value) -> Option<(u32, u32)> {
    match val {
        Value::Text(s) | Value::Variant(s) => {
            let (a, b) = s.split_once([':', '/'])?;
            let num = a.trim().parse::<u32>().ok().filter(|n| *n > 0)?;
            let den = b.trim().parse::<u32>().ok().filter(|n| *n > 0)?;
            Some((num, den))
        }
        Value::Rational { num, den } => {
            let n = u32::try_from(*num).ok().filter(|v| *v > 0)?;
            let d = u32::try_from(*den).ok().filter(|v| *v > 0)?;
            Some((n, d))
        }
        Value::Int(n) => Some((u32::try_from(*n).ok().filter(|v| *v > 0)?, 1)),
        _ => None,
    }
}

fn get_bool(fields: &BTreeMap<String, Value>, key: &str) -> Option<bool> {
    match fields.get(key) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    }
}

fn get_str<'a>(fields: &'a BTreeMap<String, Value>, key: &str) -> Option<&'a str> {
    match fields.get(key) {
        Some(Value::Text(s) | Value::Variant(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn get_length_m(fields: &BTreeMap<String, Value>, key: &str) -> Option<f64> {
    fields.get(key).and_then(value_to_length_m)
}

fn get_angle_rad(fields: &BTreeMap<String, Value>, key: &str) -> Option<f64> {
    fields.get(key).and_then(value_to_angle_rad)
}

fn value_to_length_m(val: &Value) -> Option<f64> {
    value_to_dim_f64(val, Dims::LENGTH)
}

fn value_to_angle_rad(val: &Value) -> Option<f64> {
    value_to_dim_f64(val, Dims::ANGLE)
}

fn value_to_dim_f64(val: &Value, expected: Dims) -> Option<f64> {
    match val {
        Value::Qty(q) | Value::Fitted { size: q, .. } if q.base.is_finite() && (q.dims == expected || q.dims.is_dimensionless()) => {
            Some(q.base)
        }
        Value::Int(n) => i64_to_f64(*n).ok(),
        Value::Rational { num, den } => rational_to_f64(*num, *den).ok(),
        _ => None,
    }
}

fn value_to_pos_u32(val: &Value) -> Option<u32> {
    match val {
        Value::Int(n) => u32::try_from(*n).ok().filter(|v| *v > 0),
        _ => None,
    }
}

fn parse_lengths_list(val: Option<&Value>) -> Vec<f64> {
    match val {
        Some(Value::List(items)) => items.iter().filter_map(value_to_length_m).collect(),
        Some(single) => value_to_length_m(single).into_iter().collect(),
        None => Vec::new(),
    }
}

fn parse_points_2d(val: &Value) -> Vec<[f64; 2]> {
    let Value::List(items) = val else {
        return Vec::new();
    };
    let mut pts = Vec::with_capacity(items.len());
    for item in items {
        if let Value::List(coords) = item
            && let [xv, yv] = coords.as_slice()
            && let (Some(x), Some(y)) = (value_to_length_m(xv), value_to_length_m(yv))
        {
            pts.push([x, y]);
        }
    }
    pts
}

fn parse_string_list(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|v| match v {
                Value::Text(s) | Value::Variant(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        Some(Value::Text(s) | Value::Variant(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}
