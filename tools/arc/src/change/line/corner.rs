use acadrust::{CadDocument, Handle};
use arc_design::Value;

use super::bend::{Bend, Leg, capped};
use super::curve::{Curve, Spot, crossings};
use super::edge::{Other, asked, fresh, keep, named, others, source};
use super::path::Path;
use super::shape::{drawn, editable, single};
use crate::change::act::{only, taken};
use crate::change::facts::kind;
use crate::change::find::Target;
use crate::change::give::Given;
use crate::change::want::{Done, flag, long, size, turn};

fn bend(given: &Given) -> Done<Bend> {
    let chamfer = taken(given, "chamfer");
    match (taken(given, "round"), chamfer) {
        (Some(value), None) => {
            let r = long("round", value)?;
            if r < 0.0 {
                return Err("`round` is 0 for a sharp corner, or more".to_owned());
            }
            Ok(Bend::Round(r))
        }
        (None, Some(Value::List(items))) => {
            let [first, second] = items.as_slice() else {
                return Err(
                    "`chamfer` is 2 mm, [3 mm, 15 deg] or [3 mm, 1 mm]: along the first, then its angle or along the second"
                        .to_owned(),
                );
            };
            let along = size("chamfer", first)?;
            if let Ok(other) = size("chamfer", second) {
                return Ok(Bend::Cut(along, other));
            }
            let angle = turn("chamfer", second)?;
            let fits = (0.001..std::f64::consts::FRAC_PI_2 * 1.99).contains(&angle);
            fits.then_some(Bend::Slant(along, angle))
                .ok_or_else(|| "the angle of a `chamfer` is between 0 and 180 deg".to_owned())
        }
        (None, Some(value)) => {
            let own = size("chamfer", value)?;
            Ok(Bend::Cut(own, own))
        }
        _ => Err("`corner` needs `round` or `chamfer`".to_owned()),
    }
}

struct Meet {
    a: (usize, f64),
    b: (usize, f64),
    cost: f64,
}

fn tips(path: &Path) -> Vec<usize> {
    let last = path.parts.len().saturating_sub(1);
    if last == 0 { vec![0] } else { vec![0, last] }
}

fn meets(a: &Path, b: &Path, at: Option<Spot>) -> Option<Meet> {
    let mut out = Vec::new();
    let off = |u: f64, curve: &Curve| {
        let end = u.abs().min((u - 1.0).abs()) * curve.long();
        let share = if (0.0..=1.0).contains(&u) { 0.5 } else { 1.0 };
        if curve.full() { 0.0 } else { end * share }
    };
    for p in tips(a) {
        for q in tips(b) {
            let (Some(one), Some(two)) = (a.parts.get(p), b.parts.get(q)) else {
                continue;
            };
            for (u, v) in crossings(&one.curve, &two.curve) {
                let spot = one.curve.at(u);
                let cost = at.map_or_else(
                    || off(u, &one.curve) + off(v, &two.curve),
                    |at| spot.far(at),
                );
                out.push(Meet {
                    a: (p, u),
                    b: (q, v),
                    cost,
                });
            }
        }
    }
    out.into_iter().min_by(|a, b| a.cost.total_cmp(&b.cost))
}

fn leg(path: &Path, (part, u): (usize, f64), stay: Option<Spot>) -> Done<Leg> {
    let last = path.parts.len().saturating_sub(1);
    let curve = path.parts.get(part).ok_or("it has no edge")?.curve;
    let slack = 1e-6 / curve.long().max(1e-6);
    let ask = "both go on past the crossing; say which quarter stays with `keep`, a place between the two sides that stay";
    let high = if part == 0 && last > 0 {
        true
    } else if part == last && last > 0 {
        false
    } else if u <= slack && !curve.full() {
        true
    } else if u >= 1.0 - slack && !curve.full() {
        false
    } else {
        let stay = stay.ok_or(ask)?;
        let feet = curve.shares(curve.foot(stay)).into_iter();
        let foot = feet.min_by(|a, b| (a - u).abs().total_cmp(&(b - u).abs()));
        foot.ok_or(ask)? > u
    };
    let to = match curve.lap() {
        Some(lap) if curve.full() => u + if high { lap } else { -lap } / 2.0,
        _ if high => 1.0,
        _ => 0.0,
    };
    Ok(Leg { curve, from: u, to })
}

fn trimmed(path: &Path, part: usize, leg: &Leg, u: f64) -> Path {
    let mut out = path.clone();
    if let Some(own) = out.parts.get_mut(part).filter(|own| !own.curve.full()) {
        *own = if leg.to > leg.from {
            own.cut(u, 1.0)
        } else {
            own.cut(0.0, u)
        };
    }
    out
}

