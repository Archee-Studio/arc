mod audit;

use arc_design::Value;

use crate::check::crossing;
use crate::clash::clashes;
use crate::flat::P2;
use crate::paper::{Dim, Item, Sheet};
pub use audit::{
    BomAudit, LeaderIssue, LeaderIssueKind, SheetAudit, bom_audit, leader_issues,
    projection_symbol, sheet_audit,
};

type Line = (P2, P2);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub sizes: usize,
    pub texts: usize,
    pub crossed: usize,
    pub loose: usize,
    pub twice: usize,
    pub bom_mismatch: usize,
    pub projection_mismatch: usize,
    pub leader_angle: usize,
}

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

#[must_use]
pub fn tally(sheet: &Sheet) -> Tally {
    let drawn: Vec<Drawn> = sheet.items.iter().filter_map(Drawn::read).collect();
    let mut crossed = 0;
    for (index, one) in drawn.iter().enumerate() {
        let rest = drawn.iter().skip(index + 1);
        crossed += rest.filter(|two| one.crosses(two)).count();
    }
    let told = |kind: &'static str, name: &'static str| {
        let own = sheet.told.iter().filter(move |told| told.kind == kind);
        own.flat_map(|told| &told.facts)
            .filter(move |(known, _)| *known == name)
            .map(|(_, value)| value)
    };
    let twice = told("size", "twice").filter(|value| value.flag() == Some(true));
    let loose = told("shape", "loose").filter_map(Value::number);
    let mut most = 0;
    for value in loose {
        most += (0..1000)
            .take_while(|n| f64::from(*n) + 0.5 < value.base)
            .count();
    }
    let audit = sheet_audit(sheet, sheet.look.projection);
    Tally {
        sizes: drawn.len(),
        texts: clashes(sheet).len(),
        crossed,
        loose: most,
        twice: twice.count(),
        bom_mismatch: audit.bom.uncalled_bom.len() + audit.bom.orphan_balloons.len(),
        projection_mismatch: usize::from(audit.projection_mismatch.is_some()),
        leader_angle: audit.leader_issues.len(),
    }
}
