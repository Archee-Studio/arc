use arc_syntax::Op;

use crate::value::{Quantity, Value, Wrong, alike, combine, is_poly_zero};

#[derive(Clone, Copy)]
pub(super) enum Axis {
    X,
    Y,
}

pub(super) fn negate_coord(value: &Value) -> Result<Value, Wrong> {
    let minus = Value::Number(Quantity::plain(-1.0));
    let Some(q) = value.number() else {
        return Err(Wrong::new(
            format!("profile coordinate must be a number, got {}", value.what()),
            "use 2D points such as [10 mm, 20 mm]",
        ));
    };
    let written = !q.worked;
    match combine(Op::Mul, value, &minus)? {
        Value::Number(num) if written => Ok(Value::Number(Quantity {
            worked: false,
            ..num
        })),
        other => Ok(other),
    }
}

fn points_match(a: &[Value], b: &[Value]) -> bool {
    let (Some(ax), Some(ay), Some(bx), Some(by)) = (
        a.first().and_then(Value::number),
        a.get(1).and_then(Value::number),
        b.first().and_then(Value::number),
        b.get(1).and_then(Value::number),
    ) else {
        return false;
    };
    (ax.base - bx.base).abs() <= 1e-9 && (ay.base - by.base).abs() <= 1e-9
}

fn require_point<'a>(
    name: &str,
    item: &'a Value,
) -> Result<(&'a Value, &'a Value, &'a [Value]), Wrong> {
    let Value::List(coords) = item else {
        return Err(Wrong::new(
            format!(
                "`{name}` expects a list of [x, y] points, got {}",
                item.what()
            ),
            "pass points such as [[0 mm, 0 mm], [10 mm, 20 mm]]",
        ));
    };
    let [x, y, rest @ ..] = coords.as_slice() else {
        return Err(Wrong::new(
            format!("`{name}` expects each point to have at least [x, y]"),
            "pass points such as [[0 mm, 0 mm], [10 mm, 20 mm]]",
        ));
    };
    let (Some(xq), Some(yq)) = (x.number(), y.number()) else {
        return Err(Wrong::new(
            format!("`{name}` expects numeric [x, y] coordinates"),
            "pass points such as [[0 mm, 0 mm], [10 mm, 20 mm]]",
        ));
    };
    if !alike(xq.dims, yq.dims) && !is_poly_zero(xq) && !is_poly_zero(yq) {
        return Err(Wrong::new(
            format!(
                "`{name}` point coordinates have different units: {} vs {}",
                x.what(),
                y.what()
            ),
            "give x and y the same kind of unit",
        ));
    }
    Ok((x, y, rest))
}

pub(super) fn mirror_axis(pts: &Value, axis: Axis) -> Result<Value, Wrong> {
    let (name, hint) = match axis {
        Axis::X => ("mirror_x", "write mirror_x([[x, y], ...])"),
        Axis::Y => ("mirror_y", "write mirror_y([[x, y], ...])"),
    };
    let Value::List(items) = pts else {
        return Err(Wrong::new(
            format!("`{name}` needs a list of 2D points, got {}", pts.what()),
            hint,
        ));
    };
    if items.is_empty() {
        return Ok(Value::List(Vec::new()));
    }
    let mut out = Vec::with_capacity(items.len() * 2);
    for item in items {
        let (x, y, rest) = require_point(name, item)?;
        let mut pt = vec![x.clone(), y.clone()];
        pt.extend(rest.iter().cloned());
        out.push(Value::List(pt));
    }
    let first_pt = out.first().and_then(|v| match v {
        Value::List(c) => Some(c.clone()),
        _ => None,
    });
    for item in items.iter().rev() {
        let (ox, oy, rest) = require_point(name, item)?;
        let (x, y) = match axis {
            Axis::X => (negate_coord(ox)?, oy.clone()),
            Axis::Y => (ox.clone(), negate_coord(oy)?),
        };
        let mut mirrored = vec![x, y];
        mirrored.extend(rest.iter().cloned());
        let axis_coord = match axis {
            Axis::X => ox.number().map_or(1.0, |q| q.base),
            Axis::Y => oy.number().map_or(1.0, |q| q.base),
        };
        if axis_coord.abs() <= 1e-9 {
            let dup_last = out.last().is_some_and(|last| match last {
                Value::List(prev) => points_match(prev, &mirrored),
                _ => false,
            });
            let dup_first = first_pt
                .as_ref()
                .is_some_and(|first| points_match(first, &mirrored));
            if dup_last || dup_first {
                continue;
            }
        }
        out.push(Value::List(mirrored));
    }
    Ok(Value::List(out))
}

pub(super) fn translate_xy(pts: &Value, dx: &Value, dy: &Value) -> Result<Value, Wrong> {
    let hint = "write translate_xy(pts, dx, dy)";
    let Value::List(items) = pts else {
        return Err(Wrong::new(
            format!(
                "`translate_xy` needs a list of 2D points, got {}",
                pts.what()
            ),
            hint,
        ));
    };
    if dx.number().is_none() || dy.number().is_none() {
        return Err(Wrong::new(
            "`translate_xy` offsets dx and dy must be numbers",
            hint,
        ));
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let (ox, oy, rest) = require_point("translate_xy", item)?;
        let nx = combine(Op::Add, ox, dx)?;
        let ny = combine(Op::Add, oy, dy)?;
        let mut shifted = vec![nx, ny];
        shifted.extend(rest.iter().cloned());
        out.push(Value::List(shifted));
    }
    Ok(Value::List(out))
}
