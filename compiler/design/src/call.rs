mod norm;

use arc_syntax::{DIM_STEP, Dims};

use crate::around::{around, polar};
use crate::profile;
use crate::tooth::{Lean, involute};
use crate::value::{Quantity, Value, Wrong, alike};

#[derive(Clone, Copy, Debug)]
pub struct Function {
    pub name: &'static str,
    pub form: &'static str,
    pub note: &'static str,
    pub arity: (usize, usize),
}

const fn function(
    name: &'static str,
    form: &'static str,
    note: &'static str,
    low: usize,
    high: usize,
) -> Function {
    Function {
        name,
        form,
        note,
        arity: (low, high),
    }
}

pub(crate) const PLACES: [&str; 2] = ["point", "axis"];

pub const FUNCTIONS: [Function; 37] = [
    function("min", "min(a, b, ...)", "the smallest", 1, 99),
    function("max", "max(a, b, ...)", "the largest", 1, 99),
    function("sum", "sum(list)", "everything in the list added up", 1, 1),
    function("count", "count(list)", "how many items", 1, 1),
    function("abs", "abs(x)", "without its sign", 1, 1),
    function("sqrt", "sqrt(x)", "square root, units included", 1, 1),
    function("sin", "sin(angle)", "sine", 1, 1),
    function("cos", "cos(angle)", "cosine", 1, 1),
    function("tan", "tan(angle)", "tangent", 1, 1),
    function("asin", "asin(x)", "the angle with this sine", 1, 1),
    function("acos", "acos(x)", "the angle with this cosine", 1, 1),
    function("atan", "atan(x)", "the angle with this tangent", 1, 1),
    function("atan2", "atan2(y, x)", "polar angle", 2, 2),
    function("round", "round(x, step)", "to the nearest step", 2, 2),
    function("floor", "floor(x, step)", "down to a step", 2, 2),
    function("ceil", "ceil(x, step)", "up to a step", 2, 2),
    function(
        "if",
        "if(test, a, b)",
        "a when the test holds, else b",
        3,
        3,
    ),
    function("fit", "fit(size, \"H7\")", "the size with this fit", 2, 2),
    function(
        "pick",
        "pick(rows, \"column\", value, { other = 0 mm })",
        "first row matching text or reaching number; optional record fills missing fields",
        3,
        4,
    ),
    function(
        "bare",
        "bare(text, starts, ends)",
        "the text without these words at its start and end",
        3,
        3,
    ),
    function(
        "polar",
        "polar(radius, angle)",
        "the place at this radius and angle, as [x, y]",
        2,
        2,
    ),
    function(
        "around",
        "around(count, items)",
        "outline items repeated evenly about [0, 0]",
        2,
        2,
    ),
    function(
        "involute",
        "involute(module, teeth, shift, helix, cone)",
        "true-tooth outline; shift, helix and cone are optional",
        2,
        5,
    ),
    function(
        "point",
        "point(body.end, 5 mm)",
        "where a face landed, as [x, y, z], that far along its axis; only in a check",
        1,
        2,
    ),
    function(
        "axis",
        "axis(body.end)",
        "which way a face or a shape points, as [x, y, z]; only in a check",
        1,
        1,
    ),
    function(
        "gap",
        "gap(point(a), point(b))",
        "how far apart two points are",
        2,
        2,
    ),
    function(
        "angle",
        "angle(axis(a), axis(b))",
        "the angle between two axes",
        2,
        2,
    ),
    function(
        "has",
        "has(list_or_text, item)",
        "whether the text or list holds this item",
        2,
        2,
    ),
    function(
        "swap",
        "swap(text, \"old\", \"new\")",
        "the text with every old part written as new",
        3,
        3,
    ),
    function(
        "table",
        "table(\"name.tsv\")",
        "rows of a unit-headed .tsv catalog table",
        1,
        1,
    ),
    function(
        "table_source",
        "table_source(\"name.tsv\")",
        "source note of a .tsv catalog table",
        1,
        1,
    ),
    function("hypot", "hypot(a, b, ...)", "Euclidean norm", 1, 99),
    function("hex", "hex(af)", "hexagon outline", 1, 1),
    function("rect", "rect(w, h, r)", "rectangle outline", 2, 3),
    function("stadium", "stadium(l, w)", "obround outline", 2, 2),
    function("thread", "thread(spec)", "ISO metric thread", 1, 1),
    function(
        "weighted_norm",
        "weighted_norm(rows, v, w, r, p)",
        "weighted power mean",
        5,
        5,
    ),
];

