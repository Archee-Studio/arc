mod read;

use super::super::{Item, Lettering, Mark};
use super::flat::{At, half_turn, near, wide};
use super::{Ask, Gauge, LED, Move, Redrawn, Refusal, Sweep};
use read::{Fan, Hold, Part, Read, Words, round};

pub(super) fn sweep(gauge: &Gauge, kind: u8) -> Option<f64> {
    Fan::of(gauge, kind).ok().map(|own| own.sweep)
}

fn lettering(items: &[Item]) -> Option<&Lettering> {
    items.iter().find_map(|item| match &item.mark {
        Mark::Text(own) if !own.text.trim().is_empty() => Some(own),
        _ => None,
    })
}

fn sided(value: f64) -> f64 {
    if value < 0.0 { -1.0 } else { 1.0 }
}

fn upward(turn: f64, at: At, apex: At) -> f64 {
    sided((at - apex).dot(At::turned(turn).left()))
}

fn gapped(read: &Read) -> bool {
    read.parts.iter().any(|part| {
        matches!(part, Part::Arc(ends) if ends.iter().any(|own| matches!(own, Hold::Words { .. })))
    })
}

fn inside(fan: &Fan, along: f64) -> bool {
    (0.0..=fan.sweep).contains(&along)
}

pub(super) fn asked(old: &Gauge, kind: u8, ask: &Ask, items: &[Item]) -> Result<Gauge, Refusal> {
    if ask.from.is_some() || (ask.to.is_some() != ask.index.is_some()) {
        return Err(Refusal::Kind);
    }
    let was = Fan::of(old, kind)?;
    let mut new = old.clone();
    if let Some((index, to)) = ask.index.zip(ask.to) {
        let spots = new.points.as_chunks_mut::<2>().0;
        *spots.get_mut(index).ok_or(Refusal::Kind)? = to;
    }
    if ask.line.is_some() {
        new.line = ask.line;
    }
    if let Some((words, text)) = ask.words.zip(lettering(items)) {
        let read = Read::of(kind, old, items)?;
        let own = read.words.ok_or(Refusal::Value)?;
        let to = own.mid + (At::of(words) - At::of(text.at));
        match old.moves {
            0 => {
                let reach = (to - was.apex).long() - own.off;
                if inside(&was, own.along) != inside(&was, was.along(to)) {
                    return Err(Refusal::Parts);
                }
                if reach <= own.tall / 10.0 {
                    return Err(Refusal::Short);
                }
                let line = At::of(old.line.ok_or(Refusal::Kind)?);
                let way = (line - was.apex) * (1.0 / was.reach);
                new.line = Some((was.apex + way * reach).pair());
            }
            LED => return Err(Refusal::Leader),
            _ if gapped(&read) => return Err(Refusal::Parts),
            _ => {}
        }
    }
    Fan::of(&new, kind)?;
    Ok(new)
}

const fn flipped(hold: &Hold) -> Hold {
    match *hold {
        Hold::Tip { side, by } => Hold::Tip {
            side: 1_usize.saturating_sub(side),
            by: -by,
        },
        Hold::Words { by, grow } => Hold::Words {
            by: -by,
            grow: -grow,
        },
    }
}

struct Laid {
    mid: At,
    turn: f64,
    along: f64,
    grown: f64,
}

impl Laid {
    fn of(
        read: &Read,
        fan: &Fan,
        own: &Words,
        (shift, sweep): (Option<At>, Option<&Sweep>),
        grown: f64,
    ) -> Result<Self, Refusal> {
        let was = &read.fan;
        let start = if sweep.is_some_and(|own| own.flips) {
            was.sweep - own.along
        } else {
            own.along
        };
        let resized = !near(was.sweep, fan.sweep, 1e-9);
        let along = if let Some(shift) = shift {
            fan.along(own.mid + shift)
        } else if inside(was, start) {
            if resized {
                start / was.sweep * fan.sweep
            } else {
                start
            }
        } else if start < 0.0 {
            fan.turned(was.long(start))
        } else {
            fan.sweep + fan.turned(was.long(start - was.sweep))
        };
        let (old, new) = (was.from + own.along, fan.from + along);
        let level = near(half_turn(own.turn), 0.0, 0.5);
        let turned = !near(round(new - old + 180.0), 180.0, 1e-6);
        if sweep.is_none() && own.aligned && level && turned {
            return Err(Refusal::Parts);
        }
        let turn = if own.aligned && turned {
            let flat = half_turn(new - 90.0);
            let over = round(own.turn - half_turn(old - 90.0));
            if near(over, 180.0, 1.0) {
                flat + 180.0
            } else {
                flat
            }
        } else {
            own.turn
        };
        let sign = if own.aligned {
            upward(own.turn, own.mid, was.apex) * upward(turn, fan.at(new, 1.0), fan.apex)
        } else {
            1.0
        };
        let mid = match shift {
            Some(shift) => own.mid + shift,
            None => fan.at(new, own.off.mul_add(sign, fan.reach)),
        };
        Ok(Self {
            mid,
            turn,
            along,
            grown,
        })
    }
}

