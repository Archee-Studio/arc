use std::f64::consts::TAU;

use arc_syntax::DIM_STEP;

use crate::fit::{it_width_um, limits_um};
use crate::value::{Quantity, Value, Wrong, alike, is_poly_zero};

const LENGTH: [i16; 5] = [DIM_STEP, 0, 0, 0, 0];

const COARSE_PITCH: [(f64, f64); 25] = [
    (1.0, 0.25),
    (1.2, 0.25),
    (1.6, 0.35),
    (2.0, 0.4),
    (2.5, 0.45),
    (3.0, 0.5),
    (4.0, 0.7),
    (5.0, 0.8),
    (6.0, 1.0),
    (8.0, 1.25),
    (10.0, 1.5),
    (12.0, 1.75),
    (14.0, 2.0),
    (16.0, 2.0),
    (18.0, 2.5),
    (20.0, 2.5),
    (22.0, 2.5),
    (24.0, 3.0),
    (27.0, 3.0),
    (30.0, 3.5),
    (36.0, 4.0),
    (42.0, 4.5),
    (48.0, 5.0),
    (56.0, 5.5),
    (64.0, 6.0),
];

fn len(mm: f64) -> Value {
    Value::Number(Quantity::length(mm))
}

fn require_len(name: &str, value: &Value) -> Result<f64, Wrong> {
    let Some(q) = value.number() else {
        return Err(Wrong::new(
            format!("`{name}` needs a length, got {}", value.what()),
            "pass a length such as 20 mm",
        ));
    };
    if q.dims != LENGTH && !is_poly_zero(q) {
        return Err(Wrong::new(
            format!("`{name}` needs a length, got {}", value.what()),
            "pass a length such as 20 mm",
        ));
    }
    if !q.base.is_finite() {
        return Err(Wrong::new(
            format!("`{name}` needs a finite length"),
            "pass a positive finite length",
        ));
    }
    Ok(q.base)
}

pub(crate) fn hex_profile(args: &[Value]) -> Result<Value, Wrong> {
    let [af_val] = args else {
        return Err(Wrong::new(
            "`hex` takes one flat-to-flat width",
            "write hex(19 mm)",
        ));
    };
    let af = require_len("hex", af_val)?;
    if af <= 0.0 {
        return Err(Wrong::new(
            "`hex` flat-to-flat width must be greater than 0 mm",
            "pass a positive length such as hex(19 mm)",
        ));
    }
    let radius = af / 3.0_f64.sqrt();
    let mut pts = Vec::with_capacity(6);
    for k in 0..6_u8 {
        let angle = TAU * f64::from(k) / 6.0;
        let (sin, cos) = angle.sin_cos();
        pts.push(Value::List(vec![len(radius * cos), len(radius * sin)]));
    }
    Ok(Value::List(pts))
}

pub(crate) fn rect_profile(args: &[Value]) -> Result<Value, Wrong> {
    let (w_val, h_val, r_val) = match args {
        [w, h] => (w, h, None),
        [w, h, r] => (w, h, Some(r)),
        _ => {
            return Err(Wrong::new(
                "`rect` takes width, height, and optional corner radius",
                "write rect(40 mm, 20 mm) or rect(40 mm, 20 mm, 3 mm)",
            ));
        }
    };
    let w = require_len("rect", w_val)?;
    let h = require_len("rect", h_val)?;
    if w <= 0.0 || h <= 0.0 {
        return Err(Wrong::new(
            "`rect` width and height must be greater than 0 mm",
            "pass positive lengths such as rect(40 mm, 20 mm)",
        ));
    }
    let r = match r_val {
        Some(rv) => require_len("rect", rv)?,
        None => 0.0,
    };
    let max_r = w.min(h) / 2.0;
    if r < 0.0 || r > max_r + 1e-9 {
        return Err(Wrong::new(
            format!("`rect` corner radius must be in 0..={max_r} mm"),
            "choose a corner radius at most half the shorter side",
        ));
    }
    let (hw, hh) = (w / 2.0, h / 2.0);
    let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    let pts = corners
        .into_iter()
        .map(|(x, y)| {
            if r > 0.0 {
                Value::List(vec![len(x), len(y), len(r)])
            } else {
                Value::List(vec![len(x), len(y)])
            }
        })
        .collect();
    Ok(Value::List(pts))
}