const ANGLE: Dims = [0, 0, 0, 0, DIM_STEP];

fn numbers<'a>(name: &str, args: &'a [Value]) -> Result<Vec<&'a Quantity>, Wrong> {
    args.iter()
        .map(|arg| {
            arg.number().ok_or_else(|| {
                Wrong::new(
                    format!("`{name}` needs numbers, got {}", arg.what()),
                    "pass a number with its unit",
                )
            })
        })
        .collect()
}

fn turned(name: &str, size: &Quantity) -> Result<f64, Wrong> {
    let plain = size.dims == [0; 5];
    if size.dims == ANGLE || plain && (size.worked || size.base == 0.0) {
        return Ok(size.base);
    }
    let fix = if plain {
        format!(
            "write {name}({0} deg) for degrees or {name}({0} rad) for radians",
            size.base
        )
    } else {
        format!("write {name}(20 deg), or a plain number of radians such as {name}(pi / 9)")
    };
    Err(Wrong::new(format!("`{name}` needs an angle"), fix))
}

fn same(name: &str, values: &[&Quantity]) -> Result<(), Wrong> {
    let Some(first) = values
        .iter()
        .copied()
        .find(|v| !crate::value::is_poly_zero(v))
    else {
        return Ok(());
    };
    if values
        .iter()
        .all(|v| alike(v.dims, first.dims) || crate::value::is_poly_zero(v))
    {
        return Ok(());
    }
    Err(Wrong::new(
        format!("`{name}` got different kinds of units"),
        "give every value the same kind of unit",
    ))
}

fn row_has(fields: &[(String, Value)], name: &str) -> bool {
    fields.iter().any(|(known, _)| known == name)
}

fn slip(fields: &[(String, Value)], missing: &[(String, Value)]) -> Result<(), Wrong> {
    let long = |(name, _): &&(String, Value)| name.len() > 3;
    let letters = |name: &str| {
        let mut letters: Vec<char> = name.chars().collect();
        letters.sort_unstable();
        letters
    };
    for (name, _) in fields.iter().filter(long) {
        let names = || missing.iter().filter(long).map(|(name, _)| name.as_str());
        let mixed = names().find(|known| letters(known) == letters(name));
        if let Some(near) = mixed.or_else(|| arc_syntax::nearest(name, names())) {
            let row = fields.first().map_or_else(String::new, |(name, value)| {
                format!("the row with {name} = {value}")
            });
            return Err(Wrong::new(
                format!("{row} has `{name}`, which nothing reads"),
                format!("did you mean `{near}`?"),
            ));
        }
    }
    Ok(())
}

fn row_keys(row: &Value) -> String {
    match row {
        Value::Record(fields) if !fields.is_empty() => fields
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Record(_) => "no columns".to_owned(),
        other => format!("not a record, got {}", other.what()),
    }
}

