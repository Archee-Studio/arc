use arc_cad::{Ink, P2, Path2};

use super::call::{Told, all, meant, sign};
use super::look::{Axis, CLOSE, Look, Round, same, shared};
use super::value::{Sort, Value};
use super::{Finding, Sure};
use crate::page::short;
use crate::ring::area;

fn number(count: usize) -> String {
    if count == 1 {
        "1 is".to_owned()
    } else {
        format!("{count} are")
    }
}

const fn solid(ink: Ink) -> bool {
    matches!(ink, Ink::Outline | Ink::Hidden)
}

fn centres<'l>(rounds: impl Iterator<Item = &'l Round>) -> Vec<&'l Round> {
    let mut out: Vec<&Round> = Vec::new();
    for round in rounds {
        if !out.iter().any(|own| own.at.to(round.at) < CLOSE) {
            out.push(round);
        }
    }
    out
}

fn runs(look: &Look<'_>, axis: Axis, level: f64) -> Vec<(f64, f64)> {
    let mut found: Vec<(f64, f64)> = look
        .walls(axis)
        .into_iter()
        .filter(|wall| solid(wall.ink) && same(wall.at, level))
        .map(|wall| (wall.low, wall.high))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for run in found {
        match out.last_mut() {
            Some(last) if run.0 <= last.1 + CLOSE => last.1 = last.1.max(run.1),
            _ => out.push(run),
        }
    }
    out
}

fn tips(look: &Look<'_>, round: &Round) -> Vec<P2> {
    look.lines
        .iter()
        .filter_map(|(ink, path)| match path {
            Path2::Arc { center, radius, .. }
                if solid(*ink) && center.to(round.at) < CLOSE && same(*radius, round.r) =>
            {
                Some([path.at(0.0), path.at(1.0)])
            }
            _ => None,
        })
        .flatten()
        .collect()
}

fn even(look: &Look<'_>, axis: Axis) -> bool {
    let lines = look.lines.iter().filter(|(ink, _)| *ink == Ink::Outline);
    let levels: Vec<f64> = lines
        .filter_map(|(_, path)| area(path))
        .flat_map(|own| [axis.of(own.low), axis.of(own.high)])
        .collect();
    let wide = look.span(axis);
    levels.iter().all(|own| {
        let twin = wide - own;
        levels.iter().any(|other| (other - twin).abs() < CLOSE)
    })
}

fn deep(looks: &[Look<'_>], look: &Look<'_>, round: &Round, sort: Sort) -> usize {
    let ends = tips(look, round);
    let mut most = 1;
    for own in looks {
        for axis in Axis::BOTH {
            let Some(by) = shared(own, look, axis) else {
                continue;
            };
            let at = axis.of(round.at) + by;
            let found = if sort == Sort::Radius {
                let edge = ends
                    .iter()
                    .map(|end| runs(own, axis, axis.of(*end) + by).len());
                let twin = 1 + usize::from(even(own, axis.other()));
                edge.max().unwrap_or(1).max(twin)
            } else {
                let high = runs(own, axis, at + round.r);
                let pair = |run: &&(f64, f64)| {
                    high.iter()
                        .any(|own| same(own.0, run.0) && same(own.1, run.1))
                };
                runs(own, axis, at - round.r).iter().filter(pair).count()
            };
            most = most.max(found);
        }
    }
    most
}

fn cores(look: &Look<'_>, shown: &[&Round], most: f64) -> usize {
    let met = |own: &Round| shown.iter().any(|one| one.at.to(own.at) < CLOSE);
    let core = |own: &Round| {
        look.holes()
            .any(|one| met(one) && one.r < most && same(one.r, own.r))
    };
    let hidden = look.holes().filter(|own| own.ink == Ink::Hidden);
    centres(hidden.filter(|own| !met(own) && core(own))).len()
}

fn held(looks: &[Look<'_>], look: &Look<'_>, round: &Round, sort: Sort) -> usize {
    let like = |own: &&Round| solid(own.ink) && same(own.r, round.r);
    let radius = sort == Sort::Radius;
    let mut out = 0;
    for own in looks {
        let here = std::ptr::eq(own, look);
        if !here && !radius {
            continue;
        }
        let edges = own.rounds.iter().filter(like);
        let edges = edges.filter(|one| !radius || !one.whole || own.edged(one));
        let found = centres(edges);
        out += found
            .iter()
            .map(|one| deep(looks, own, one, sort))
            .sum::<usize>();
    }
    out
}

fn best<'l>(value: &Value, rounds: &[&'l Round]) -> Option<&'l Round> {
    let off = |round: &Round| match value.sort {
        Sort::Thread => f64::from(u8::from(!solid(round.ink))),
        Sort::Radius => (round.r - value.size).abs(),
        _ => 2.0_f64.mul_add(round.r, -value.size).abs(),
    };
    let own = rounds.iter().copied().filter(|round| meant(value, round));
    own.min_by(|a, b| off(a).total_cmp(&off(b)))
}

