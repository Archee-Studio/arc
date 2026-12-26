use arc_cad::{Ink, P2};

use super::blend::blends;
use super::count;
use super::look::{Axis, CLOSE, Call, Look, Round, Size, same, shared};
use super::value::{Sort, Value};
use super::{Finding, Sure};
use crate::ink::Kind;
use crate::page::short;

const BLEND: f64 = 0.1;

pub(super) fn touched<'l>(look: &'l Look<'_>, tip: P2) -> Vec<&'l Round> {
    let reach = (0.006 * look.seen.wide().hypot(look.seen.high())).max(0.15);
    let own = look.rounds.iter();
    let own = own.filter(|round| {
        matches!(
            round.ink,
            Ink::Outline | Ink::Hidden | Ink::Thin | Ink::Center
        )
    });
    let near: Vec<&Round> = own
        .clone()
        .filter(|round| (round.at.to(tip) - round.r).abs() < reach || round.at.to(tip) < reach)
        .collect();
    let centres: Vec<P2> = near.iter().map(|round| round.at).collect();
    own.filter(|round| {
        centres
            .iter()
            .any(|at| at.to(round.at) < super::look::CLOSE)
    })
    .collect()
}

pub(super) fn meant(value: &Value, round: &Round) -> bool {
    match value.sort {
        Sort::Round => value.fits(2.0 * round.r),
        Sort::Radius => value.fits(round.r),
        Sort::Thread => {
            let d = 2.0 * round.r;
            d > 0.7 * value.size && d < 1.02 * value.size
        }
        Sort::Plain => false,
    }
}

pub(super) struct Told<'l> {
    pub(super) text: &'l str,
    pub(super) at: P2,
    pub(super) count: Option<usize>,
    pub(super) value: Value,
    pub(super) rounds: Vec<&'l Round>,
}

pub(super) fn all<'l>(look: &'l Look<'_>) -> Vec<Told<'l>> {
    let mut out = Vec::new();
    let mut add = |text: &'l str, at: P2, said: &'l super::value::Said, rounds: Vec<&'l Round>| {
        let shape = said.values.iter().filter(|own| own.sort != Sort::Plain);
        for value in shape {
            out.push(Told {
                text,
                at,
                count: said.count,
                value: *value,
                rounds: rounds.clone(),
            });
        }
    };
    for call in look.calls.iter().filter(|call| call.pointed) {
        add(&call.text, call.at, &call.said, touched(look, call.at));
    }
    for size in &look.sizes {
        if let (Kind::Radius | Kind::Diameter, Some(at)) = (size.kind, size.spots.last()) {
            add(&size.text, *at, &size.said, touched(look, *at));
        }
    }
    out
}

fn closest(value: &Value, rounds: &[&Round]) -> Option<f64> {
    let size = |round: &&Round| match value.sort {
        Sort::Radius => round.r,
        _ => 2.0 * round.r,
    };
    rounds
        .iter()
        .map(size)
        .min_by(|a, b| (a - value.size).abs().total_cmp(&(b - value.size).abs()))
}

pub(super) const fn sign(sort: Sort) -> &'static str {
    match sort {
        Sort::Radius => "R",
        Sort::Thread => "M",
        _ => "\u{2300}",
    }
}

