use std::f64::consts::{FRAC_PI_2, PI};

use serde::{Deserialize, Serialize};

use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{ARROW, Anchor, Item, Spot, TEXT, Words, wide};
use crate::radius::{head, middle, rules};

const PAST: f64 = 1.5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Angle {
    pub center: P2,
    pub from: f64,
    pub sweep: f64,
    pub r: f64,
    pub starts: (f64, f64),
    pub label: String,
    pub long: Option<f64>,
    pub spot: Option<Box<Spot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

impl Angle {
    fn bend(&self, from: f64, sweep: f64) -> Item {
        Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Arc {
                center: self.center,
                radius: self.r,
                from,
                sweep,
            },
        })
    }

    fn placed(&self, spot: &Spot) -> Vec<Item> {
        if !self.r.is_finite() || self.r <= 1e-6 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let turn = |p: P2| (p.y - self.center.y).atan2(p.x - self.center.x);
        let past = |p: P2| {
            let ahead = (turn(p) - self.from).rem_euclid(2.0 * PI);
            let slack = PI - self.sweep / 2.0;
            if ahead > self.sweep + slack {
                ahead - 2.0 * PI
            } else {
                ahead
            }
        };
        let outside = spot.out.unwrap_or(self.r * self.sweep < 3.0 * spot.arrow);
        let reach = match spot.ends {
            Some((a, b)) => (past(a).min(past(b)), past(a).max(past(b))),
            None if outside => {
                let tail = 2.0 * spot.arrow / self.r;
                (-tail, self.sweep + tail)
            }
            None => (0.0, self.sweep),
        };
        out.push(self.bend(self.from + reach.0, reach.1 - reach.0));
        let step = if outside { -spot.arrow } else { spot.arrow } / self.r;
        for (angle, start, sign) in [
            (self.from, spot.starts.0, 1.0_f64),
            (self.from + self.sweep, spot.starts.1, -1.0),
        ] {
            let tip = self.center.polar(self.r, angle);
            if start.to(tip) > 0.3 {
                rules(&[start, tip.along(start.way(tip), spot.past)], &mut out);
            }
            let from = self.center.polar(self.r, sign.mul_add(step, angle));
            out.push(Item::Fill(head(tip, from, spot.arrow)));
        }
        out.push(Item::Words(self.words()));
        out.extend(self.cap());
        out
    }

    fn cap(&self) -> Option<Item> {
        self.long?;
        let words = self.words();
        let way = P2::new(words.turn.cos(), words.turn.sin());
        let back = 0.7f64.mul_add(words.height, wide(&self.label, words.height) / 2.0);
        let center = words.at.along(way, -back);
        Some(Item::Stroke(Stroke {
            ink: Ink::Dim,
            path: Path2::Arc {
                center: center.along(way.left(), 0.3 * words.height),
                radius: 0.45 * words.height,
                from: words.turn,
                sweep: PI,
            },
        }))
    }

    #[must_use]
    pub fn words(&self) -> Words {
        let mut plain = self.usual();
        let Some(spot) = &self.spot else {
            return plain;
        };
        plain.turn = spot.turn.unwrap_or(plain.turn);
        plain.height = spot.height;
        spot.text.map_or(plain.clone(), |at| {
            middle(at, plain.turn, spot.height, &self.label)
        })
    }

    fn usual(&self) -> Words {
        let width = wide(&self.label, TEXT);
        let r = if self.r.is_finite() && self.r > 1e-6 {
            self.r
        } else {
            1e-6
        };
        let long = r * self.sweep;
        let middle = if long < width + 2.0 * ARROW {
            let off = if long < 3.0 * ARROW { 1.5 * ARROW } else { 0.0 };
            self.from + self.sweep + (off + 1.5 + width / 2.0) / r
        } else {
            self.from + self.sweep / 2.0
        };
        let mut turn = (middle - FRAC_PI_2).rem_euclid(2.0 * PI);
        let under = turn > FRAC_PI_2 + 1e-6 && turn < 3.0 * FRAC_PI_2 + 1e-6;
        if under {
            turn -= PI;
        }
        let lift = if under { -1.0 } else { 1.0 };
        Words {
            at: self.center.polar(r + lift, middle),
            text: self.label.clone(),
            height: TEXT,
            turn,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        }
    }

    #[must_use]
    pub fn parts(&self) -> Vec<Item> {
        if !self.r.is_finite() || self.r <= 1e-6 {
            return Vec::new();
        }
        if let Some(spot) = &self.spot {
            return self.placed(spot);
        }
        let mut out = Vec::new();
        for (angle, start) in [
            (self.from, self.starts.0),
            (self.from + self.sweep, self.starts.1),
        ] {
            let end = if start < self.r {
                self.r + PAST
            } else {
                self.r - PAST
            };
            out.push(Item::Stroke(Stroke {
                ink: Ink::Dim,
                path: Path2::Line(
                    self.center.polar(start, angle),
                    self.center.polar(end, angle),
                ),
            }));
        }
        out.push(self.bend(self.from, self.sweep));
        let outside = self.r * self.sweep < 3.0 * ARROW;
        let step = if outside { -ARROW } else { ARROW } / self.r;
        let tail = 1.5 * step;
        for (tip, sign) in [(self.from, 1.0_f64), (self.from + self.sweep, -1.0)] {
            out.push(Item::Arrow {
                tip: self.center.polar(self.r, tip),
                from: self.center.polar(self.r, sign.mul_add(step, tip)),
            });
            if outside {
                out.push(self.bend(tip, sign * tail));
            }
        }
        out.push(Item::Words(self.words()));
        out.extend(self.cap());
        out
    }
}
