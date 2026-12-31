pub(crate) use crate::ink::flat::{Box2, P2};
pub(crate) use crate::ink::paper::{Item, ROW, turned};
use crate::project::view::side::{Beside, Block, Span};

const GAP: f64 = 3.0;
const BOM_COL_GAP: f64 = 4.0;
const BOM_BOTTOM_PAD: f64 = 2.0;

pub(crate) struct Stack {
    pub(crate) inner: Box2,
    pub(crate) title: Option<Box2>,
    left: f64,
    bom_cols: Vec<(Box2, f64)>,
    beside: Beside,
    ends: [f64; 5],
    pub(crate) blocks: Vec<Block>,
    loose: Vec<((f64, f64), Vec<Item>)>,
}

impl Stack {
    pub(crate) const fn new(inner: Box2, beside: Beside) -> Self {
        Self {
            inner,
            title: None,
            left: f64::MAX,
            bom_cols: Vec::new(),
            beside,
            ends: [0.0; 5],
            blocks: Vec::new(),
            loose: Vec::new(),
        }
    }

    pub(crate) fn settle(&mut self) {
        let Beside::Along(most) = self.beside else {
            return;
        };
        let mut loose = std::mem::take(&mut self.loose);
        loose.sort_by(|a, b| b.0.0.total_cmp(&a.0.0));
        let low = self.inner.low;
        let title = self.title.map_or(self.inner.high.x, |title| title.low.x);
        let mut left = self.left.min(title);
        let mut columns: Vec<(f64, f64)> = Vec::new();
        for ((wide, high), items) in loose {
            let open = columns
                .iter_mut()
                .find(|(_, top)| *top + ROW + high <= low.y + most);
            let corner = if let Some((x, top)) = open {
                let corner = P2::new(*x, *top + ROW);
                *top = corner.y + high;
                corner
            } else {
                left -= ROW + wide;
                let corner = P2::new(left, low.y + ROW);
                columns.push((left, corner.y + high));
                corner
            };
            self.blocks.push(Block {
                area: Box2 {
                    low: corner,
                    high: corner.shift(wide, high),
                },
                items: items.iter().map(|item| turned(item, 0.0, corner)).collect(),
                span: Span::Inner,
            });
        }
    }

    fn clear(&self, cand: Box2) -> bool {
        self.blocks
            .iter()
            .filter(|b| b.span == Span::Inner)
            .all(|b| {
                cand.high.x <= b.area.low.x + 1e-6
                    || b.area.high.x <= cand.low.x + 1e-6
                    || cand.high.y <= b.area.low.y + 1e-6
                    || b.area.high.y <= cand.low.y + 1e-6
            })
    }

    fn above_bom(&mut self, (wide, high): (f64, f64)) -> Option<P2> {
        let Box2 { low, high: top } = self.inner;
        let first_extra = self.bom_cols.first().map(|(area, _)| area.high.x)?;
        let last = self.bom_cols.len().saturating_sub(1);
        let mut best: Option<(f64, usize, P2)> = None;
        for (index, (area, col_top)) in self.bom_cols.iter().enumerate() {
            let y = *col_top + ROW;
            let x = area.high.x - wide;
            let min_x = if index == last { low.x } else { area.low.x };
            let cand = Box2 {
                low: P2::new(x, y),
                high: P2::new(x + wide, y + high),
            };
            if y + high <= top.y
                && x >= min_x
                && self.clear(cand)
                && best.is_none_or(|(best_y, _, _)| y + high < best_y - 1e-6)
            {
                best = Some((y + high, index, cand.low));
            }
        }
        if let Some(title) = self.title {
            let y = title.high.y + self.ends.get(3).copied().unwrap_or(0.0) + ROW;
            let x = top.x - wide;
            let cand = Box2 {
                low: P2::new(x, y),
                high: P2::new(x + wide, y + high),
            };
            if y + high <= top.y
                && x >= first_extra + GAP
                && self.clear(cand)
                && best.is_none_or(|(best_y, _, _)| y + high < best_y - 1e-6)
            {
                best = Some((y + high, usize::MAX, cand.low));
            }
        }
        let (top_y, index, corner) = best?;
        if index == usize::MAX {
            if let Some(end) = self.ends.get_mut(3) {
                *end += ROW + high;
            }
        } else if let Some((_, col_top)) = self.bom_cols.get_mut(index) {
            *col_top = top_y;
        }
        Some(corner)
    }

