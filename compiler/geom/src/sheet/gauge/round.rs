mod read;

use super::super::{Item, Lettering};
use super::flat::{At, half_turn, near, wide};
use super::{Ask, Gauge, LED, Move, RADIUS, Redrawn, Refusal, Sweep};
use read::{Axis, Hold, Part, Pin, Read, Words};

fn sided(value: f64) -> f64 {
    if value < 0.0 { -1.0 } else { 1.0 }
}

fn leaned(words: &Words, was: &Axis, axis: &Axis) -> (f64, f64) {
    let off = was.split(words.mid).1;
    if !words.aligned {
        return (words.turn, off);
    }
    let flat = half_turn(axis.way.degrees());
    let over = (words.turn - half_turn(was.way.degrees())).rem_euclid(360.0);
    let turn = if near(over, 180.0, 1.0) {
        flat + 180.0
    } else {
        flat
    };
    let up = |own: &Axis, turn: f64| sided(own.way.left().dot(At::turned(turn).left()));
    (turn, off * up(was, words.turn) * up(axis, turn))
}

fn blurred(words: &Words, was: &Axis, axis: &Axis) -> bool {
    words.aligned && was.way.y.abs() < 1e-6 && axis.way.y.abs() > 1e-6
}

fn turned(kind: u8, was: &Axis, way: At) -> Gauge {
    let reach = way
        * (if kind == RADIUS {
            was.long
        } else {
            was.long / 2.0
        });
    let (a, b) = if kind == RADIUS {
        (was.centre, was.centre + reach)
    } else {
        (was.centre - reach, was.centre + reach)
    };
    Gauge {
        points: [a.pair(), b.pair()].concat(),
        ..Gauge::default()
    }
}

fn through(was: &Axis, old: At, at: At, off: f64) -> Result<At, Refusal> {
    let by = at - was.centre;
    let far = off.mul_add(-off, by.dot(by));
    if far <= 1e-12 {
        return Err(Refusal::Short);
    }
    let along = far.sqrt() * sided((old - was.centre).dot(was.way));
    let way = by * along + At::new(by.y, -by.x) * off;
    Ok(way * (1.0 / way.long()))
}

fn mirror(read: &Read, words: &Words, shift: At) -> f64 {
    let side = |mid: At| sided((read.axis.centre - mid).dot(At::turned(words.turn)));
    if read.knee.is_some() {
        side(words.mid) * side(words.mid + shift)
    } else {
        1.0
    }
}

fn kneed(words: &Words, knee: At, mid: At, side: f64) -> At {
    let (along, up) = words.split(knee);
    let way = At::turned(words.turn);
    mid + way * (along * side) + way.left() * up
}

fn shift_of(text: Option<&Lettering>, ask: &Ask) -> Option<At> {
    Some(At::of(ask.words?) - At::of(text?.at))
}

fn lettering(items: &[Item]) -> Option<&Lettering> {
    items.iter().find_map(|item| match &item.mark {
        super::super::Mark::Text(own) if !own.text.trim().is_empty() => Some(own),
        _ => None,
    })
}

pub(super) fn asked(old: &Gauge, kind: u8, ask: &Ask, items: &[Item]) -> Result<Gauge, Refusal> {
    let was = Axis::of(old, kind)?;
    if ask.line.is_some() {
        return Err(Refusal::Kind);
    }
    let mut new = old.clone();
    new.points = [
        ask.from.unwrap_or_else(|| was.a.pair()),
        ask.to.unwrap_or_else(|| was.b.pair()),
    ]
    .concat();
    Axis::of(&new, kind)?;
    let Some(shift) = shift_of(lettering(items), ask) else {
        return Ok(new);
    };
    let read = Read::of(kind, old, items)?;
    let words = read.words.ok_or(Refusal::Value)?;
    let bound = read.parts.iter().any(|part| {
        matches!(part, Part::Line(ends)
            if ends.iter().any(|own| matches!(own, Hold::Words { .. } | Hold::Gap { .. })))
    });
    match old.moves {
        0 => {}
        LED if bound => return Ok(new),
        LED => return Err(Refusal::Leader),
        _ if bound => return Err(Refusal::Parts),
        _ => return Ok(new),
    }
    let way = match read.pin {
        Pin::Free => return Ok(new),
        Pin::Knee(knee) => {
            let side = mirror(&read, &words, shift);
            let to = kneed(&words, knee, words.mid + shift, side);
            through(&was, knee, to, 0.0)?
        }
        Pin::Own => {
            let to = words.mid + shift;
            let ring = |at: At| (at - was.centre).long() <= (was.b - was.centre).long();
            if !bound && ring(words.mid) && !ring(to) {
                return Err(Refusal::Parts);
            }
            let off = was.split(words.mid).1;
            let first = through(&was, words.mid, to, off)?;
            let (_, now) = leaned(&words, &was, &Axis::of(&turned(kind, &was, first), kind)?);
            through(&was, words.mid, to, now)?
        }
    };
    new.points = turned(kind, &was, way).points;
    Ok(new)
}

