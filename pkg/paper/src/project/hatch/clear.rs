mod glyph;
pub(crate) mod knockout;
mod letter;
mod step;

use crate::project::hatch::clear::glyph::{
    SignGlyphs, dim_glyph_struck, drawn_glyph_struck, items_glyph_struck,
};
pub(crate) use crate::project::hatch::clear::knockout::knockout;
use crate::project::hatch::clear::step::{Step, step};

pub(crate) use crate::layout::check::clash::{Page, Plate, Rule};
use crate::layout::check::crossing;
pub(crate) use crate::ink::anchor::{hold, spots};
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2};
pub(crate) use crate::ink::paper::{Dim, Item};
pub(crate) use crate::layout::plan::extent;
use crate::layout::marks::{shifts, tight};
pub(crate) use crate::layout::table::tally::Drawn;

const TEXT: f64 = 2000.0;
const MET: f64 = 200.0;
const CLOSE: f64 = 100.0;
const CUT: f64 = 25.0;
const MANY: f64 = 2.0;
const LONG: f64 = 3.0;
const EDGE: f64 = 15.0;
const PAST: f64 = 3.0;
const MAX_SETTLE_ROUNDS: usize = 24;

type Line = (P2, P2);
type Number<'a> = &'a dyn Fn(&[Item]) -> Vec<Item>;

#[derive(Clone, Debug)]
pub(crate) struct Label {
    now: usize,
    choices: Vec<(f64, Vec<Item>)>,
}

impl Label {
    pub(crate) const fn new(choices: Vec<(f64, Vec<Item>)>) -> Self {
        Self { now: 0, choices }
    }

    fn items(&self) -> &[Item] {
        self.choices.get(self.now).map_or(&[], |(_, items)| items)
    }