pub(crate) fn stadium_profile(args: &[Value]) -> Result<Value, Wrong> {
    let [l_val, w_val] = args else {
        return Err(Wrong::new(
            "`stadium` takes overall length and width",
            "write stadium(60 mm, 20 mm)",
        ));
    };
    let l = require_len("stadium", l_val)?;
    let w = require_len("stadium", w_val)?;
    if l <= 0.0 || w <= 0.0 {
        return Err(Wrong::new(
            "`stadium` length and width must be greater than 0 mm",
            "pass positive lengths such as stadium(60 mm, 20 mm)",
        ));
    }
    if l + 1e-9 < w {
        return Err(Wrong::new(
            "`stadium` length must be at least its width",
            "write stadium(longer, shorter)",
        ));
    }
    let r = w / 2.0;
    let dx = ((l - w) / 2.0).max(0.0);
    if dx <= 1e-9 {
        return Ok(Value::List(vec![Value::Record(vec![
            ("at".to_owned(), Value::List(vec![len(0.0), len(0.0)])),
            ("r".to_owned(), len(r)),
        ])]));
    }
    Ok(Value::List(vec![
        Value::Record(vec![
            ("at".to_owned(), Value::List(vec![len(-dx), len(0.0)])),
            ("r".to_owned(), len(r)),
        ]),
        Value::Record(vec![
            ("at".to_owned(), Value::List(vec![len(dx), len(0.0)])),
            ("r".to_owned(), len(r)),
        ]),
    ]))
}

pub(crate) fn thread_info(spec: &str) -> Result<Value, Wrong> {
    let bad = || {
        Wrong::new(
            format!("invalid ISO metric thread `{spec}`"),
            "write e.g. thread(\"M10\") or thread(\"M12x1.75\")",
        )
    };
    let clean = spec.trim();
    let rest = clean.strip_prefix('M').ok_or_else(bad)?;
    let (major, pitch, coarse) = match rest.split_once('x') {
        Some((d_str, p_str)) => {
            let d = d_str.parse::<f64>().ok().ok_or_else(bad)?;
            let p = p_str.parse::<f64>().ok().ok_or_else(bad)?;
            if !d.is_finite() || !p.is_finite() || d <= 0.0 || p <= 0.0 {
                return Err(bad());
            }
            let is_coarse = COARSE_PITCH
                .iter()
                .any(|(cd, cp)| (cd - d).abs() < 1e-9 && (cp - p).abs() < 1e-9);
            (d, p, is_coarse)
        }
        None => {
            let d = rest.parse::<f64>().ok().ok_or_else(bad)?;
            if !d.is_finite() || d <= 0.0 {
                return Err(bad());
            }
            let (_, p) = COARSE_PITCH
                .iter()
                .find(|(cd, _)| (cd - d).abs() < 1e-9)
                .ok_or_else(bad)?;
            (d, *p, true)
        }
    };
    let minor = major - 1.082_531_75 * pitch;
    let tap_drill = major - pitch;
    if minor <= 0.0 || tap_drill <= 0.0 {
        return Err(bad());
    }
    Ok(Value::Record(vec![
        ("name".to_owned(), Value::Text(clean.to_owned())),
        ("major".to_owned(), len(major)),
        ("pitch".to_owned(), len(pitch)),
        ("minor".to_owned(), len(minor)),
        ("tap_drill".to_owned(), len(tap_drill)),
        ("coarse".to_owned(), Value::Flag(coarse)),
    ]))
}

fn class_grade(nominal_mm: f64, class: &str) -> bool {
    let Some(at) = class.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let (letters, number) = class.split_at(at);
    if letters.is_empty()
        || letters.chars().count() > 2
        || !letters.chars().all(|c| c.is_ascii_alphabetic())
    {
        return false;
    }
    let Ok(grade) = number.parse::<u32>() else {
        return false;
    };
    it_width_um(nominal_mm, grade).is_some()
}

