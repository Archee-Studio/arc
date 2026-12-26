use serde::{Deserialize, Serialize};

use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Item, Words};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Radius {
    pub center: P2,
    pub tip: P2,
    pub whole: bool,
    pub path: Vec<P2>,
    pub heads: Vec<(P2, P2)>,
    pub text: P2,
    pub turn: f64,
    pub label: String,
    pub value: f64,
    pub height: f64,
    pub arrow: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

pub(crate) fn head(tip: P2, from: P2, size: f64) -> Vec<P2> {
    let way = tip.way(from);
    let base = tip.along(way, size);
    vec![
        tip,
        base.along(way.left(), size / 6.0),
        base.along(way.left(), -size / 6.0),
    ]
}

pub(crate) fn middle(at: P2, turn: f64, height: f64, text: &str) -> Words {
    let up = P2::new(turn.cos(), turn.sin()).left();
    Words {
        at: at.along(up, -height / 2.0),
        text: text.to_owned(),
        height,
        turn,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    }
}

pub(crate) fn rules(points: &[P2], out: &mut Vec<Item>) {
    for pair in points.windows(2) {
        if let [a, b] = *pair {
            out.push(Item::Stroke(Stroke {
                ink: Ink::Dim,
                path: Path2::Line(a, b),
            }));
        }
    }
}

impl Radius {
    #[must_use]
    pub fn words(&self) -> Words {
        middle(self.text, self.turn, self.height, &self.label)
    }

    #[must_use]
    pub fn parts(&self) -> Vec<Item> {
        let mut out = Vec::new();
        rules(&self.path, &mut out);
        for (tip, from) in &self.heads {
            out.push(Item::Fill(head(*tip, *from, self.arrow)));
        }
        out.push(Item::Words(self.words()));
        out
    }

    pub(crate) fn turned(&self, turn: f64, go: &dyn Fn(P2) -> P2) -> Self {
        Self {
            center: go(self.center),
            tip: go(self.tip),
            path: self.path.iter().map(|p| go(*p)).collect(),
            heads: self.heads.iter().map(|(a, b)| (go(*a), go(*b))).collect(),
            text: go(self.text),
            turn: self.turn + turn,
            ..self.clone()
        }
    }
}