pub(super) fn check(looks: &[Look<'_>], look: &Look<'_>, out: &mut Vec<Finding>) {
    let all = all(look);
    let mut done: Vec<(Sort, f64)> = Vec::new();
    let drill = |told: &Told<'_>| {
        told.value.sort == Sort::Round
            && all.iter().any(|own| {
                own.value.sort == Sort::Thread && own.text == told.text && own.at == told.at
            })
    };
    for told in all.iter().filter(|told| !drill(told)) {
        let value = told.value;
        let mut far = look.rounds.iter().filter(|own| {
            told.rounds.is_empty() && told.count.is_some() && own.ink == Ink::Outline
        });
        let Some(round) =
            best(&value, &told.rounds).or_else(|| far.find(|round| meant(&value, round)))
        else {
            continue;
        };
        if done
            .iter()
            .any(|own| own.0 == value.sort && same(own.1, round.r))
        {
            continue;
        }
        done.push((value.sort, round.r));
        let mine = all.iter().filter(|own| {
            own.value.sort == value.sort
                && (own.rounds.is_empty() && meant(&own.value, round)
                    || best(&own.value, &own.rounds).is_some_and(|one| same(one.r, round.r)))
        });
        let said: usize = mine.clone().map(|own| own.count.unwrap_or(1)).sum();
        let stated = mine.clone().any(|own| own.count.is_some());
        let radius = value.sort == Sort::Radius;
        let other = |own: &Round| {
            all.iter().any(|told| {
                told.value.sort != value.sort
                    && told
                        .rounds
                        .iter()
                        .any(|one| one.at.to(own.at) < CLOSE && meant(&told.value, own))
            })
        };
        let drawn = look.rounds.iter().filter(|own| match value.sort {
            Sort::Radius => {
                own.ink == round.ink && same(own.r, round.r) && own.whole == round.whole
            }
            Sort::Thread => {
                own.ink != Ink::Center
                    && told
                        .rounds
                        .iter()
                        .any(|one| one.ink == own.ink && same(one.r, own.r) && meant(&value, one))
            }
            _ => {
                own.ink == round.ink
                    && same(own.r, round.r)
                    && (own.most() || !round.most())
                    && !other(own)
            }
        });
        let shown = centres(drawn);
        let drawn = shown.len();
        let behind = if value.sort == Sort::Thread {
            cores(look, &shown, value.size / 2.0)
        } else {
            0
        };
        let blent = look
            .holes()
            .filter(|_| radius && !round.whole)
            .filter(|own| same(own.r, round.r) && look.edged(own))
            .count();
        let known = drawn <= said && said <= drawn + blent;
        let fits = known
            || said > drawn && {
                let most = held(looks, look, round, value.sort);
                said == most || said == drawn + behind || radius && said < most
            };
        let turned = look
            .sizes
            .iter()
            .any(|size| size.axis().is_some() && size.said.of(Sort::Round).next().is_some());
        let more = radius && drawn > said;
        let edged = radius && (look.cut() || round.ink == Ink::Hidden);
        let sure = if more || edged {
            Sure::Likely
        } else {
            Sure::Measured
        };
        if !stated || drawn == 0 || fits || (more && (turned || look.cut())) {
            continue;
        }
        let texts: Vec<String> = mine.map(|own| format!("\"{}\"", own.text.trim())).collect();
        let say = format!(
            "{} says {said}, but {} drawn with {}{}",
            texts.join(" and "),
            number(drawn),
            sign(value.sort),
            short(value.size)
        );
        let fix = format!("write {drawn}x, or draw {said}");
        out.push(Finding::new("count", sure, look, told.at, say, fix));
    }
}
