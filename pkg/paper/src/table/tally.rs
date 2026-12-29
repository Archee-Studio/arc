mod audit;

use crate::check::crossing;
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Dim, Item};

type Line = (P2, P2);

#[derive(Default)]
pub(crate) struct Drawn {
    lead: Vec<Line>,
    line: Vec<Line>,
    feet: Vec<Line>,
}

impl Drawn {
    pub(crate) fn lead(points: &[P2]) -> Self {
        let pairs = points.windows(2).filter_map(|pair| match *pair {
            [a, b] => Some((a, b)),
            _ => None,
        });
        Self {
            lead: pairs.collect(),
            ..Self::default()
        }
    }

    pub(crate) fn dim(dim: &Dim) -> Self {
        let mut lines = dim.lines().into_iter();
        Self {
            line: lines.next().into_iter().collect(),
            feet: lines.collect(),
            ..Self::default()
        }
    }

    pub(crate) fn read(item: &Item) -> Option<Self> {
        match item {
            Item::Dim(dim) => Some(Self::dim(dim)),
            Item::Lead(lead) => Some(Self::lead(&lead.points)),
            Item::Radius(radius) => Some(Self::lead(&radius.path)),
            _ => None,
        }
    }

    pub(crate) fn crosses(&self, other: &Self) -> bool {
        let met = |one: &[Line], two: &[Line]| {
            let mut pairs = one.iter().flat_map(|a| two.iter().map(move |b| (a, b)));
            pairs.any(|(a, b)| crossing(a, b).is_some())
        };
        met(&self.lead, &other.lead)
            || met(&self.line, &other.line)
            || met(&self.line, &other.feet)
            || met(&self.feet, &other.line)
            || met(&self.lead, &other.line)
            || met(&self.line, &other.lead)
            || met(&self.lead, &other.feet)
            || met(&self.feet, &other.lead)
    }
}
