pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::grid::{Grid, Slot};
pub(crate) use crate::ink::norm::{GLYPH_ASC, GLYPH_DESC};
pub(crate) use crate::ink::paper::{Anchor, Item, Sign, TABLE, TITLE, Tag, Words, turned, wide};
use crate::layout::table::{Cell, LEADING, Laid, PAD, SMALL, SMALLER, TIGHT, Weight, tagged, wrap};

const PAD_Y: f64 = 1.55;
const MULTI_LEADING: f64 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Floor {
    Inside,
    Border,
}

fn pad_low(floor: Floor) -> f64 {
    if floor == Floor::Border { PAD_Y } else { TIGHT }
}

fn title_room(text: f64) -> (f64, f64) {
    let height = 1.2 * text;
    let below = GLYPH_DESC.mul_add(height, PAD_Y).max(text);
    (below, below + GLYPH_ASC.mul_add(height, PAD_Y))
}

fn stroke(ink: Ink, a: P2, b: P2) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(a, b),
    })
}

fn words(at: P2, text: &str, height: f64, anchor: Anchor) -> Words {
    Words {
        at,
        text: text.to_owned(),
        height,
        turn: 0.0,
        anchor,
        ink: Ink::Text,
    }
}

fn sums(sizes: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0];
    let mut at = 0.0;
    for size in sizes {
        at += size;
        out.push(at);
    }
    out
}

impl Laid {
    pub(crate) fn size(&self) -> (f64, f64) {
        let head = if self.title.is_some() {
            title_room(self.text).1
        } else {
            0.0
        };
        (
            self.columns.iter().sum(),
            self.rows.iter().sum::<f64>() + head,
        )
    }

    fn owner(&self, row: Option<usize>, column: Option<usize>) -> usize {
        row.zip(column)
            .and_then(|(row, column)| self.owners.get(row)?.get(column).copied())
            .unwrap_or(usize::MAX)
    }

    fn floor(&self, row: usize, down: usize) -> Floor {
        if row + down >= self.rows.len() {
            Floor::Border
        } else {
            Floor::Inside
        }
    }

    pub(crate) fn block(&self, low: P2, items: &mut Vec<Item>) {
        let mut parts = self.rules();
        let mut tags = Vec::new();
        for (it, (cell, area)) in self.placed.iter().zip(self.areas()) {
            let floor = self.floor(it.row, cell.down);
            let (lines, height) = self.written(cell, area, floor);
            for (index, words) in placed(cell, (&lines, height), area, floor)
                .into_iter()
                .enumerate()
            {
                match &cell.show {
                    Some(show) => cell.field(show, index, words, (&mut parts, &mut tags)),
                    None => parts.push(Item::Words(words)),
                }
            }
            parts.extend(self.halves(cell, area));
        }
        items.push(Item::Sign(Box::new(Sign {
            name: TITLE,
            at: low,
            turn: 0.0,
            parts,
            tags,
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        })));
        self.headed(low, items);
    }

