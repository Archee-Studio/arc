use arc_solid::{Point, Pose, V3};

use super::Raw;
use super::bevel::Bevel;
use super::build::{Ease, Sizes, eased, flat, pushed, rounded_tagged};
use crate::place::{WAYS, Way};
use crate::value::{Value, Wrong};

const FORM: &str = "name the two sides that meet there, such as \"front left\"";

fn named(value: &Value) -> Result<[Way; 2], Wrong> {
    let text = value.text().unwrap_or("");
    let ways: Option<Vec<Way>> = text.split_whitespace().map(Way::named).collect();
    match ways.as_deref() {
        Some([one, two]) if one.axis() != two.axis() => Ok([*one, *two]),
        _ => Err(Wrong::new(
            format!("\"{text}\" is not an edge of a block"),
            FORM,
        )),
    }
}

pub(super) fn cornered(sizes: &Sizes<'_>) -> Result<Vec<Raw>, Wrong> {
    let size = |name: &str| sizes.length(name).unwrap_or(0.0);
    let ease = eased(sizes)?;
    if matches!(ease, Ease::Round(radius) if radius <= 0.0) {
        return Err(Wrong::new(
            "`corners` names edges, but no radius or chamfer is given",
            "add round = 10 mm or chamfer = 10 mm",
        ));
    }
    let mut expanded = Vec::new();
    for item in sizes.list("corners") {
        if let Some(shorthand) = item
            .text()
            .and_then(crate::infer::ports::expand_corner_shorthand)
        {
            for name in shorthand {
                expanded.push(named(&Value::Text((*name).to_owned()))?);
            }
        } else {
            expanded.push(named(item)?);
        }
    }
    let names = expanded;
    let along = |pair: &[Way; 2]| 3 - pair.iter().map(|way| way.axis()).sum::<usize>();
    let Some(axis) = names.first().map(along) else {
        return Err(Wrong::new("`corners` is empty", FORM));
    };
    if names.iter().any(|pair| along(pair) != axis) {
        return Err(Wrong::new(
            "these corners run in different directions",
            "shape edges of one direction in one block, and the others in a second block",
        ));
    }
    let shaped = ["start_round", "end_round"]
        .iter()
        .any(|name| size(name) > 0.0)
        || sizes.bevel("start_chamfer")? != Bevel::NONE
        || sizes.bevel("end_chamfer")? != Bevel::NONE;
    if axis != 0 && shaped {
        return Err(Wrong::new(
            "a block cannot have these `corners` and a shaped start or end together",
            "leave the start and end as they are",
        ));
    }
    let (long, wide, high) = (size("length"), size("width"), size("height"));
    let (low, top) = (
        V3::new(0.0, -wide / 2.0, -high / 2.0),
        V3::new(long, wide / 2.0, high / 2.0),
    );
    let seen = WAYS
        .into_iter()
        .find(|way| way.axis() == axis && way.high());
    let turn = seen.unwrap_or(Way::Right).pose();
    let (a, b) = (turn.undo(low), turn.undo(top));
    let corners: [Point; 4] = [
        (a.y.min(b.y), a.z.min(b.z)),
        (a.y.max(b.y), a.z.min(b.z)),
        (a.y.max(b.y), a.z.max(b.z)),
        (a.y.min(b.y), a.z.max(b.z)),
    ];
    let middle = (f64::midpoint(a.y, b.y), f64::midpoint(a.z, b.z));
    let points = corners.map(|(y, z)| {
        let spot = turn.apply(V3::new(a.x, y, z)) - low.mix(top, 0.5);
        let here = |pair: &[Way; 2]| pair.iter().all(|way| way.out().dot(spot) > 0.0);
        let own = names.iter().find(|pair| here(pair));
        let own = own.map_or(Ease::Round(0.0), |[first, _]| match ease {
            Ease::Cut(cut) => {
                let side = turn.unturn(first.out());
                let level = side.y.abs() > 0.5;
                let rising = (y > middle.0) == (z > middle.1);
                Ease::Cut(if level == rising { cut } else { cut.turned() })
            }
            round => round,
        });
        (flat(y, z), own)
    });
    let raws = pushed(sizes, rounded_tagged(&points)?, (b.x - a.x).abs())?;
    let seat = turn.then(&Pose::shift(V3::X * a.x.min(b.x)));
    Ok(raws
        .into_iter()
        .map(|raw| Raw {
            pose: seat.then(&raw.pose),
            ..raw
        })
        .collect())
}