pub(crate) fn validated_fit(size: &Quantity, fit: &str) -> Result<Value, Wrong> {
    let trimmed = fit.trim();
    if trimmed.is_empty() {
        return Err(Wrong::new(
            "ISO fit class cannot be empty",
            "write e.g. `40 mm @ H7` or `fit(40 mm, \"H7/k6\")`",
        ));
    }
    if crate::eval::parse_tol_fit(trimmed).is_some() {
        return Ok(Value::Number(Quantity {
            fit: Some(trimmed.to_owned()),
            ..size.clone()
        }));
    }
    if size.dims != LENGTH {
        return Err(Wrong::new(
            format!(
                "ISO fit `{trimmed}` requires a length, got {}",
                arc_syntax::describe(size.dims)
            ),
            "apply ISO 286 fits to lengths such as `40 mm @ H7/k6`",
        ));
    }
    for part in trimmed.split('/') {
        if limits_um(size.base, part).is_some() || class_grade(size.base, part) {
            continue;
        }
        return Err(Wrong::new(
            format!(
                "unknown or out-of-range ISO 286 fit `{part}` for {} mm",
                size.base
            ),
            "use a valid ISO 286 tolerance class such as H7, k6, g6 or H7/k6",
        ));
    }
    Ok(Value::Number(Quantity {
        fit: Some(trimmed.to_owned()),
        ..size.clone()
    }))
}

pub(crate) fn atan2(args: &[Value]) -> Result<Value, Wrong> {
    let [Some(up), Some(along)] = [0, 1].map(|index| args.get(index).and_then(Value::number))
    else {
        return Err(Wrong::new("`atan2` needs two numbers", "write atan2(y, x)"));
    };
    if !is_poly_zero(up) && !is_poly_zero(along) && !alike(up.dims, along.dims) {
        return Err(Wrong::new(
            "`atan2` got different kinds of units",
            "give both values the same kind of unit",
        ));
    }
    if up.base == 0.0 && along.base == 0.0 {
        return Err(Wrong::new(
            "`atan2` has no angle at [0, 0]",
            "give a point away from the origin",
        ));
    }
    Ok(Value::Number(Quantity {
        base: up.base.atan2(along.base),
        dims: [0, 0, 0, 0, DIM_STEP],
        unit: Some("deg".to_owned()),
        fit: None,
        worked: true,
    }))
}

pub(crate) fn hypot_vals(args: &[Value]) -> Result<Value, Wrong> {
    if args.is_empty() {
        return Err(Wrong::new(
            "`hypot` needs at least one number",
            "write hypot(x, y)",
        ));
    }
    let mut ref_q: Option<&Quantity> = None;
    let mut acc = 0.0_f64;
    for arg in args {
        let Some(q) = arg.number() else {
            return Err(Wrong::new(
                format!("`hypot` needs numbers, got {}", arg.what()),
                "pass numbers with the same unit",
            ));
        };
        if !is_poly_zero(q) {
            if let Some(first) = ref_q {
                if !alike(first.dims, q.dims) {
                    return Err(Wrong::new(
                        "`hypot` got different kinds of units",
                        "give every value the same kind of unit",
                    ));
                }
            } else {
                ref_q = Some(q);
            }
        }
        acc = acc.hypot(q.base);
    }
    let out = match ref_q {
        Some(first) => Quantity {
            base: acc,
            dims: first.dims,
            unit: first.unit.clone(),
            fit: None,
            worked: true,
        },
        None => Quantity::plain(acc),
    };
    Ok(Value::Number(out))
}

pub(crate) fn bare_text(text: &str, starts: &[Value], ends: &[Value]) -> String {
    let loose: &[char] = &[' ', '+', '-', '/'];
    let words = |list: &[Value]| -> Vec<String> {
        let words = list
            .iter()
            .filter_map(|word| word.text().map(str::to_owned));
        words.filter(|word| !word.is_empty()).collect()
    };
    let (starts, ends) = (words(starts), words(ends));
    let mut rest = text.trim();
    while let Some(next) = starts
        .iter()
        .find_map(|word| rest.strip_prefix(word.as_str()))
    {
        rest = next.trim_start_matches(loose);
    }
    let least = |next: &&str| next.chars().any(|one| one.is_ascii_digit());
    while let Some(next) = ends
        .iter()
        .find_map(|word| rest.strip_suffix(word.as_str()).filter(least))
    {
        rest = next.trim_end_matches(loose);
    }
    rest.to_owned()
}

#[cfg(test)]
#[path = "profile.test.rs"]
mod tests;
