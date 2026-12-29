pub(crate) use crate::layout::check::clash::{Page, Plate, Rule};
use crate::layout::check::crossing;
pub(crate) use crate::ink::flat::{Ink, P2};
pub(crate) use crate::ink::paper::{Dim, Item};
pub(crate) use crate::layout::table::tally::Drawn;

const CROSS: usize = 200;
const OVER: usize = 5;
const THROUGH: usize = 6;
const LONG: f64 = 5.0;
const LAID: f64 = 0.3;
const ON: usize = 3;

#[derive(Default)]
pub(crate) struct Lanes(Vec<Vec<(f64, f64)>>);

impl Lanes {
    pub(crate) fn count(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn end(&self, row: f64) -> f64 {
        depth(self.0.len(), row)
    }

    pub(crate) fn spots(&self, low: f64, high: f64) -> impl Iterator<Item = usize> {
        let clear = move |lane: Option<&Vec<(f64, f64)>>| {
            let mut spans = lane.into_iter().flatten();
            spans.all(|(a, b)| high <= a + 1e-6 || low >= b - 1e-6)
        };
        (0..=self.0.len()).filter(move |index| clear(self.0.get(*index)))
    }

    pub(crate) fn take(&mut self, index: usize, low: f64, high: f64) {
        match self.0.get_mut(index) {
            Some(lane) => lane.push((low, high)),
            None => self.0.push(vec![(low, high)]),
        }
    }
}

pub(crate) fn depth(index: usize, row: f64) -> f64 {
    (0..index).fold(row, |sum, _| sum + row)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Below,
    Above,
    Beside,
    Before,
}

impl Side {
    pub(crate) const fn across(self) -> Self {
        match self {
            Self::Below => Self::Above,
            Self::Above => Self::Below,
            Self::Beside => Self::Before,
            Self::Before => Self::Beside,
        }
    }
}

pub(crate) struct Choice {
    pub(crate) side: Side,
    pub(crate) index: usize,
    pub(crate) dim: Dim,
}

fn struck(texts: &Page, lines: &Page) -> usize {
    let hit = |plate: &&Plate| {
        let mut rules = lines.rules.iter();
        rules.any(|rule| plate.span(rule, 0.0).is_some())
    };
    texts.plates.iter().filter(hit).count()
}

fn struck_plates(one: &Page, two: &Page) -> usize {
    one.plates
        .iter()
        .filter(|plate| {
            two.plates
                .iter()
                .any(|other| plate.meets_with(other, if other.guard { 0.0 } else { 0.25 }))
        })
        .count()
}

fn laid((from, to): (P2, P2), rule: &Rule) -> bool {
    let way = from.way(to);
    let off = |p: P2| P2::new(p.x - from.x, p.y - from.y);
    let (a, b) = (off(rule.a), off(rule.b));
    let near = a.dot(way.left()).abs() < LAID && b.dot(way.left()).abs() < LAID;
    let (s, t) = (a.dot(way), b.dot(way));
    near && s.max(t).min(from.to(to)) - s.min(t).max(0.0) > 1.0
}

fn through(dim: &Dim, solid: &Page) -> usize {
    let outline = solid.rules.iter().filter(|rule| rule.ink == Ink::Outline);
    let lines = dim.lines();
    let weigh = |rule: &Rule| {
        let mut feet = lines.iter().skip(1);
        let crossed = feet.any(|foot| crossing(foot, &(rule.a, rule.b)).is_some());
        let on = lines.first().is_some_and(|line| laid(*line, rule));
        usize::from(crossed) + usize::from(on) * ON
    };
    outline.map(weigh).sum()
}

fn reach(dim: &Dim) -> f64 {
    dim.lines().iter().skip(1).map(|(a, b)| a.to(*b)).sum()
}

fn measure(
    choice: &Choice,
    usual: Side,
    known: &[Drawn],
    others: &Page,
    solid: &Page,
) -> (usize, f64) {
    let own = Drawn::dim(&choice.dim);
    let met = known.iter().filter(|other| own.crosses(other)).count();
    let mut page = Page::default();
    page.add(&Item::Dim(choice.dim.clone()));
    let met = met
        + struck(&page, others)
        + struck(others, &page)
        + struck(&page, solid)
        + struck_plates(&page, others);
    let crossed = through(&choice.dim, solid);
    let fixed = met * CROSS + crossed * THROUGH + usize::from(choice.side != usual) * OVER;
    let fixed = u32::try_from(fixed + choice.index).unwrap_or(u32::MAX);
    (met, f64::from(fixed) + reach(&choice.dim) / LONG)
}

fn tables((drawn, given): (&[Item], &[Item])) -> (Vec<Drawn>, Page) {
    let known: Vec<Drawn> = drawn.iter().chain(given).filter_map(Drawn::read).collect();
    let mut others = Page::default();
    let kept = given.iter().filter(|item| !matches!(item, Item::Stroke(_)));
    drawn.iter().chain(kept).for_each(|item| others.add(item));
    others.guard_sections(drawn);
    others.guard_sections(given);
    (known, others)
}

pub(crate) fn clear(
    choices: &[Choice],
    usual: Side,
    (drawn, given): (&[Item], &[Item]),
    solid: &Page,
) -> Option<Choice> {
    let (known, others) = tables((drawn, given));
    choices
        .iter()
        .map(|choice| (measure(choice, usual, &known, &others, solid), choice))
        .filter(|((met, _), _)| *met == 0)
        .min_by(|a, b| a.0.1.total_cmp(&b.0.1))
        .map(|(_, choice)| Choice {
            side: choice.side,
            index: choice.index,
            dim: choice.dim.clone(),
        })
}

pub(crate) fn best(
    choices: Vec<Choice>,
    usual: Side,
    (drawn, given): (&[Item], &[Item]),
    solid: &Page,
) -> Option<Choice> {
    let (known, others) = tables((drawn, given));
    let cost = |choice: &Choice| measure(choice, usual, &known, &others, solid).1;
    choices
        .into_iter()
        .min_by(|a, b| cost(a).total_cmp(&cost(b)))
}