    pub(crate) fn heavy(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    pub(crate) fn draw(&self, low: P2, items: &mut Vec<Item>) {
        let mut parts = self.rules();
        let mut slots = Vec::new();
        for (it, (cell, area)) in self.placed.iter().zip(self.areas()) {
            let floor = self.floor(it.row, cell.down);
            let (lines, height) = self.written(cell, area, floor);
            let words = placed(cell, (&lines, height), area, floor);
            parts.extend(words.into_iter().map(Item::Words));
            parts.extend(self.halves(cell, area));
            slots.push(Slot {
                row: it.row,
                column: it.column,
                down: cell.down,
                across: cell.across,
                text: cell.lines.join("\n"),
                height,
                anchor: cell.anchor,
            });
        }
        let whole = self.placed.iter().all(|it| it.cell.split.is_none());
        if whole && !slots.is_empty() {
            items.push(Item::Sign(Box::new(Sign {
                name: TABLE,
                at: low,
                turn: 0.0,
                parts,
                tags: Vec::new(),
                leads: Vec::new(),
                code: None,
                grid: Some(Grid {
                    columns: self.columns.clone(),
                    rows: self.rows.clone(),
                    text: self.text,
                    slots,
                }),
                layer: None,
            })));
        } else {
            items.extend(parts.iter().map(|part| turned(part, 0.0, low)));
        }
        self.headed(low, items);
    }

    fn headed(&self, low: P2, items: &mut Vec<Item>) {
        let Some(title) = &self.title else {
            return;
        };
        let full: f64 = self.columns.iter().sum();
        let deep: f64 = self.rows.iter().sum();
        let height = 1.2 * self.text;
        let (below, _) = title_room(self.text);
        let middle = P2::new(low.x + full / 2.0, low.y + deep + below);
        let half = wide(title, height) / 2.0;
        items.push(Item::Words(words(middle, title, height, Anchor::Middle)));
        let under = middle.shift(0.0, -1.0);
        items.push(stroke(
            Ink::Dim,
            under.shift(-half, 0.0),
            under.shift(half, 0.0),
        ));
    }

    fn rules(&self) -> Vec<Item> {
        let mut items = Vec::new();
        let xs = sums(&self.columns);
        let ys = sums(&self.rows);
        let deep = ys.last().copied().unwrap_or(0.0);
        let at = |x: f64, y: f64| P2::new(x, deep - y);
        let every = self.weight == Weight::Every;
        let columns = self.weight != Weight::Edge;
        let edge = |outer: bool| if outer { Ink::Frame } else { Ink::Dim };
        for (row, y) in ys.iter().enumerate() {
            let mut from: Option<f64> = None;
            for (column, x) in xs.iter().enumerate() {
                let above = self.owner(row.checked_sub(1), Some(column));
                let wall =
                    column < self.columns.len() && above != self.owner(Some(row), Some(column));
                if wall {
                    from = from.or(Some(*x));
                } else if let Some(start) = from.take() {
                    let head = self.weight == Weight::Columns && row + 1 == self.rows.len();
                    let outer = row == 0 || row == self.rows.len() || head || every;
                    items.push(stroke(edge(outer), at(start, *y), at(*x, *y)));
                }
            }
        }
        for (column, x) in xs.iter().enumerate() {
            let mut from: Option<f64> = None;
            for (row, y) in ys.iter().enumerate() {
                let left = self.owner(Some(row), column.checked_sub(1));
                let wall = row < self.rows.len() && left != self.owner(Some(row), Some(column));
                if wall {
                    from = from.or(Some(*y));
                } else if let Some(start) = from.take() {
                    let outer = column == 0 || column == self.columns.len() || columns;
                    items.push(stroke(edge(outer), at(*x, start), at(*x, *y)));
                }
            }
        }
        items
    }

    fn areas(&self) -> impl Iterator<Item = (&Cell, (P2, P2))> {
        let (xs, ys) = (sums(&self.columns), sums(&self.rows));
        let deep = ys.last().copied().unwrap_or(0.0);
        self.placed.iter().map(move |it| {
            let span = |sums: &[f64], first: usize, count: usize| {
                let pick = |index: usize| sums.get(index).copied().unwrap_or(0.0);
                (pick(first), pick(first + count))
            };
            let (left, right) = span(&xs, it.column, it.cell.across);
            let (top, bottom) = span(&ys, it.row, it.cell.down);
            let area = (P2::new(left, deep - bottom), P2::new(right, deep - top));
            (&it.cell, area)
        })
    }

    fn halves(&self, cell: &Cell, (low, high): (P2, P2)) -> Vec<Item> {
        let Some([upper, lower]) = &cell.split else {
            return Vec::new();
        };
        let height = cell.height.unwrap_or(self.text);
        let a = P2::new(high.x - PAD, high.y - PAD - height);
        let b = P2::new(low.x + PAD, low.y + PAD);
        vec![
            stroke(Ink::Dim, P2::new(low.x, high.y), P2::new(high.x, low.y)),
            Item::Words(words(a, upper, height, Anchor::Right)),
            Item::Words(words(b, lower, height, Anchor::Left)),
        ]
    }

    fn written(&self, cell: &Cell, (low, high): (P2, P2), floor: Floor) -> (Vec<String>, f64) {
        let height = cell.height.unwrap_or(self.text);
        if cell.split.is_some() {
            return (Vec::new(), height);
        }
        let room = high.x - low.x - 2.0 * PAD;
        let widest = |lines: &[String], height: f64| {
            let each = lines.iter().map(|line| wide(line, height));
            each.fold(0.0, f64::max)
        };
        let close = high.x - low.x - 2.0 * TIGHT;
        let least = height.min(SMALL);
        let fold = |height: f64, room: f64| (wrap(&cell.lines.join(" "), height, room), height);
        let broken = || {
            let parts = SMALLER.iter().map(|part| (height * part).max(least));
            let tries = parts.map(|height| fold(height, room));
            let mut tries = tries.chain([fold(least, close)]);
            let fits = |(lines, height): &(Vec<String>, f64)| {
                let tall = lines.iter().fold(0.0, |sum, _| sum + height * LEADING);
                widest(lines, *height) <= close && tall <= high.y - low.y
            };
            tries.find(fits).unwrap_or_else(|| fold(least, close))
        };
        let wide = widest(&cell.lines, height);
        let (lines, mut height) = if wide <= room {
            (cell.lines.clone(), height)
        } else if cell.wrap || wide * least / height > close {
            broken()
        } else {
            (cell.lines.clone(), (height * room / wide).max(least))
        };
        let actual = widest(&lines, height);
        if close > 0.0 && actual > close {
            height *= close / actual;
        }
        let avail = high.y - low.y - pad_low(floor) - TIGHT;
        if lines.len() >= 2 {
            let extra = f64::from(u32::try_from(lines.len() - 1).unwrap_or(u32::MAX));
            let ink = extra.mul_add(MULTI_LEADING, GLYPH_ASC + GLYPH_DESC) * height;
            if avail > 0.0 && ink > avail {
                height *= avail / ink;
            }
            return (lines, height);
        }
        let full = (GLYPH_ASC + GLYPH_DESC) * height;
        let tall = if floor == Floor::Border {
            (1.0 + GLYPH_DESC) * height
        } else {
            height * LEADING
        };
        if floor == Floor::Border {
            if high.y - low.y >= full + PAD_Y && avail > 0.0 && tall > avail {
                height *= avail / tall;
            }
        } else if avail > 0.0 && tall > avail {
            height *= avail / tall;
        }
        (lines, height)
    }
}

fn placed(
    cell: &Cell,
    (lines, height): (&[String], f64),
    (low, high): (P2, P2),
    floor: Floor,
) -> Vec<Words> {
    let x = match cell.anchor {
        Anchor::Left => low.x + PAD,
        Anchor::Middle => f64::midpoint(low.x, high.x),
        Anchor::Right => high.x - PAD,
    };
    let step = height
        * if lines.len() >= 2 {
            MULTI_LEADING
        } else {
            LEADING
        };
    let below = lines.iter().skip(1).fold(0.0, |sum, _| sum + step);
    let mut y = if lines.len() >= 2 {
        let mid = f64::midpoint(low.y + pad_low(floor), high.y - TIGHT);
        mid + below / 2.0 - (GLYPH_ASC - GLYPH_DESC) * height / 2.0
    } else {
        let y = f64::midpoint(low.y, high.y) + below / 2.0 - height / 2.0;
        if floor == Floor::Border {
            let min_last = low.y + GLYPH_DESC.mul_add(height, PAD_Y);
            let lift = (min_last - (y - below)).max(0.0);
            let max_y = (high.y - GLYPH_ASC * height).max(y);
            (y + lift).min(max_y)
        } else {
            y
        }
    };
    let mut out = Vec::new();
    for line in lines {
        if !line.is_empty() || cell.show.is_some() {
            out.push(words(P2::new(x, y), line, height, cell.anchor));
        }
        y -= step;
    }
    out
}

impl Cell {
    fn field(
        &self,
        show: &str,
        index: usize,
        words: Words,
        (parts, tags): (&mut Vec<Item>, &mut Vec<Tag>),
    ) {
        let name = tagged(show, index);
        let rest = words
            .text
            .strip_prefix(self.head.as_str())
            .filter(|_| index == 0 && !self.head.is_empty())
            .map(|rest| rest.trim_start().to_owned());
        let Some(rest) = rest else {
            tags.push(Tag { name, words });
            return;
        };
        let long = wide(&words.text, words.height);
        let start = match words.anchor {
            Anchor::Left => words.at,
            Anchor::Middle => words.at.shift(-long / 2.0, 0.0),
            Anchor::Right => words.at.shift(-long, 0.0),
        };
        let head = Words {
            at: start,
            text: self.head.clone(),
            anchor: Anchor::Left,
            ..words
        };
        let by = wide(&self.head, words.height) + wide(" ", words.height);
        tags.push(Tag {
            name,
            words: Words {
                at: start.shift(by, 0.0),
                text: rest,
                anchor: Anchor::Left,
                ..words
            },
        });
        parts.push(Item::Words(head));
    }
}