    fn beside_title_cluster(&mut self, (wide, high): (f64, f64)) -> Option<P2> {
        let has_bom = self.blocks.iter().any(|b| b.span == Span::Bom);
        if !has_bom && self.ends[4] <= 0.0 {
            return None;
        }
        if wide < 60.0 || !(24.0..=140.0).contains(&high) {
            return None;
        }
        let Box2 { low, high: top } = self.inner;
        let title = self.title?;
        if self.beside == Beside::AboveBom
            && !self.bom_cols.is_empty()
            && let Some(at) = self.above_bom((wide, high))
        {
            return Some(at);
        }
        let end = self.ends[4];
        let gap = ROW;
        let anchor = self.left.min(title.low.x);
        let x = anchor - ROW - wide;
        let y = low.y + end + gap;
        let cand = Box2 {
            low: P2::new(x, y),
            high: P2::new(x + wide, y + high),
        };
        if x >= low.x && y + high <= top.y && self.clear(cand) {
            self.ends[4] += gap + high;
            return Some(cand.low);
        }
        None
    }

    pub(crate) fn put_bottom_beside(
        &mut self,
        (wide, high): (f64, f64),
        draw: impl Fn(P2, &mut Vec<Item>),
    ) -> bool {
        let Box2 { low, high: top } = self.inner;
        let Some(title) = self.title else {
            return false;
        };
        let end = self.ends[4];
        let anchor = self.left.min(title.low.x);
        let x = anchor - ROW - wide;
        let y = low.y + end;
        let cand = Box2 {
            low: P2::new(x, y),
            high: P2::new(x + wide, y + high),
        };
        if x < low.x || y + high > top.y || !self.clear(cand) {
            return false;
        }
        self.ends[4] += ROW + high;
        let mut items = Vec::new();
        draw(cand.low, &mut items);
        self.blocks.push(Block {
            area: cand,
            items,
            span: Span::Inner,
        });
        true
    }

    pub(crate) fn put(
        &mut self,
        place: usize,
        size: (f64, f64),
        draw: impl Fn(P2, &mut Vec<Item>),
    ) {
        self.asked((place, false), size, draw);
    }

    pub(crate) fn asked(
        &mut self,
        (place, corner): (usize, bool),
        (wide, high): (f64, f64),
        draw: impl Fn(P2, &mut Vec<Item>),
    ) {
        if place > 2 && matches!(self.beside, Beside::Along(_)) {
            let mut items = Vec::new();
            draw(P2::default(), &mut items);
            self.loose.push(((wide, high), items));
            return;
        }
        let Box2 { low, high: top } = self.inner;
        let end = self.ends.get(place).copied().unwrap_or(0.0);
        let gap = if place < 2 && end == 0.0 { 0.0 } else { ROW };
        let title = self.title.unwrap_or(Box2 {
            low: P2::new(top.x, low.y),
            high: P2::new(top.x, low.y),
        });
        let preferred = if place == 4 && self.beside == Beside::AboveBom {
            self.above_bom((wide, high))
        } else if place == 0 && !corner {
            self.beside_title_cluster((wide, high))
        } else {
            None
        };
        let corner = if let Some(at) = preferred {
            at
        } else {
            let at = match place {
                0 => P2::new(top.x - wide, top.y - end - gap - high),
                1 => P2::new(low.x, top.y - end - gap - high),
                2 => P2::new(low.x + ROW, low.y + end + gap),
                3 => P2::new(title.low.x.min(top.x - wide), title.high.y + end + gap),
                _ => P2::new(self.left.min(title.low.x) - ROW - wide, low.y + end + gap),
            };
            if let Some(end) = self.ends.get_mut(place) {
                *end += gap + high;
            }
            at
        };
        let mut items = Vec::new();
        draw(corner, &mut items);
        self.blocks.push(Block {
            area: Box2 {
                low: corner,
                high: corner.shift(wide, high),
            },
            items,
            span: Span::Inner,
        });
    }

    pub(crate) fn beside(&mut self, (wide, high): (f64, f64), draw: impl Fn(P2, &mut Vec<Item>)) {
        let low = (self.inner.low.y + BOM_BOTTOM_PAD)
            .min((self.inner.high.y - high).max(self.inner.low.y));
        let title = self.title.map_or(self.inner.high.x, |title| title.low.x);
        let anchor = self.left.min(title);
        let x = (anchor - BOM_COL_GAP - wide).max(self.inner.low.x);
        self.left = x;
        let corner = P2::new(x, low);
        let mut items = Vec::new();
        draw(corner, &mut items);
        let area = Box2 {
            low: corner,
            high: corner.shift(wide, high),
        };
        self.bom_cols.push((area, area.high.y));
        self.blocks.push(Block {
            area,
            items,
            span: Span::Bom,
        });
    }

    pub(crate) fn grow(
        &mut self,
        span: Span,
        (wide, high): (f64, f64),
        draw: impl Fn(P2, &mut Vec<Item>),
    ) {
        let Box2 { low, high: top } = self.inner;
        let base = self.title.map_or(low.y, |title| title.high.y);
        let corner = P2::new(top.x - wide, base);
        let area = Box2 {
            low: corner,
            high: corner.shift(wide, high),
        };
        let mut items = Vec::new();
        draw(corner, &mut items);
        self.blocks.push(Block { area, items, span });
        self.title = Some(self.title.map_or(area, |title| title.joined(area)));
    }
}
