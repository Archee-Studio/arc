use std::f64::consts::FRAC_PI_2;

use crate::lower::Value;
use arc_kernel::solid::V3;

pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Anchor, TEXT, Tag, wide};
use crate::layout::signs::draw::{Drawn, line, words};
use crate::layout::signs::site::Site;

const SIGN: f64 = 5.0;
const HALF: f64 = 1.4;
const CLOSE: f64 = 0.01;
const FLAT: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Taper,
    Slope,
}

impl Kind {
    pub(crate) const ALL: [Self; 2] = [Self::Taper, Self::Slope];

    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Taper => "taper",
            Self::Slope => "slope",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Lean {
    kind: Kind,
    ratio: String,
    pub(crate) fall: V3,
}

fn ratio(rate: f64) -> String {
    let over = 1.0 / rate;
    let near = over.round();
    let text = if (over / near - 1.0).abs() < 1e-3 {
        format!("{near:.0}")
    } else {
        let text = format!("{over:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    format!("1:{text}")
}

fn stated(text: &str) -> Option<f64> {
    let (one, many) = text.split_once(':')?;
    let part = |text: &str| text.trim().replace(',', ".").parse::<f64>().ok();
    let rate = part(one)? / part(many)?;
    (rate.is_finite() && rate > 0.0).then_some(rate)
}

impl Site {
    fn fall(&self) -> Option<(f64, V3)> {
        match self {
            Self::Ring { pose, a, b, .. } => {
                let (along, out) = (b.0 - a.0, b.1 - a.1);
                if along.abs() < FLAT || out.abs() < FLAT {
                    return None;
                }
                let way = if out / along < 0.0 { 1.0 } else { -1.0 };
                Some(((out / along).abs(), pose.x * way))
            }
            Self::Flat { normal, .. } => {
                let mut all = [(normal.x, V3::X), (normal.y, V3::Y), (normal.z, V3::Z)];
                all.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
                let [most, next, last] = all;
                if next.0.abs() < FLAT || last.0.abs() > FLAT {
                    return None;
                }
                Some((next.0.abs() / most.0.abs(), next.1 * next.0.signum()))
            }
        }
    }
}

pub(crate) fn lean(site: &Site, value: &Value, kind: Kind) -> Result<Lean, String> {
    let word = kind.word();
    if kind == Kind::Taper && !site.round() {
        return Err("a taper is on a round face; a flat face has a `slope`".to_owned());
    }
    let Some((slope, fall)) = site.fall() else {
        return Err(format!(
            "this face is level, so it has no {word}; mark the face that is at an angle"
        ));
    };
    let real = match kind {
        Kind::Taper => 2.0 * slope,
        Kind::Slope => slope,
    };
    Lean::settled(real, value, kind).map(|lean| Lean { fall, ..lean })
}

impl Lean {
    pub(crate) fn settled(real: f64, value: &Value, kind: Kind) -> Result<Self, String> {
        let word = kind.word();
        match value {
            Value::Flag(true) => {}
            Value::Text(text) => {
                let Some(rate) = stated(text) else {
                    return Err(format!(
                        "write {word} = true, and the ratio comes from the shape"
                    ));
                };
                if (rate / real - 1.0).abs() > CLOSE {
                    return Err(format!(
                        "the {word} says {text}, the shape has {}; change the shape or write {word} = true",
                        ratio(real)
                    ));
                }
            }
            _ => {
                return Err(format!(
                    "write {word} = true, and the ratio comes from the shape"
                ));
            }
        }
        Ok(Self {
            kind,
            ratio: ratio(real),
            fall: V3::default(),
        })
    }

    pub(crate) fn drawn(&self, way: P2) -> Drawn {
        let quarter = (way.y.atan2(way.x) / FRAC_PI_2).round() * FRAC_PI_2;
        let (sin, cos) = quarter.sin_cos();
        let half = SIGN / 2.0;
        let low = if cos < -0.5 { HALF } else { -HALF };
        let corners = if self.kind == Kind::Taper {
            [(-half, -HALF), (half, 0.0), (-half, HALF)]
        } else {
            [(-half, low), (half, low), (-half, -low)]
        };
        let spot = |(x, y): (f64, f64)| {
            (
                x.mul_add(cos, -(y * sin)) + half,
                x.mul_add(sin, y * cos) + half + 0.5,
            )
        };
        let corners = corners.map(spot);
        let mut parts: Vec<_> = corners
            .iter()
            .zip(corners.iter().cycle().skip(1))
            .map(|(a, b)| line(*a, *b))
            .collect();
        let start = SIGN + 1.0;
        let width = start + wide(&self.ratio, TEXT);
        parts.push(line((0.0, 0.0), (width, 0.0)));
        Drawn {
            parts,
            tags: vec![Tag {
                name: "RATIO",
                words: words(P2::new(start, 1.0), &self.ratio, Anchor::Left),
            }],
            width,
            code: None,
        }
    }
}