fn sharp(looks: &[Look<'_>], look: &Look<'_>, value: &Value, rounds: &[&Round]) -> bool {
    value.sort == Sort::Round
        && looks.iter().any(|own| {
            Axis::BOTH.into_iter().any(|axis| {
                let Some(by) = shared(look, own, axis) else {
                    return false;
                };
                let wide = |at: P2, round: &Round| (axis.of(at) + by - axis.of(round.at)).abs();
                blends(own).iter().any(|blend| {
                    rounds.iter().any(|round| {
                        value.fits(2.0 * wide(blend.sharp, round))
                            && blend
                                .ends
                                .iter()
                                .any(|end| (wide(*end, round) - round.r).abs() < BLEND)
                    })
                })
            })
        })
}

fn sized(looks: &[Look<'_>], look: &Look<'_>, out: &mut Vec<Finding>) {
    let mut done: Vec<(&str, P2)> = Vec::new();
    for told in all(look) {
        if told.rounds.is_empty()
            || done
                .iter()
                .any(|own| own.0 == told.text && own.1 == told.at)
        {
            continue;
        }
        let family: Vec<Told<'_>> = all(look)
            .into_iter()
            .filter(|own| own.text == told.text && own.at == told.at)
            .collect();
        done.push((told.text, told.at));
        let fits = family
            .iter()
            .any(|own| told.rounds.iter().any(|round| meant(&own.value, round)))
            || family
                .iter()
                .any(|own| sharp(looks, look, &own.value, &told.rounds));
        if fits {
            continue;
        }
        let Some(real) = closest(&told.value, &told.rounds) else {
            continue;
        };
        let mark = sign(told.value.sort);
        let shape = if told.value.sort == Sort::Radius {
            "R"
        } else {
            "\u{2300}"
        };
        let say = format!(
            "\"{}\" points at a curve drawn {shape}{}",
            told.text.trim(),
            short(real)
        );
        let fix = format!(
            "write {shape}{}, or draw it {mark}{}",
            short(real),
            short(told.value.size)
        );
        out.push(Finding::new(
            "size",
            Sure::Measured,
            look,
            told.at,
            say,
            fix,
        ));
    }
}

fn astray(look: &Look<'_>, call: &Call) -> bool {
    let near = look
        .seen
        .things
        .iter()
        .filter(|thing| thing.solid())
        .map(|thing| thing.far(call.at))
        .fold(f64::INFINITY, f64::min);
    let size = look.seen.wide().hypot(look.seen.high());
    let inside = call.at.x > 0.0
        && call.at.y > 0.0
        && call.at.x < look.seen.wide()
        && call.at.y < look.seen.high();
    let round = call.said.of(Sort::Round).next().is_some() && !look.cut();
    near > 0.02 * size && (round || !inside)
}

pub(super) fn around<'l>(look: &'l Look<'_>, size: &Size) -> Option<&'l Round> {
    if size.kind != Kind::Diameter || size.spots.len() < 2 {
        return None;
    }
    let middle = size.middle();
    let mut own = look.holes().filter(|round| round.at.to(middle) < CLOSE);
    let first = own.next()?;
    let fits = |round: &Round| same(2.0 * round.r, size.real);
    (!fits(first) && !own.any(fits)).then_some(first)
}

fn left(look: &Look<'_>, out: &mut Vec<Finding>) {
    for size in &look.sizes {
        let Some(round) = around(look, size) else {
            continue;
        };
        let text = size.text.trim();
        let wide = short(2.0 * round.r);
        let say = format!("\"{text}\" ends off the circle around it, drawn \u{2300}{wide}");
        let fix = format!("write \u{2300}{wide} and put its ends on the circle, or draw {text}");
        out.push(Finding::new("size", Sure::Measured, look, round.at, say, fix).on(&size.name));
    }
}

fn nowhere(looks: &[Look<'_>], look: &Look<'_>, out: &mut Vec<Finding>) {
    for told in all(look) {
        let value = told.value;
        let off = look
            .sizes
            .iter()
            .any(|size| size.text == told.text && around(look, size).is_some());
        if off || value.sort != Sort::Round || !told.rounds.is_empty() {
            continue;
        }
        let drawn = looks.iter().any(|own| {
            own.rounds.iter().any(|round| meant(&value, round))
                || Axis::BOTH.into_iter().any(|axis| {
                    let levels = own.levels(axis);
                    levels
                        .iter()
                        .any(|a| levels.iter().any(|b| value.fits(b - a)))
                })
        });
        if !drawn {
            let text = told.text.trim();
            let say = format!("\"{text}\" fits nothing drawn in any view");
            let fix = format!("check {text} against the part, then correct the text or the lines");
            out.push(Finding::new("size", Sure::Likely, look, told.at, say, fix));
        }
    }
}

pub(super) fn agrees(look: &Look<'_>) -> bool {
    all(look)
        .iter()
        .any(|told| told.rounds.iter().any(|round| meant(&told.value, round)))
}

pub(super) fn check(looks: &[Look<'_>], out: &mut Vec<Finding>) {
    for look in looks {
        sized(looks, look, out);
        count::check(looks, look, out);
        left(look, out);
        nowhere(looks, look, out);
        for call in look.calls.iter().filter(|call| call.pointed) {
            let shape = call.said.values.iter().any(|own| own.sort != Sort::Plain);
            if shape && astray(look, call) {
                let say = format!(
                    "the arrow of \"{}\" ends on no line of the part",
                    call.text.trim()
                );
                let fix = "put the arrow on the feature it describes".to_owned();
                out.push(Finding::new(
                    "loose size",
                    Sure::Likely,
                    look,
                    call.at,
                    say,
                    fix,
                ));
            }
        }
    }
}