fn pick(rows: &Value, column: &Value, wanted: &Value) -> Result<Value, Wrong> {
    let (Value::List(rows), Value::Text(column)) = (rows, column) else {
        return Err(Wrong::new(
            "`pick` needs a list of rows and a column name",
            "write pick(rows, \"column\", value)",
        ));
    };
    let mut seen = Vec::new();
    for row in rows {
        let cell = row.field(column).ok_or_else(|| {
            let has = row_keys(row);
            let fix = match row {
                Value::Record(fields) if !fields.is_empty() => {
                    let near =
                        arc_syntax::nearest(column, fields.iter().map(|(name, _)| name.as_str()));
                    near.map_or_else(
                        || {
                            format!(
                                "pass one of the row's columns ({has}), or add `{column}` to every row"
                            )
                        },
                        |near| format!("did you mean `{near}`? (this row has: {has})"),
                    )
                }
                Value::Record(_) => format!("add `{column}` to every row in the list"),
                _ => "pass a list of records like [{ col = val }]".to_owned(),
            };
            Wrong::new(
                format!("a row is missing column `{column}` (has: {has})"),
                fix,
            )
        })?;
        let hit = match (cell, wanted) {
            (Value::Number(cell), Value::Number(wanted)) if alike(cell.dims, wanted.dims) => {
                cell.base >= wanted.base - 1e-9
            }
            (Value::Text(cell), Value::Text(wanted)) => cell == wanted,
            _ => {
                return Err(Wrong::new(
                    format!(
                        "column `{column}` holds {}, not {}",
                        cell.what(),
                        wanted.what()
                    ),
                    "look up the same kind of value",
                ));
            }
        };
        if hit {
            return Ok(row.clone());
        }
        seen.push(cell.to_string());
    }
    let fix = if seen.is_empty() {
        format!("the table is empty; add a row with `{column}`")
    } else if let Value::Text(want) = wanted {
        let names = seen.iter().map(|one| one.trim_matches('"'));
        match arc_syntax::nearest_within(want, names, 2) {
            Some(near) => format!("did you mean `{near}`? the table holds {}", seen.join(", ")),
            None => format!("the table holds {}", seen.join(", ")),
        }
    } else {
        format!("the table holds {}", seen.join(", "))
    };
    Err(Wrong::new(
        format!("no row has `{column}` for {wanted}"),
        fix,
    ))
}