fn slid(was: &Axis, axis: &Axis, along: f64) -> f64 {
    if along > was.long {
        along - was.long + axis.long
    } else if along < 0.0 {
        along
    } else {
        along / was.long * axis.long
    }
}

fn faced(read: &Read, axis: &Axis, words: &Words, knee: At, to: At) -> f64 {
    let way = At::turned(words.turn);
    let was = (knee - read.axis.centre).dot(way);
    let now = (to - axis.centre).dot(way);
    if now.abs() <= read.slack {
        1.0
    } else {
        sided(was) * sided(now)
    }
}

struct Laid {
    mid: At,
    turn: f64,
    grown: f64,
    side: f64,
}

impl Laid {
    fn of(
        read: &Read,
        axis: &Axis,
        words: &Words,
        grown: f64,
        (shift, sweep): (Option<At>, Option<&Sweep>),
    ) -> Self {
        let was = &read.axis;
        let (mut turn, mut side) = (words.turn, 1.0);
        let grow = |knee: At| {
            let along = words.split(knee).0;
            if along.abs() <= read.slack {
                0.0
            } else {
                along.signum() * grown / 2.0
            }
        };
        let push = |knee: At| At::turned(words.turn) * -grow(knee);
        let mid = if let Some(shift) = shift {
            side = mirror(read, words, shift);
            if matches!(read.pin, Pin::Own) {
                turn = leaned(words, was, axis).0;
            }
            words.mid + shift
        } else {
            match read.pin {
                Pin::Knee(knee) if sweep.is_some() => {
                    let to = axis.at(slid(was, axis, was.split(knee).0), 0.0);
                    side = faced(read, axis, words, knee, to);
                    let (along, up) = words.split(knee);
                    let way = At::turned(words.turn);
                    to + way * (-along * side) + way.left() * -up
                }
                Pin::Knee(knee) => {
                    let to = axis.at(slid(was, axis, was.split(knee).0), 0.0);
                    words.mid + (to - knee) + push(knee)
                }
                Pin::Own => {
                    let (now, off) = leaned(words, was, axis);
                    turn = now;
                    axis.at(slid(was, axis, was.split(words.mid).0), off)
                }
                Pin::Free => {
                    let mid = words.mid + read.knee.map_or(At::new(0.0, 0.0), push);
                    sweep.map_or(mid, |own| At::of(own.at(mid.pair())))
                }
            }
        };
        Self {
            mid,
            turn,
            grown,
            side,
        }
    }
}

fn placed(hold: &Hold, axis: &Axis, laid: Option<&Laid>) -> At {
    let still = Laid {
        mid: axis.centre,
        turn: 0.0,
        grown: 0.0,
        side: 1.0,
    };
    let laid = laid.unwrap_or(&still);
    match *hold {
        Hold::Tip { side, along, off } => axis.tip(side) + axis.way * along + axis.way.left() * off,
        Hold::Centre(by) => axis.centre + by,
        Hold::Words { along, up, grow } => {
            let along = grow.mul_add(laid.grown / 2.0, along);
            let way = At::turned(laid.turn);
            laid.mid + way * (along * laid.side) + way.left() * up
        }
        Hold::Gap { by, grow } => {
            let along = axis.split(laid.mid).0 + by;
            axis.at(grow.mul_add(laid.grown / 2.0, along), 0.0)
        }
    }
}

pub(super) fn redraw(
    kind: u8,
    (old, new): (&Gauge, &Gauge),
    items: &[Item],
    ask: &Ask,
    said: Option<&Lettering>,
) -> Result<Redrawn, Refusal> {
    let read = Read::of(kind, old, items)?;
    let axis = Axis::of(new, kind)?;
    let shift = shift_of(lettering(items), ask);
    let laid = read
        .words
        .as_ref()
        .map(|own| {
            let held = matches!(read.pin, Pin::Own);
            if ask.sweep.is_none() && held && blurred(own, &read.axis, &axis) {
                return Err(Refusal::Parts);
            }
            let grown = said.map_or(0.0, |said| wide(said) - own.wide);
            Ok(Laid::of(
                &read,
                &axis,
                own,
                grown,
                (shift, ask.sweep.as_ref()),
            ))
        })
        .transpose()?;
    let turn = axis.way.degrees() - read.axis.way.degrees();
    let body = |from: At, to: At, turn: f64| Move::Body {
        from: from.pair(),
        to: to.pair(),
        turn,
    };
    let moves = read.parts.iter().map(|part| match part {
        Part::Line([p, q]) => {
            let (p, q) = (
                placed(p, &axis, laid.as_ref()),
                placed(q, &axis, laid.as_ref()),
            );
            Move::Line([p.x, p.y, q.x, q.y])
        }
        Part::Head(side) => body(read.axis.tip(*side), axis.tip(*side), turn),
        Part::Spot(at, hold) => body(*at, placed(hold, &axis, laid.as_ref()), 0.0),
        Part::Words => read
            .words
            .as_ref()
            .zip(laid.as_ref())
            .map_or(Move::Still, |(own, laid)| {
                body(own.mid, laid.mid, laid.turn - own.turn)
            }),
    });
    Ok(Redrawn {
        moves: moves.collect(),
        more: Vec::new(),
        like: None,
    })
}
