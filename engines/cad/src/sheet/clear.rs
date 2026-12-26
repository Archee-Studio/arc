mod glyph;
mod grid;
mod index;
pub(crate) mod knockout;
mod letter;
mod step;

use std::f64::consts::SQRT_2;

use glyph::{SignGlyphs, dim_glyph_struck_lines, drawn_glyph_struck, items_glyph_struck};
use grid::{DynDimGrid, Line, SegIndex, SegRec, overlaps};
use index::{
    AROUND, BaseIndex, DimEntry, dim_crosses_pair, dim_struck_pair, tight_pad, tight_pair,
};
pub(crate) use knockout::knockout;
use step::{Step, step};

use super::plan::extent;
use crate::anchor::{hold, spots};
use crate::check::crossing;
use crate::clash::Page;
use crate::flat::{Box2, Ink, P2, Path2};
use crate::marks::shifts;
use crate::paper::{Dim, Item};
use crate::tally::Drawn;

const TEXT: f64 = 2000.0;
const MET: f64 = 200.0;
const CLOSE: f64 = 100.0;
const CUT: f64 = 25.0;
const MANY: f64 = 2.0;
const LONG: f64 = 3.0;
const EDGE: f64 = 15.0;
const PAST: f64 = 3.0;

type Number<'a> = &'a dyn Fn(&[Item]) -> Vec<Item>;

#[derive(Clone, Debug)]
pub(super) struct Label {
    now: usize,
    choices: Vec<(f64, Vec<Item>)>,
}

impl Label {
    pub(super) const fn new(choices: Vec<(f64, Vec<Item>)>) -> Self {
        Self { now: 0, choices }
    }

    fn items(&self) -> &[Item] {
        self.choices.get(self.now).map_or(&[], |(_, items)| items)
    }