pub(crate) fn call(name: &str, args: &[Value]) -> Result<Value, Wrong> {
    let Some(known) = FUNCTIONS.iter().find(|known| known.name == name) else {
        let near = arc_syntax::nearest(name, FUNCTIONS.iter().map(|known| known.name));
        return Err(Wrong::new(
            format!("there is no function `{name}`"),
            near.map_or_else(
                || "run `arc search function` to list them".to_owned(),
                |near| format!("did you mean `{near}`?"),
            ),
        ));
    };
    if args.len() < known.arity.0 || args.len() > known.arity.1 {
        return Err(Wrong::new(
            format!("`{name}` got {} values", args.len()),
            format!("write {}", known.form),
        ));
    }
    match (name, args) {
        ("if", [Value::Flag(test), a, b]) => return Ok(if *test { a } else { b }.clone()),
        ("if", _) => {
            return Err(Wrong::new(
                "`if` needs a test first",
                "write if(a > b, x, y)",
            ));
        }
        ("pick", [rows, column, wanted]) => return pick(rows, column, wanted),
        ("pick", [rows, column, wanted, Value::Record(rest)]) => {
            let row = pick(rows, column, wanted)?;
            return Ok(match row {
                Value::Record(mut fields) => {
                    let missing = rest.iter().filter(|(name, _)| !row_has(&fields, name));
                    let missing: Vec<_> = missing.cloned().collect();
                    slip(&fields, &missing)?;
                    fields.extend(missing);
                    Value::Record(fields)
                }
                other => other,
            });
        }
        ("fit", [Value::Number(size), Value::Text(fit)]) => {
            return profile::validated_fit(size, fit);
        }
        ("hypot", _) => return profile::hypot_vals(args),
        ("atan2", _) => return profile::atan2(args),
        ("hex", _) => return profile::hex_profile(args),
        ("rect", _) => return profile::rect_profile(args),
        ("stadium", _) => return profile::stadium_profile(args),
        ("thread", [Value::Text(spec)]) => return profile::thread_info(spec),
        ("weighted_norm", _) => return norm::weighted_norm(args),
        ("bare", [Value::Text(text), Value::List(starts), Value::List(ends)]) => {
            return Ok(Value::Text(profile::bare_text(text, starts, ends)));
        }
        ("polar", [Value::Number(radius), Value::Number(angle)]) => {
            let (wide, turn) = (
                radius.dims == Quantity::length(1.0).dims,
                angle.dims == ANGLE,
            );
            if !wide || !turn {
                return Err(Wrong::new(
                    "`polar` needs a length and an angle",
                    "write polar(40 mm, 30 deg)",
                ));
            }
            return Ok(polar(radius, angle));
        }
        ("around", [Value::Number(count), Value::List(items)]) => {
            return around(count.base, items);
        }
        ("involute", [Value::Number(module), rest @ ..]) => {
            let mut rest = numbers(name, rest)?.into_iter().map(|value| value.base);
            let teeth = rest.next().unwrap_or(0.0);
            let mut next = || rest.next().unwrap_or(0.0);
            let (shift, helix, cone) = (next(), next(), next());
            return involute(module, teeth, Lean { shift, helix, cone });
        }
        ("point" | "axis", [place, rest @ ..]) => return seat(name, place, rest.first()),
        ("gap" | "angle", [a, b]) => return between(name, a, b),
        ("has", [Value::Text(all), Value::Text(part)]) => {
            return Ok(Value::Flag(all.contains(part.as_str())));
        }
        ("has", [Value::List(items), wanted]) => {
            return Ok(Value::Flag(items.iter().any(|item| item == wanted)));
        }
        ("swap", [Value::Text(all), Value::Text(old), Value::Text(new)]) if !old.is_empty() => {
            return Ok(Value::Text(all.replace(old.as_str(), new)));
        }
        ("has" | "swap", _) => {
            return Err(Wrong::new(
                format!("`{name}` works on texts"),
                format!("write {}", known.form),
            ));
        }
        ("count", [Value::List(items)]) => {
            let count = items.iter().fold(0.0, |count, _| count + 1.0);
            return Ok(Value::Number(Quantity::plain(count)));
        }
        ("sum" | "min" | "max", [Value::List(items)]) if !items.is_empty() => {
            return fold(name, items);
        }
        _ => {}
    }
    fold(name, args)
}

fn three(value: &Value, dims: Dims) -> Option<[f64; 3]> {
    let Value::List(items) = value else {
        return None;
    };
    let [x, y, z] = items.as_slice() else {
        return None;
    };
    let base = |value: &Value| {
        let number = value.number()?;
        (number.dims == dims || number.base.abs() < 1e-12).then_some(number.base)
    };
    Some([base(x)?, base(y)?, base(z)?])
}

fn seat(name: &str, place: &Value, along: Option<&Value>) -> Result<Value, Wrong> {
    let wrong = || {
        Wrong::new(
            format!("`{name}` needs a place such as body.end, and works only in a `check`"),
            "write check gap(point(a.body.end), point(b.body.start)) < 0.1 mm",
        )
    };
    let found = place.field(name).ok_or_else(wrong)?;
    let Some(along) = along else {
        return Ok(found.clone());
    };
    let length = Quantity::length(1.0).dims;
    let along = along.number().filter(|along| along.dims == length);
    let way = place.field("axis").and_then(|axis| three(axis, [0; 5]));
    let (Some(at), Some(way), Some(along)) = (three(found, length), way, along) else {
        return Err(wrong());
    };
    let moved = at.iter().zip(way);
    let moved =
        moved.map(|(at, way)| Value::Number(Quantity::length(way.mul_add(along.base, *at))));
    Ok(Value::List(moved.collect()))
}