    fn settle(&mut self, ground: &Page, rules: &[Line], sign_glyphs: &SignGlyphs) {
        let mut best = f64::MAX;
        for (index, (far, items)) in self.choices.iter().enumerate() {
            if *far >= best {
                continue;
            }
            let cut = MET * lined(items, rules);
            let struck = ground.struck(&Page::of(items)) + items_glyph_struck(items, sign_glyphs);
            let cost = TEXT.mul_add(struck, *far + cut);
            if cost < best {
                (best, self.now) = (cost, index);
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct Desk {
    pub(crate) items: Vec<Item>,
    pub(crate) labels: Vec<Label>,
}

fn leads(signs: &[Item]) -> Vec<Line> {
    let signs = signs.iter().filter_map(|item| match item {
        Item::Sign(sign) => Some(&sign.leads),
        _ => None,
    });
    let pairs = signs.flatten().flat_map(|lead| lead.points.windows(2));
    pairs
        .filter_map(|pair| match *pair {
            [a, b] => Some((a, b)),
            _ => None,
        })
        .collect()
}

fn lined(items: &[Item], rules: &[Line]) -> f64 {
    let leads = items.iter().filter_map(|item| match item {
        Item::Lead(lead) => Some(lead.points.windows(2)),
        _ => None,
    });
    let pairs = leads.flatten().filter_map(|pair| match *pair {
        [a, b] => Some((a, b)),
        _ => None,
    });
    let met = pairs.flat_map(|lead| {
        rules
            .iter()
            .filter(move |rule| crossing(&lead, rule).is_some())
    });
    met.fold(0.0, |sum, _| sum + 1.0)
}

fn cut(dim: &Dim, leads: &[Line]) -> f64 {
    let lines = dim.lines();
    let pairs = lines.iter().flat_map(|a| leads.iter().map(move |b| (a, b)));
    let met = pairs.filter(|(a, b)| crossing(a, b).is_some());
    met.fold(0.0, |sum, _| sum + 1.0)
}

fn past(dim: &Dim, around: Box2) -> f64 {
    let Some(own) = extent(&[Item::Dim(dim.clone())]) else {
        return 0.0;
    };
    let all = own.joined(around);
    let (low, high) = (around.low, around.high);
    low.x - all.low.x + low.y - all.low.y + all.high.x - high.x + all.high.y - high.y
}

fn long(dim: &Dim) -> f64 {
    let feet = dim.lines().into_iter().skip(1);
    feet.map(|(a, b)| a.to(b)).sum()
}

fn cost(drawn: &[Item], signs: &[Item]) -> f64 {
    let leads = leads(signs);
    let dims = drawn.iter().filter_map(|item| match item {
        Item::Dim(dim) => Some(cut(dim, &leads)),
        _ => None,
    });
    let sizes: f64 = dims.sum();
    let page = Page::of(drawn);
    let marks = Page::of(signs);
    TEXT.mul_add(
        page.struck(&marks) + page.crossed() + marks.crossed() + drawn_glyph_struck(drawn, signs),
        CUT * sizes,
    )
}

fn dim_page(dim: &Dim) -> Page {
    let mut page = Page::default();
    for (a, b) in dim.lines() {
        page.rules.push(Rule {
            a,
            b,
            ink: Ink::Dim,
        });
    }
    page.plates
        .extend(dim.words().split().iter().map(Plate::new));
    page
}

fn merge_dims(pages: &[Page]) -> Page {
    let mut merged = Page::default();
    for page in pages {
        merged.plates.extend(page.plates.iter().cloned());
        merged.rules.extend_from_slice(&page.rules);
    }
    merged
}

struct ShiftState {
    base: Page,
    sign_glyphs: SignGlyphs,
    static_drawn: Vec<Drawn>,
    edges: Vec<Line>,
    indices: Vec<usize>,
    dims: Vec<Dim>,
    dim_drawn: Vec<Drawn>,
    dim_pages: Vec<Page>,
    all_dims: Page,
    dims_dirty: bool,
}

impl ShiftState {
    fn from_desk(desk: &Desk, signs: &[Item]) -> Option<Self> {
        let mut base = Page::default();
        let mut static_drawn = Vec::new();
        let mut edges = Vec::new();
        let mut indices = Vec::new();
        let mut dims = Vec::new();
        let mut dim_drawn = Vec::new();
        let mut dim_pages = Vec::new();
        for (index, item) in desk.items.iter().enumerate() {
            if let Item::Dim(dim) = item {
                indices.push(index);
                dims.push(dim.clone());
                dim_drawn.push(Drawn::dim(dim));
                dim_pages.push(dim_page(dim));
            } else {
                base.add(item);
                static_drawn.extend(Drawn::read(item));
                if let Item::Stroke(stroke) = item
                    && stroke.ink == Ink::Outline
                    && let Path2::Line(a, b) = stroke.path
                {
                    edges.push((a, b));
                }
            }
        }
        if indices.is_empty() {
            return None;
        }
        let labels = desk.labels.iter().flat_map(Label::items);
        labels.chain(signs).for_each(|item| base.add(item));
        base.guard_sections(&desk.items);
        let labels = desk.labels.iter().map(Label::items);
        labels.for_each(|items| base.guard_sections(items));
        let all_dims = if dim_pages.len() > 1 {
            merge_dims(&dim_pages)
        } else {
            Page::default()
        };
        Some(Self {
            base,
            sign_glyphs: SignGlyphs::from_items(signs),
            static_drawn,
            edges,
            indices,
            dims,
            dim_drawn,
            dim_pages,
            all_dims,
            dims_dirty: false,
        })
    }

    fn refresh(&mut self) {
        if self.dims_dirty && self.dim_pages.len() > 1 {
            self.all_dims = merge_dims(&self.dim_pages);
            self.dims_dirty = false;
        }
    }

    fn struck(&self, pos: usize, own_page: &Page, dim: &Dim) -> f64 {
        let mut total = self.base.struck(own_page) + dim_glyph_struck(dim, &self.sign_glyphs);
        if self.dim_pages.len() > 1
            && let Some(self_page) = self.dim_pages.get(pos)
        {
            total += self.all_dims.struck(own_page) - self_page.struck(own_page);
        }
        total
    }

    fn score(
        &self,
        pos: usize,
        candidate: &Dim,
        (own_drawn, struck, cuts): (&Drawn, f64, f64),
        _leads: &[Line],
        area: Box2,
    ) -> f64 {
        let other_dims = self
            .dim_drawn
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != pos)
            .map(|(_, drawn)| drawn);
        let met = self
            .static_drawn
            .iter()
            .chain(other_dims)
            .filter(|other| own_drawn.crosses(other))
            .fold(0.0, |sum, _| sum + MET);
        let self_tight = self
            .dims
            .get(pos)
            .map_or(0.0, |old| tight(candidate, std::slice::from_ref(old)));
        let met = CLOSE.mul_add(tight(candidate, &self.dims) - self_tight, met);
        let light = CUT * cuts
            + EDGE * cut(candidate, &self.edges)
            + long(candidate) / LONG
            + PAST * past(candidate, area);
        TEXT.mul_add(struck, met + light)
    }
}

impl Desk {
    pub(crate) fn new(items: Vec<Item>, mut labels: Vec<Label>) -> Self {
        let (items, letters) = letter::free(items);
        labels.extend(letters);
        Self { items, labels }
    }

    fn drawn(&self) -> Vec<Item> {
        let labels = self.labels.iter().flat_map(Label::items);
        self.items.iter().chain(labels).cloned().collect()
    }

    fn label(&mut self, signs: &[Item]) {
        if self.labels.is_empty() {
            return;
        }
        let mut ground = Page::of(&self.items);
        signs.iter().for_each(|item| ground.add(item));
        let mut rules: Vec<Line> = ground
            .rules
            .iter()
            .filter(|rule| rule.ink == Ink::Dim)
            .map(|rule| (rule.a, rule.b))
            .collect();
        let sign_glyphs = SignGlyphs::from_items(signs);
        for label in &mut self.labels {
            let before = ground.rules.len();
            if label.choices.len() > 1 {
                label.settle(&ground, &rules, &sign_glyphs);
            }
            label.items().iter().for_each(|item| ground.add(item));
            if let Some(added) = ground.rules.get(before..) {
                rules.extend(
                    added
                        .iter()
                        .filter(|rule| rule.ink == Ink::Dim)
                        .map(|rule| (rule.a, rule.b)),
                );
            }
        }
    }

    fn shift(&mut self, signs: &[Item], (area, pitch): (Box2, f64)) {
        let Some(mut state) = ShiftState::from_desk(self, signs) else {
            return;
        };
        let leads = leads(signs);
        let held = spots(&self.items);
        for pos in 0..state.indices.len() {
            state.refresh();
            let (Some(&index), Some(dim), Some(self_page), Some(self_drawn)) = (
                state.indices.get(pos),
                state.dims.get(pos),
                state.dim_pages.get(pos),
                state.dim_drawn.get(pos),
            ) else {
                continue;
            };
            let struck = state.struck(pos, self_page, dim);
            let cuts = cut(dim, &leads);
            if struck < 1e-3 && (dim.spot.is_some() || cuts < MANY) {
                continue;
            }
            let initial = state.score(pos, dim, (self_drawn, struck, cuts), &leads, area);
            let center_hit = struck > 1e-3 && struck < 0.5;
            let mut best = (initial - 1e-9, None);
            for (far, mut own) in shifts(dim, (area, pitch)) {
                let far_limit = if center_hit { best.0 + 30.0 } else { best.0 };
                if far >= far_limit {
                    continue;
                }
                if !own.bare && own.spot.is_none() {
                    (own.a, own.b) = (hold(&own, &held, own.a), hold(&own, &held, own.b));
                }
                let cand_page = dim_page(&own);
                let cand_struck = state.struck(pos, &cand_page, &own);
                let clear_center = center_hit && cand_struck < 1e-3 && far < 30.0;
                if TEXT.mul_add(cand_struck, far) >= best.0 && !clear_center {
                    continue;
                }
                let cand_drawn = Drawn::dim(&own);
                let cand_cuts = cut(&own, &leads);
                let mut total = far
                    + state.score(
                        pos,
                        &own,
                        (&cand_drawn, cand_struck, cand_cuts),
                        &leads,
                        area,
                    );
                if clear_center {
                    total -= 30.0;
                }
                if total < best.0 {
                    best = (total, Some((own, cand_drawn, cand_page)));
                }
            }
            if let Some((better, drawn, page)) = best.1 {
                if let Some(slot) = self.items.get_mut(index) {
                    *slot = Item::Dim(better.clone());
                }
                if let Some(slot) = state.dims.get_mut(pos) {
                    *slot = better;
                }
                if let Some(slot) = state.dim_drawn.get_mut(pos) {
                    *slot = drawn;
                }
                if let Some(slot) = state.dim_pages.get_mut(pos) {
                    *slot = page;
                }
                state.dims_dirty = true;
            }
        }
    }

    pub(crate) fn either(
        self,
        room: (Box2, f64),
        (first, second): (Number<'_>, Number<'_>),
    ) -> Vec<Item> {
        let tried = |desk: Self, number: Number<'_>| {
            let out = desk.settle(room, number);
            let sign = |item: &&Item| matches!(item, Item::Sign(_));
            let signs: Vec<Item> = out.iter().filter(sign).cloned().collect();
            let drawn: Vec<Item> = out.iter().filter(|item| !sign(item)).cloned().collect();
            let page = Page::of(&drawn);
            let marks = Page::of(&signs);
            let clash = page.struck(&marks)
                + page.crossed()
                + marks.crossed()
                + drawn_glyph_struck(&drawn, &signs);
            (clash, cost(&drawn, &signs), out)
        };
        let one = tried(self.clone(), first);
        if one.0 < 0.5 {
            return one.2;
        }
        let two = tried(self, second);
        if two.1 < one.1 { two.2 } else { one.2 }
    }

    pub(crate) fn settle(mut self, room: (Box2, f64), number: Number<'_>) -> Vec<Item> {
        self.label(&[]);
        self.shift(&[], room);
        self.shift(&[], room);
        self.label(&[]);
        let mut best: Option<(f64, Self, Vec<Item>)> = None;
        for _ in 0..MAX_SETTLE_ROUNDS {
            let drawn = self.drawn();
            let signs = number(&drawn);
            let cost = cost(&drawn, &signs);
            let next = step(cost, best.as_ref().map(|best| best.0));
            if next == Step::Stop {
                break;
            }
            best = Some((cost, self.clone(), signs.clone()));
            if next == Step::Keep {
                break;
            }
            self.shift(&signs, room);
            self.label(&signs);
        }
        let Some((least, mut desk, signs)) = best else {
            return self.drawn();
        };
        if Page::of(&desk.drawn()).struck(&Page::of(&signs))
            + drawn_glyph_struck(&desk.drawn(), &signs)
            > 0.5
        {
            let mut last = desk.clone();
            last.shift(&signs, room);
            last.label(&signs);
            if step(cost(&last.drawn(), &signs), Some(least)) != Step::Stop {
                desk = last;
            }
        }
        let mut out = desk.drawn();
        out.extend(signs);
        out
    }
}
