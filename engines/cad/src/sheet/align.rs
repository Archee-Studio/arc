use super::ring::{Field, Form, Stand, Tip, Wish, ring};
use crate::clash::Plate;
use crate::flat::{Box2, P2};
use crate::norm::{Number, ROW};
use crate::paper::{Anchor, Words};

#[derive(Debug)]
pub struct Around<'a> {
    pub area: (P2, P2),
    pub busy: &'a [(P2, P2)],
    pub texts: &'a [(P2, f64, &'a str)],
    pub lines: &'a [(P2, P2)],
    pub round: bool,
    pub size: f64,
}

impl Around<'_> {
    #[must_use]
    pub fn shrunk(height: f64, ring: Option<f64>) -> f64 {
        ring.map_or(Number::USUAL.size / height, |r| {
            Number::USUAL.circle / 2.0 / r
        })
    }

    fn put(&self, p: P2) -> P2 {
        P2::new(p.x * self.size, p.y * self.size)
    }

    fn form(&self) -> Form {
        let stand = if self.round {
            Stand::Circle
        } else {
            Stand::Shelf
        };
        Form::new(stand, Number::USUAL)
    }

    fn shut(&self, area: Box2) -> [bool; 4] {
        let deep = 2.0f64.mul_add(self.form().half(), ROW);
        let (low, high) = (area.low, area.high);
        let strips = [
            (P2::new(low.x, high.y + 1.0), high.shift(0.0, deep)),
            (P2::new(high.x + 1.0, low.y), high.shift(deep, 0.0)),
            (low.shift(-deep, 0.0), P2::new(low.x - 1.0, high.y)),
            (low.shift(0.0, -deep), P2::new(high.x, low.y - 1.0)),
        ];
        strips.map(|(low, high)| {
            self.busy.iter().any(|(a, b)| {
                let (a, b) = (self.put(*a), self.put(*b));
                a.x < high.x && low.x < b.x && a.y < high.y && low.y < b.y
            })
        })
    }

    #[must_use]
    pub fn align(&self, tips: &[P2]) -> Option<Vec<P2>> {
        let area = Box2 {
            low: self.put(self.area.0),
            high: self.put(self.area.1),
        };
        let shut = self.shut(area);
        if shut == [true; 4] {
            return None;
        }
        let wishes: Vec<Wish> = tips
            .iter()
            .enumerate()
            .map(|(number, tip)| Wish {
                numbers: vec![number],
                tips: vec![Tip {
                    at: self.put(*tip),
                    beside: Vec::new(),
                }],
            })
            .collect();
        let texts: Vec<Plate> = self
            .texts
            .iter()
            .map(|(at, height, text)| {
                Plate::new(&Words {
                    at: self.put(*at),
                    text: (*text).to_owned(),
                    height: height * self.size,
                    turn: 0.0,
                    anchor: Anchor::Middle,
                    ink: crate::flat::Ink::Dim,
                })
            })
            .collect();
        let rules: Vec<(P2, P2)> = self
            .lines
            .iter()
            .map(|(a, b)| (self.put(*a), self.put(*b)))
            .collect();
        let field = Field {
            area,
            rules: &rules,
            outlines: &[],
            texts: &texts,
            hatched: true,
            form: self.form(),
            shut,
        };
        let mut spots = ring(&wishes, &field);
        spots.sort_by_key(|spot| spot.numbers.first().copied());
        let back = |p: P2| P2::new(p.x / self.size, p.y / self.size);
        Some(spots.iter().map(|spot| back(spot.center)).collect())
    }
}