fn between(name: &str, a: &Value, b: &Value) -> Result<Value, Wrong> {
    let (dims, what) = if name == "gap" {
        (
            Quantity::length(1.0).dims,
            "points, as point(body.end) gives",
        )
    } else {
        ([0; 5], "axes, as axis(body.end) gives")
    };
    let (Some([a, b, c]), Some([x, y, z])) = (three(a, dims), three(b, dims)) else {
        return Err(Wrong::new(
            format!("`{name}` needs two {what}"),
            "each is a list of three values",
        ));
    };
    if name == "gap" {
        let far = (a - x).hypot(b - y).hypot(c - z);
        return Ok(Value::Number(Quantity::length(far)));
    }
    let dot = a.mul_add(x, b.mul_add(y, c * z));
    let across = [
        b.mul_add(z, -(c * y)),
        c.mul_add(x, -(a * z)),
        a.mul_add(y, -(b * x)),
    ];
    let size = across.iter().fold(0.0_f64, |sum, part| sum.hypot(*part));
    Ok(Value::Number(Quantity {
        base: size.atan2(dot),
        dims: ANGLE,
        unit: Some("deg".to_owned()),
        fit: None,
        worked: true,
    }))
}

fn fold(name: &str, args: &[Value]) -> Result<Value, Wrong> {
    let values = numbers(name, args)?;
    let Some(first) = values
        .iter()
        .copied()
        .find(|v| !crate::value::is_poly_zero(v))
        .or_else(|| values.first().copied())
    else {
        return Ok(Value::Number(Quantity::plain(0.0)));
    };
    let like = |base: f64| Quantity {
        base,
        fit: None,
        worked: !values
            .iter()
            .any(|value| !value.worked && value.base.to_bits() == base.to_bits()),
        ..first.clone()
    };
    let angled = |base: f64| Quantity {
        base,
        dims: ANGLE,
        unit: Some("deg".to_owned()),
        fit: None,
        worked: true,
    };
    let plain = || {
        if first.dims == [0; 5] {
            return Ok(());
        }
        Err(Wrong::new(
            format!("`{name}` needs a plain number"),
            "divide by a value of the same unit, such as a / b",
        ))
    };
    let result = match name {
        "min" | "max" | "sum" => {
            same(name, &values)?;
            let bases = values.iter().map(|value| value.base);
            like(match name {
                "min" => bases.fold(f64::INFINITY, f64::min),
                "max" => bases.fold(f64::NEG_INFINITY, f64::max),
                _ => bases.sum(),
            })
        }
        "abs" => like(first.base.abs()),
        "sqrt" => {
            let mut dims = first.dims;
            if first.base < 0.0 || dims.iter().any(|dim| dim % 2 != 0) {
                return Err(Wrong::new(
                    "this has no square root",
                    "check its sign and unit",
                ));
            }
            for dim in &mut dims {
                *dim /= 2;
            }
            Quantity {
                base: first.base.sqrt(),
                dims,
                unit: None,
                fit: None,
                worked: true,
            }
        }
        "sin" | "cos" | "tan" => {
            let angle = turned(name, first)?;
            Quantity::plain(match name {
                "sin" => angle.sin(),
                "cos" => angle.cos(),
                _ => angle.tan(),
            })
        }
        "asin" | "acos" | "atan" => {
            plain()?;
            let angle = match name {
                "asin" => first.base.asin(),
                "acos" => first.base.acos(),
                _ => first.base.atan(),
            };
            if angle.is_nan() {
                return Err(Wrong::new(
                    format!("`{name}` needs a value from -1 to 1"),
                    "",
                ));
            }
            angled(angle)
        }
        "round" | "floor" | "ceil" => {
            same(name, &values)?;
            let step = values.last().map_or(1.0, |step| step.base);
            if step <= 0.0 {
                return Err(Wrong::new("the step must be more than zero", ""));
            }
            let steps = first.base / step;
            let whole = match name {
                "round" => steps.round(),
                "floor" => (steps + 1e-9).floor(),
                _ => (steps - 1e-9).ceil(),
            };
            like(whole * step)
        }
        _ => {
            return Err(Wrong::new(
                format!("`{name}` cannot use these values"),
                "run `arc search function` to see how to write it",
            ));
        }
    };
    Ok(Value::Number(result))
}
