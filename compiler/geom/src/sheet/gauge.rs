mod fan;
mod flat;
mod label;
mod round;
mod straight;

pub use label::{Form, plain_post, relabel, renumber, signed};

use super::{Item, Lettering, Mark};
use flat::{At, near};

pub const LINEAR: u8 = 0;
pub const ALIGNED: u8 = 1;
pub const ANGULAR: u8 = 2;
pub const CORNER: u8 = 5;
pub const DIAMETER: u8 = 3;
pub const RADIUS: u8 = 4;
pub const TOLERANCE: u8 = 7;
pub const LEADER: u8 = 10;

const LED: u8 = 1;
const HAIR: f64 = 1e-7;
const TINY: f64 = 1e-9;

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    feature = "snapshot",
    derive(rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)
)]
pub struct Gauge {
    pub points: Vec<f64>,
    pub line: Option<[f64; 2]>,
    pub turn: f64,
    pub text: String,
    pub label: Option<String>,
    pub form: Form,
    pub moves: u8,
    pub row: f64,
    pub tied: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sweep {
    pub m: [f64; 6],
    pub turn: f64,
    pub flips: bool,
}

impl Sweep {
    #[must_use]
    pub fn at(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [a, b, c, d, e, f] = self.m;
        [a.mul_add(x, c.mul_add(y, e)), b.mul_add(x, d.mul_add(y, f))]
    }

    #[must_use]
    pub fn turned(&self, degrees: f64) -> f64 {
        if self.flips {
            self.turn - degrees
        } else {
            self.turn + degrees
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub sweep: Option<Sweep>,
    pub from: Option<[f64; 2]>,
    pub to: Option<[f64; 2]>,
    pub index: Option<usize>,
    pub line: Option<[f64; 2]>,
    pub words: Option<[f64; 2]>,
    pub text: Option<String>,
    pub post: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    Still,
    Line([f64; 4]),
    Body {
        from: [f64; 2],
        to: [f64; 2],
        turn: f64,
    },
    Bow {
        centre: [f64; 2],
        radius: f64,
        angles: [f64; 2],
    },
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Redrawn {
    pub moves: Vec<Move>,
    pub more: Vec<[f64; 4]>,
    pub like: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Kind,
    Parts,
    Short,
    Value,
    Leader,
    Plain,
}

impl Refusal {
    #[must_use]
    pub const fn why(self) -> &'static str {
        match self {
            Self::Kind => "this kind of dimension cannot be changed here yet",
            Self::Parts => {
                "this dimension is drawn in a way that cannot be redrawn here without changing its look"
            }
            Self::Short => "the measured points must stay apart",
            Self::Value => {
                "the measured value cannot be found in the text of this dimension, so it was left as it was"
            }
            Self::Leader => {
                "this dimension draws a leader to moved text, which cannot be redrawn here yet"
            }
            Self::Plain => "the text of this dimension is one plain line, so it takes no codes",
        }
    }
}

impl Gauge {
    pub(crate) fn pair(&self) -> Option<(At, At)> {
        match self.points.as_slice() {
            [ax, ay, bx, by, ..] => Some((At::new(*ax, *ay), At::new(*bx, *by))),
            _ => None,
        }
    }

    #[must_use]
    pub fn value(&self, kind: u8) -> Option<f64> {
        if matches!(kind, ANGULAR | CORNER) {
            return fan::sweep(self, kind);
        }
        let (a, b) = self.pair()?;
        let size = match kind {
            LINEAR => {
                let turn = self.turn.to_radians();
                (b - a).dot(At::new(turn.cos(), turn.sin())).abs()
            }
            ALIGNED | DIAMETER | RADIUS => (b - a).long(),
            _ => return None,
        };
        Some(self.form.scaled(size))
    }

    fn swept(&self, kind: u8, sweep: &Sweep) -> Result<Self, Refusal> {
        if !matches!(
            kind,
            LINEAR | ALIGNED | DIAMETER | RADIUS | ANGULAR | CORNER
        ) {
            return Err(Refusal::Kind);
        }
        if sweep.m.iter().any(|own| !own.is_finite()) {
            return Err(Refusal::Short);
        }
        let points = self.points.as_chunks::<2>().0;
        Ok(Self {
            points: points.iter().flat_map(|own| sweep.at(*own)).collect(),
            line: self.line.map(|own| sweep.at(own)),
            turn: if kind == LINEAR {
                sweep.turned(self.turn)
            } else {
                self.turn
            },
            ..self.clone()
        })
    }

    pub fn asked(&self, kind: u8, ask: &Ask, items: &[Item]) -> Result<Self, Refusal> {
        if let Some(sweep) = &ask.sweep {
            return self.swept(kind, sweep);
        }
        let known = [ask.from, ask.to, ask.line, ask.words];
        if known.iter().flatten().flatten().any(|own| !own.is_finite()) {
            return Err(Refusal::Short);
        }
        let mut new = match kind {
            LINEAR | ALIGNED => straight::asked(self, kind, ask)?,
            DIAMETER | RADIUS => round::asked(self, kind, ask, items)?,
            ANGULAR | CORNER => fan::asked(self, kind, ask, items)?,
            _ => return Err(Refusal::Kind),
        };
        if let Some(text) = &ask.text {
            new.text.clone_from(text);
        }
        if let Some(post) = &ask.post {
            new.form.post = label::signed(kind, post);
        }
        if ask.words.is_some() && self.moves == LED && matches!(kind, LINEAR | ALIGNED) {
            return Err(Refusal::Leader);
        }
        Ok(new)
    }

    pub fn labelled(
        &self,
        kind: u8,
        new: &Self,
        items: &[Item],
    ) -> Result<Option<String>, Refusal> {
        let (was, now) = (self.value(kind), new.value(kind));
        let (was, now) = was.zip(now).ok_or(Refusal::Kind)?;
        let same = self.text == new.text && self.form.post == new.form.post;
        if same && (was - now).abs() <= HAIR {
            return Ok(None);
        }
        let Some(label) = &self.label else {
            return if same && self.text.trim().is_empty() && !self.text.is_empty() {
                Ok(None)
            } else {
                Err(Refusal::Value)
            };
        };
        let next = relabel(
            label,
            (&self.text, &new.text),
            (was, now),
            (&self.form, &new.form),
        )
        .ok_or(Refusal::Value)?;
        let multi = items
            .iter()
            .any(|item| matches!(&item.mark, Mark::Text(own) if own.multi));
        if !multi && !same && next.contains(['\\', '\n']) {
            return Err(Refusal::Plain);
        }
        Ok(Some(next).filter(|next| next != label))
    }
}

pub fn redraw(
    kind: u8,
    (old, new): (&Gauge, &Gauge),
    items: &[Item],
    ask: &Ask,
    said: Option<&Lettering>,
) -> Result<Redrawn, Refusal> {
    match kind {
        LINEAR | ALIGNED => straight::redraw(kind, (old, new), items, ask, said),
        DIAMETER | RADIUS => round::redraw(kind, (old, new), items, ask, said),
        ANGULAR | CORNER => fan::redraw(kind, (old, new), items, ask, said),
        _ => Err(Refusal::Kind),
    }
}

fn apart(a: At, b: At) -> Result<At, Refusal> {
    let way = b - a;
    let long = way.long();
    if long <= TINY || near(long, 0.0, TINY) {
        return Err(Refusal::Short);
    }
    Ok(way * (1.0 / long))
}