fn half(a: &Path, b: &Path, at: Option<Spot>) -> Done<(Path, Path, Curve)> {
    let never = "they run side by side and never meet, so they share no corner";
    let ([one], [two]) = (a.parts.as_slice(), b.parts.as_slice()) else {
        return Err(never.to_owned());
    };
    let way = |curve: &Curve| curve.way(0.5);
    let even = matches!((one.curve, two.curve), (Curve::Line(..), Curve::Line(..)))
        && way(&one.curve).cross(way(&two.curve)).abs() < 1e-9;
    if !even {
        return Err("they never meet, even made longer, so they share no corner".to_owned());
    }
    let at = at.ok_or_else(|| {
        format!("{never}; a half circle can close them: say at which end with `at`")
    })?;
    let end = |curve: &Curve| {
        if curve.at(0.0).far(at) <= curve.at(1.0).far(at) {
            0.0
        } else {
            1.0
        }
    };
    let from = end(&one.curve);
    let (piece, foot) = capped(&one.curve, from, &two.curve)
        .ok_or("they lie on one line, so there is nothing to close")?;
    let near = end(&two.curve);
    let closed = if near > 0.5 {
        two.cut(0.0, foot)
    } else {
        two.cut(foot, 1.0)
    };
    let closed = Path {
        parts: vec![closed],
        closed: false,
    };
    Ok((a.clone(), closed, piece))
}

fn pair(
    doc: &mut CadDocument,
    target: &Target,
    second: &Other,
    (bend, given): (Bend, &Given),
) -> Done<Option<Handle>> {
    let (handle, entity, path) = source(doc, target, "corner")?;
    let like = doc.get_entity(second.handle).cloned();
    let like = like.ok_or("it was deleted before")?;
    let edge = editable(&like, "corner")?;
    let name = &second.name;
    let ring = |path: &Path| path.closed && path.parts.len() > 1;
    if ring(&path) || ring(&edge) {
        return Err(
            "a closed polyline has its own corners: leave out `with` and give `at`".to_owned(),
        );
    }
    let trim = taken(given, "trim").map_or(Ok(true), |own| flag("trim", own))?;
    let (at, stay) = (asked(given, "at")?, asked(given, "keep")?);
    let told = |why: String| format!("with {name}: {why}");
    let (first, other, piece) = if let Some(meet) = meets(&path, &edge, at.or(stay)) {
        let one = leg(&path, meet.a, stay).map_err(told)?;
        let two = leg(&edge, meet.b, stay).map_err(told)?;
        let joint = bend.join(&one, &two).map_err(told)?;
        (
            trimmed(&path, meet.a.0, &one, joint.a),
            trimmed(&edge, meet.b.0, &two, joint.b),
            joint.piece,
        )
    } else {
        if !matches!(bend, Bend::Round(_)) {
            return Err(told("they never meet, so they share no corner".to_owned()));
        }
        let (first, other, piece) = half(&path, &edge, at).map_err(told)?;
        (first, other, Some(piece))
    };
    if trim {
        for (handle, path, like) in [(handle, &first, &entity), (second.handle, &other, &like)] {
            if let Some(entity) = drawn(path, like) {
                keep(doc, handle, entity);
            }
        }
    }
    let piece = piece.map(|curve| single(&curve, &entity));
    piece.map(|own| fresh(doc, own)).transpose()
}

pub(in crate::change) fn partners(doc: &CadDocument, given: &Given) -> Vec<Handle> {
    let names = match taken(given, "with") {
        Some(Value::List(items)) => items.iter().filter_map(Value::text).collect(),
        Some(own) => own.text().into_iter().collect(),
        None => Vec::new(),
    };
    let names = names.into_iter();
    names.filter_map(|text| named(doc, text).ok()).collect()
}

pub(in crate::change) fn corner(
    doc: &mut CadDocument,
    target: &Target,
    given: &Given,
) -> Done<Vec<Handle>> {
    only(
        given,
        &["with", "at", "round", "chamfer", "keep", "trim"],
        "corner",
    )?;
    let bend = bend(given)?;
    let (handle, entity, path) = source(doc, target, "corner")?;
    if let Some(value) = taken(given, "with") {
        let found = others(doc, handle, "with", value)?;
        let each = found
            .iter()
            .map(|second| pair(doc, target, second, (bend, given)));
        let made = each.collect::<Done<Vec<_>>>()?;
        return Ok(made.into_iter().flatten().collect());
    }
    if path.parts.len() < 2 {
        let word = kind(&entity);
        return Err(format!(
            "one {word} has no corner; give `with`, the handle of the other side"
        ));
    }
    let bent = match asked(given, "at")? {
        Some(at) => path.corner(at, bend)?,
        None => path.corners(bend)?,
    };
    if let Some(entity) = drawn(&bent, &entity) {
        keep(doc, handle, entity);
    }
    Ok(Vec::new())
}