    fn settle(
        &mut self,
        ground: &Page,
        rule_segs: &SegIndex,
        extra_rules: &[Line],
        sign_glyphs: &SignGlyphs,
    ) {
        let mut best = f64::MAX;
        for (index, (far, items)) in self.choices.iter().enumerate() {
            if *far >= best {
                continue;
            }
            let cut = MET * lined(items, rule_segs, extra_rules);
            let struck = ground.struck(&Page::of(items)) + items_glyph_struck(items, sign_glyphs);
            let cost = TEXT.mul_add(struck, *far + cut);
            if cost < best {
                (best, self.now) = (cost, index);
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct Desk {
    pub(super) items: Vec<Item>,
    pub(super) labels: Vec<Label>,
}

fn push_seg(out: &mut Vec<SegRec>, owner: usize, a: P2, b: P2, is_foot: u8) {
    out.push(SegRec {
        owner,
        a,
        b,
        is_foot,
    });
}

fn collect_leads(signs: &[Item]) -> Vec<SegRec> {
    let mut out = Vec::new();
    for item in signs {
        let Item::Sign(sign) = item else {
            continue;
        };
        for lead in &sign.leads {
            for pair in lead.points.windows(2) {
                if let [a, b] = *pair {
                    push_seg(&mut out, 0, a, b, 0);
                }
            }
        }
    }
    out
}

fn lined(items: &[Item], rule_segs: &SegIndex, extra_rules: &[Line]) -> f64 {
    let mut total = 0.0;
    for item in items {
        let Item::Lead(lead) = item else {
            continue;
        };
        for pair in lead.points.windows(2) {
            if let [a, b] = *pair {
                let seg = (a, b);
                total += rule_segs.count_crossings(seg);
                for rule in extra_rules {
                    if crossing(&seg, rule).is_some() {
                        total += 1.0;
                    }
                }
            }
        }
    }
    total
}

fn cut_index(lines: &[Line], segs: &SegIndex) -> f64 {
    lines.iter().map(|&line| segs.count_crossings(line)).sum()
}

fn past(dim: &Dim, around: Box2) -> f64 {
    let Some(own) = extent(&[Item::Dim(dim.clone())]) else {
        return 0.0;
    };
    let all = own.joined(around);
    let (low, high) = (around.low, around.high);
    low.x - all.low.x + low.y - all.low.y + all.high.x - high.x + all.high.y - high.y
}

fn long(lines: &[Line]) -> f64 {
    lines.iter().skip(1).map(|&(a, b)| a.to(b)).sum()
}

fn cost(drawn: &[Item], signs: &[Item]) -> f64 {
    let lead_segs = SegIndex::build(collect_leads(signs));
    let mut sizes = 0.0;
    for item in drawn {
        if let Item::Dim(dim) = item {
            sizes += cut_index(&dim.lines(), &lead_segs);
        }
    }
    let page = Page::of(drawn);
    let marks = Page::of(signs);
    TEXT.mul_add(
        page.struck(&marks) + page.crossed() + marks.crossed() + drawn_glyph_struck(drawn, signs),
        CUT * sizes,
    )
}

fn push_drawn_segs(item: &Item, owner: usize, out: &mut Vec<SegRec>) {
    match item {
        Item::Dim(dim) => {
            for (li, (a, b)) in dim.lines().into_iter().enumerate() {
                push_seg(out, owner, a, b, u8::from(li > 0));
            }
        }
        Item::Lead(lead) => {
            for pair in lead.points.windows(2) {
                if let [a, b] = *pair {
                    push_seg(out, owner, a, b, 0);
                }
            }
        }
        Item::Radius(radius) => {
            for pair in radius.path.windows(2) {
                if let [a, b] = *pair {
                    push_seg(out, owner, a, b, 0);
                }
            }
        }
        _ => {}
    }
}

struct ShiftState {
    base_index: BaseIndex,
    sign_glyphs: SignGlyphs,
    static_segs: SegIndex,
    lead_segs: SegIndex,
    edge_segs: SegIndex,
    indices: Vec<usize>,
    dims: Vec<Dim>,
    entries: Vec<DimEntry>,
    dim_grid: DynDimGrid,
    dim_stamps: Vec<u32>,
    static_stamps: Vec<u32>,
    epoch: u32,
}

impl ShiftState {
    fn from_desk(desk: &Desk, signs: &[Item], area: Box2) -> Option<Self> {
        let mut base = Page::default();
        let mut static_list = Vec::new();
        let mut static_owners = 0_usize;
        let mut edges = Vec::new();
        let mut indices = Vec::new();
        let mut dims = Vec::new();
        let mut entries = Vec::new();
        for (idx, item) in desk.items.iter().enumerate() {
            if let Item::Dim(dim) = item {
                indices.push(idx);
                entries.push(DimEntry::from_dim(dim));
                dims.push(dim.clone());
            } else {
                base.add(item);
                if Drawn::read(item).is_some() {
                    push_drawn_segs(item, static_owners, &mut static_list);
                    static_owners += 1;
                }
                if let Item::Stroke(stroke) = item
                    && stroke.ink == Ink::Outline
                    && let Path2::Line(a, b) = stroke.path
                {
                    push_seg(&mut edges, 0, a, b, 0);
                }
            }
        }
        if indices.is_empty() {
            return None;
        }
        let mut ring_sources: Vec<&[Item]> = Vec::with_capacity(desk.labels.len() + 2);
        ring_sources.push(&desk.items);
        ring_sources.push(signs);
        for label in &desk.labels {
            let items = label.items();
            items.iter().for_each(|item| base.add(item));
            ring_sources.push(items);
        }
        signs.iter().for_each(|item| base.add(item));
        base.guard_sections(&desk.items);
        for label in &desk.labels {
            base.guard_sections(label.items());
        }
        let grid_boxes: Vec<(Box2, u8)> = entries
            .iter()
            .map(|e| (e.entry_bounds, e.large_flag))
            .collect();
        let n_dims = dims.len();
        Some(Self {
            base_index: BaseIndex::from_page(&base, &ring_sources),
            sign_glyphs: SignGlyphs::from_items(signs),
            static_segs: SegIndex::build(static_list),
            lead_segs: SegIndex::build(collect_leads(signs)),
            edge_segs: SegIndex::build(edges),
            indices,
            dims,
            entries,
            dim_grid: DynDimGrid::new(&grid_boxes, area),
            dim_stamps: vec![0; n_dims],
            static_stamps: vec![0; static_owners],
            epoch: 0,
        })
    }

    fn next_epoch(&mut self) -> u32 {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.dim_stamps.fill(0);
            self.static_stamps.fill(0);
            self.epoch = 1;
        }
        self.epoch
    }

    fn struck(&mut self, pos: usize, dim: &Dim, probe: &DimEntry) -> f64 {
        let epoch = self.next_epoch();
        let mut total = self.base_index.struck(&probe.plates, &probe.lines);
        total += dim_glyph_struck_lines(&dim.words(), &probe.lines, &self.sign_glyphs);
        if self.entries.len() > 1 {
            let query = probe.entry_bounds.padded(AROUND * SQRT_2);
            self.dim_grid
                .query(query, pos, &mut self.dim_stamps, epoch, |oi| {
                    if let Some(other) = self.entries.get(oi)
                        && overlaps(query, other.entry_bounds)
                    {
                        total += dim_struck_pair(probe, other);
                    }
                });
        }
        total
    }

    fn score(
        &mut self,
        pos: usize,
        dim: &Dim,
        probe: &DimEntry,
        (struck, cuts): (f64, f64),
        area: Box2,
    ) -> f64 {
        let epoch = self.next_epoch();
        let mut met = MET
            * self
                .static_segs
                .count_drawn_crosses(&probe.lines, &mut self.static_stamps, epoch);
        let mut tight_sum = 0.0;
        let cq = probe.entry_bounds;
        let tq = probe.tight_bounds.padded(tight_pad());
        let mq = cq.joined(tq);
        self.dim_grid
            .query(mq, pos, &mut self.dim_stamps, epoch, |oi| {
                if let Some(other) = self.entries.get(oi) {
                    if overlaps(cq, other.entry_bounds)
                        && dim_crosses_pair(&probe.lines, &other.lines) != 0
                    {
                        met += MET;
                    }
                    if overlaps(tq, other.entry_bounds) && tight_pair(probe, other) != 0 {
                        tight_sum += 9.0;
                    }
                }
            });
        let light = CUT * cuts
            + EDGE * cut_index(&probe.lines, &self.edge_segs)
            + long(&probe.lines) / LONG
            + PAST * past(dim, area);
        TEXT.mul_add(struck, CLOSE.mul_add(tight_sum, met) + light)
    }

    fn eval_candidate(
        &mut self,
        pos: usize,
        (far, own, center_hit, limit): (f64, &Dim, u8, f64),
        area: Box2,
        probe: &mut DimEntry,
    ) -> Option<f64> {
        probe.reload(own);
        let cand_struck = self.struck(pos, own, probe);
        let clear_center = center_hit != 0 && cand_struck < 1e-3 && far < 30.0;
        if TEXT.mul_add(cand_struck, far) >= limit && !clear_center {
            return None;
        }
        let cand_cuts = cut_index(&probe.lines, &self.lead_segs);
        let mut total = far + self.score(pos, own, probe, (cand_struck, cand_cuts), area);
        if clear_center {
            total -= 30.0;
        }
        (total < limit).then_some(total)
    }

    fn best_shift(
        &mut self,
        pos: usize,
        dim: &Dim,
        held: &[P2],
        (area, pitch): (Box2, f64),
        probe: &mut DimEntry,
    ) -> Option<Dim> {
        probe.reload(dim);
        let struck = self.struck(pos, dim, probe);
        let cuts = cut_index(&probe.lines, &self.lead_segs);
        if struck < 1e-3 && (dim.spot.is_some() || cuts < MANY) {
            return None;
        }
        let initial = self.score(pos, dim, probe, (struck, cuts), area);
        let center_hit = u8::from(struck > 1e-3 && struck < 0.5);
        let mut best: (f64, Option<Dim>) = (initial - 1e-9, None);
        for (far, mut own) in shifts(dim, (area, pitch)) {
            let far_limit = if center_hit != 0 {
                best.0 + 30.0
            } else {
                best.0
            };
            if far >= far_limit {
                continue;
            }
            if !own.bare && own.spot.is_none() {
                (own.a, own.b) = (hold(&own, held, own.a), hold(&own, held, own.b));
            }
            if let Some(total) =
                self.eval_candidate(pos, (far, &own, center_hit, best.0), area, probe)
            {
                best = (total, Some(own));
            }
        }
        best.1
    }

    fn update(&mut self, pos: usize, better: Dim) {
        let entry = DimEntry::from_dim(&better);
        self.dim_grid.remove(pos);
        self.dim_grid
            .insert(pos, entry.entry_bounds, entry.large_flag);
        if let Some(slot) = self.entries.get_mut(pos) {
            *slot = entry;
        }
        if let Some(slot) = self.dims.get_mut(pos) {
            *slot = better;
        }
    }
}

impl Desk {
    pub(super) fn new(items: Vec<Item>, mut labels: Vec<Label>) -> Self {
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
        let mut init_rules = Vec::new();
        for rule in &ground.rules {
            if rule.ink == Ink::Dim {
                push_seg(&mut init_rules, 0, rule.a, rule.b, 0);
            }
        }
        let rule_segs = SegIndex::build(init_rules);
        let mut extra_rules: Vec<Line> = Vec::new();
        let sign_glyphs = SignGlyphs::from_items(signs);
        for label in &mut self.labels {
            let before = ground.rules.len();
            if label.choices.len() > 1 {
                label.settle(&ground, &rule_segs, &extra_rules, &sign_glyphs);
            }
            label.items().iter().for_each(|item| ground.add(item));
            if let Some(added) = ground.rules.get(before..) {
                extra_rules.extend(
                    added
                        .iter()
                        .filter(|rule| rule.ink == Ink::Dim)
                        .map(|rule| (rule.a, rule.b)),
                );
            }
        }
    }

    fn shift(&mut self, signs: &[Item], (area, pitch): (Box2, f64)) {
        let Some(mut state) = ShiftState::from_desk(self, signs, area) else {
            return;
        };
        let held = spots(&self.items);
        let mut probe = DimEntry::empty();
        for pos in 0..state.indices.len() {
            let (Some(&index), Some(dim)) = (state.indices.get(pos), state.dims.get(pos).cloned())
            else {
                continue;
            };
            if let Some(better) = state.best_shift(pos, &dim, &held, (area, pitch), &mut probe) {
                if let Some(slot) = self.items.get_mut(index) {
                    *slot = Item::Dim(better.clone());
                }
                state.update(pos, better);
            }
        }
    }

    pub(super) fn either(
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

    pub(super) fn settle(mut self, room: (Box2, f64), number: Number<'_>) -> Vec<Item> {
        self.label(&[]);
        self.shift(&[], room);
        self.shift(&[], room);
        self.label(&[]);
        let mut best: Option<(f64, Self, Vec<Item>)> = None;
        loop {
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

#[cfg(test)]
#[path = "clear.test.rs"]
mod tests;