fn placed(hold: &Hold, fan: &Fan, laid: Option<&Laid>) -> f64 {
    match *hold {
        Hold::Tip { side, by } => fan.tip(side) + fan.turned(by),
        Hold::Words { by, grow } => {
            let (along, grown) = laid.map_or((0.0, 0.0), |own| (own.along, own.grown));
            fan.from + along + fan.turned(grow.mul_add(grown / 2.0, by))
        }
    }
}

fn extended(fan: &Fan, side: usize, foot: f64, over: f64) -> Option<[At; 2]> {
    let own = (*fan.feet.get(side)?)?;
    let sign = (fan.reach - own).signum();
    let turn = fan.tip(side);
    let (start, end) = (foot.mul_add(sign, own), over.mul_add(sign, fan.reach));
    ((end - start) * sign > 0.0).then(|| [fan.at(turn, start), fan.at(turn, end)])
}

fn missing(read: &Read, fan: &Fan) -> Result<(Vec<[f64; 4]>, Option<usize>), Refusal> {
    let mut more = Vec::new();
    let model = read
        .parts
        .iter()
        .enumerate()
        .find_map(|(at, part)| match part {
            Part::Ext { foot, over, .. } => Some((at, *foot, *over)),
            _ => None,
        });
    for side in [0, 1_usize] {
        let held = read
            .parts
            .iter()
            .any(|part| matches!(part, Part::Ext { side: own, .. } if *own == side));
        let needed = |own: &Fan| own.feet.get(side).copied().flatten().is_some();
        if held || needed(&read.fan) || !needed(fan) {
            continue;
        }
        let (_, foot, over) = model.ok_or(Refusal::Parts)?;
        if let Some([p, q]) = extended(fan, side, foot, over) {
            more.push([p.x, p.y, q.x, q.y]);
        }
    }
    Ok((more, model.map(|own| own.0)))
}

pub(super) fn redraw(
    kind: u8,
    (old, new): (&Gauge, &Gauge),
    items: &[Item],
    ask: &Ask,
    said: Option<&Lettering>,
) -> Result<Redrawn, Refusal> {
    let read = Read::of(kind, old, items)?;
    let fan = Fan::of(new, kind)?;
    let shift = ask
        .words
        .zip(lettering(items))
        .map(|(to, text)| At::of(to) - At::of(text.at));
    let laid = read
        .words
        .as_ref()
        .map(|own| {
            let grown = said.map_or(0.0, |said| wide(said) - own.wide);
            Laid::of(&read, &fan, own, (shift, ask.sweep.as_ref()), grown)
        })
        .transpose()?;
    let body = |from: At, to: At, turn: f64| Move::Body {
        from: from.pair(),
        to: to.pair(),
        turn,
    };
    let spot = |gauge: &Gauge, index: usize| {
        let known = gauge.points.as_chunks::<2>().0;
        let held = known.get(index).copied().or(gauge.line);
        At::of(held.unwrap_or_default())
    };
    let flips = ask.sweep.is_some_and(|own| own.flips);
    let on = |side: usize| {
        if flips {
            1_usize.saturating_sub(side)
        } else {
            side
        }
    };
    let mut moves = Vec::with_capacity(read.parts.len());
    for (part, item) in read.parts.iter().zip(items) {
        moves.push(match part {
            Part::Arc([from, to]) => {
                let ends = if flips {
                    [flipped(to), flipped(from)]
                } else {
                    [*from, *to]
                };
                let [from, to] = ends.map(|own| placed(&own, &fan, laid.as_ref()));
                if to - from <= 1e-6 {
                    return Err(Refusal::Short);
                }
                Move::Bow {
                    centre: fan.apex.pair(),
                    radius: fan.reach,
                    angles: [round(from), round(to)],
                }
            }
            Part::Ext {
                side,
                foot,
                over,
                back,
            } => extended(&fan, on(*side), *foot, *over).map_or(Move::Gone, |[p, q]| {
                let [p, q] = if *back { [q, p] } else { [p, q] };
                Move::Line([p.x, p.y, q.x, q.y])
            }),
            Part::Head(side) => {
                let (was, now) = (read.fan.tip(*side), fan.tip(on(*side)));
                body(
                    read.fan.at(was, read.fan.reach),
                    fan.at(now, fan.reach),
                    if flips { now - was + 180.0 } else { now - was },
                )
            }
            Part::Spot(index) => body(spot(old, *index), spot(new, *index), 0.0),
            Part::Line => match (&ask.sweep, &item.mark) {
                (Some(sweep), Mark::Text(own)) => {
                    body(At::of(own.at), At::of(sweep.at(own.at)), 0.0)
                }
                _ => Move::Still,
            },
            Part::Words => read
                .words
                .as_ref()
                .zip(laid.as_ref())
                .map_or(Move::Still, |(own, laid)| {
                    body(own.mid, laid.mid, laid.turn - own.turn)
                }),
        });
    }
    let (more, like) = if flips {
        (Vec::new(), None)
    } else {
        missing(&read, &fan)?
    };
    Ok(Redrawn { moves, more, like })
}
