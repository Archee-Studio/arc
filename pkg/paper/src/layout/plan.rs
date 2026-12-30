mod place;
mod space;

use std::sync::Arc;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke, bounds};
pub(crate) use crate::ink::norm::{GLYPH_ASC, GLYPH_DESC};
pub(crate) use crate::ink::paper::{ARROW, Anchor, Item, Sheet, TEXT, turned, wide};
pub(crate) use crate::layout::rules::standard::{Look, Margins};
pub(crate) use crate::project::view::facing::Fold;
pub(crate) use crate::project::view::side::{Block, Span};
pub(crate) use crate::project::view::sight::Trace;

pub(crate) const SCALES: [f64; 13] = [
    10.0, 5.0, 2.0, 1.0, 0.5, 0.4, 0.25, 0.2, 0.1, 0.05, 0.02, 0.01, 0.005,
];

pub(crate) const SHEETS: [(&str, f64, f64); 6] = [
    ("A4", 297.0, 210.0),
    ("A3", 420.0, 297.0),
    ("A2", 594.0, 420.0),
    ("A1", 841.0, 594.0),
    ("A0", 1189.0, 841.0),
    ("2A0", 1682.0, 1189.0),
];

const INCH: [(&str, f64, f64); 5] = [
    ("ANSI A", 279.4, 215.9),
    ("ANSI B", 431.8, 279.4),
    ("ANSI C", 558.8, 431.8),
    ("ANSI D", 863.6, 558.8),
    ("ANSI E", 1117.6, 863.6),
];

const AIRY: f64 = 60.0;
const AIR: [f64; 3] = [1.0, 0.6, 0.3];
pub(crate) const GAPS: [f64; 2] = [14.0, 5.0];
const NEAR: f64 = 3.0;
const OUTER_PAD: f64 = 5.0;
const BOM_GAP: f64 = 10.0;
const STEP: f64 = 4.0;

pub(crate) type Paper = (&'static str, f64, f64);

use crate::layout::plan::place::{apart, corners, drawings, float, folded, origins, spot, within};
pub(crate) use crate::layout::plan::space::space_rows;

#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub(crate) name: String,
    pub(crate) at: (i32, i32),
    pub(crate) fold: Option<Fold>,
    pub(crate) area: Box2,
    pub(crate) items: Vec<Item>,
    pub(crate) shades: Vec<[f32; 3]>,
    pub(crate) parts: Vec<Trace>,
    pub(crate) axes: Vec<Trace>,
    pub(crate) faces: Vec<(Arc<str>, P2)>,
    pub(crate) spare: Vec<Cell>,
}

pub(crate) fn choices_for(
    scale: Option<f64>,
    sheet: Option<&str>,
    units: crate::layout::rules::standard::UnitSystem,
) -> Vec<(Paper, f64)> {
    let (primary, extra) = if units == crate::layout::rules::standard::UnitSystem::Imperial {
        (INCH.as_slice(), SHEETS.as_slice())
    } else {
        (SHEETS.as_slice(), INCH.as_slice())
    };
    let papers: Vec<Paper> = primary
        .iter()
        .copied()
        .chain(extra.iter().copied().filter(|_| sheet.is_some()))
        .filter(|(name, ..)| sheet.is_none_or(|wanted| wanted == *name))
        .collect();
    if let Some(scale) = scale {
        return papers.into_iter().map(|paper| (paper, scale)).collect();
    }
    if sheet.is_some() {
        return papers
            .into_iter()
            .flat_map(|paper| SCALES.map(|scale| (paper, scale)))
            .collect();
    }
    let mut out = Vec::new();
    for scale in SCALES {
        for paper in papers.iter().filter(|(name, ..)| match *name {
            "2A0" => false,
            "A0" | "A1" | "A2" | "ANSI D" | "ANSI E" => scale <= 0.5,
            _ => true,
        }) {
            out.push((*paper, scale));
        }
    }
    if let Some(two_a0) = papers.iter().copied().find(|(name, ..)| *name == "2A0") {
        out.extend(
            SCALES
                .into_iter()
                .filter(|scale| *scale <= 0.5)
                .map(|scale| (two_a0, scale)),
        );
    }
    out
}

pub(crate) fn paper(name: &str) -> Option<Paper> {
    SHEETS.into_iter().chain(INCH).find(|own| own.0 == name)
}

pub(crate) fn layouts(ats: &[(i32, i32)]) -> Vec<Vec<(i32, i32)>> {
    let loose: Vec<usize> = (0..ats.len())
        .filter(|index| {
            ats.get(*index)
                .is_some_and(|at| at.0 == 0 && at.1.abs() >= 2)
        })
        .collect();
    let first = ats.iter().map(|at| at.1).min().unwrap_or(0);
    let mut out = vec![ats.to_vec()];
    for row in [1, -1] {
        for stay in (0..loose.len()).rev() {
            let mut next = ats.to_vec();
            for index in loose.iter().skip(stay) {
                let free = (first..).find(|column| !next.contains(&(row, *column)));
                if let (Some(column), Some(at)) = (free, next.get_mut(*index)) {
                    *at = (row, column);
                }
            }
            if !out.contains(&next) {
                out.push(next);
            }
        }
    }
    out
}

pub(crate) fn other(scale: f64, fits: &dyn Fn(f64) -> bool) -> Option<f64> {
    let near = |own: f64| (own / scale - 1.0).abs() < 1e-6;
    let larger = SCALES.into_iter().rev().filter(|own| *own > scale);
    if fits(scale) {
        larger
            .filter(|own| !near(*own))
            .take_while(|own| fits(*own))
            .last()
    } else {
        SCALES
            .into_iter()
            .filter(|own| *own < scale && !near(*own))
            .find(|own| fits(*own))
    }
}

pub(crate) fn extent(items: &[Item]) -> Option<Box2> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(stroke) => bounds(std::slice::from_ref(stroke)),
            Item::Words(words) => Some(span(words)),
            Item::Dim(dim) => {
                let ends = dim.lines();
                let words = span(&dim.words());
                Box2::around(ends.into_iter().flat_map(|(a, b)| [a, b])).map(|b| b.joined(words))
            }
            Item::Hatch(_) => None,
            Item::Angle(angle) => extent(&angle.parts()),
            Item::Radius(radius) => extent(&radius.parts()),
            Item::Arrow { tip, from } => Box2::around([*tip, *from]),
            Item::Lead(lead) => Box2::around(lead.points.iter().copied()),
            Item::Fill(points) => Box2::around(points.iter().copied()),
            Item::Shade { points, .. } => Box2::around(points.iter().copied()),
            Item::Sign(sign) => extent(&sign.placed()),
        })
        .reduce(Box2::joined)
}

pub(crate) fn span(words: &crate::ink::paper::Words) -> Box2 {
    let width = wide(&words.text, words.height);
    let start = match words.anchor {
        Anchor::Left => 0.0,
        Anchor::Middle => -width / 2.0,
        Anchor::Right => -width,
    };
    let way = P2::new(words.turn.cos(), words.turn.sin());
    let a = words.at.along(way, start);
    let b = a.along(way, width);
    let up = way.left();
    let (raw_low, raw_high) = words.tall();
    let (low, high) = if words.text.contains(crate::ink::paper::STACK) {
        (
            raw_low - GLYPH_DESC * 0.6 * words.height,
            raw_high + (GLYPH_ASC - 1.0) * 0.6 * words.height,
        )
    } else {
        (-GLYPH_DESC * words.height, GLYPH_ASC * words.height)
    };
    let edges = [low, high].map(|by| [a.along(up, by), b.along(up, by)]);
    Box2::around(edges.into_iter().flatten()).unwrap_or(Box2 { low: a, high: b })
}

pub(crate) fn arrange(
    cells: &[Cell],
    spec: (f64, f64),
    frame: Option<(Paper, Vec<Block>)>,
    margins: Margins,
) -> (Sheet, bool) {
    let (sheet, fits, _) = arrange_scored(cells, spec, frame, margins);
    (sheet, fits)
}

pub(crate) fn arrange_scored(
    cells: &[Cell],
    (scale, gap): (f64, f64),
    frame: Option<(Paper, Vec<Block>)>,
    margins: Margins,
) -> (Sheet, bool, f64) {
    let Some((paper, blocks)) = frame else {
        return arranged(cells, (scale, (gap, gap)), None, margins);
    };
    let made = arranged(cells, (scale, (gap, gap)), Some((paper, blocks.clone())), margins);
    if !made.1 {
        return made;
    }
    let fixed = |cell: &&Cell| cell.spare.is_empty() && !matches!(cell.fold, Some(Fold::Along(..)));
    let span = |pick: &dyn Fn(&Cell) -> (i32, f64, f64), room: f64| {
        let own: Vec<_> = cells.iter().filter(fixed).map(pick).collect();
        let (lines, long) = origins(&own, gap);
        let count = lines.iter().fold(0.0, |sum: f64, _| sum + 1.0);
        ((room - long - 2.0 * gap) / (count + 1.0)).clamp(0.0, AIRY)
    };
    let (_, wide, high) = paper;
    let across = span(
        &|cell| (cell.at.1, cell.area.low.x, cell.area.high.x),
        wide - margins.left - margins.right,
    );
    let upward = span(
        &|cell| (-cell.at.0, cell.area.low.y, cell.area.high.y),
        high - margins.bottom - margins.top,
    );
    let wider = AIR.into_iter().filter(|_| across.max(upward) > 1.0).map(|share| {
        let gaps = (share.mul_add(across, gap), share.mul_add(upward, gap));
        arranged(cells, (scale, gaps), Some((paper, blocks.clone())), margins)
    });
    let mut wider = wider.filter(|made| made.1);
    wider.next().unwrap_or(made)
}

fn arranged(
    cells: &[Cell],
    (scale, (gap, row)): (f64, (f64, f64)),
    frame: Option<(Paper, Vec<Block>)>,
    margins: Margins,
) -> (Sheet, bool, f64) {
    let framed = frame.is_some();
    let loose = |cell: &Cell| framed && !cell.spare.is_empty();
    let folds = |cell: &&Cell| matches!(cell.fold, Some(Fold::Along(..))) || loose(cell);
    let across: Vec<_> = cells
        .iter()
        .filter(|cell| !folds(cell))
        .map(|cell| (cell.at.1, cell.area.low.x, cell.area.high.x))
        .collect();
    let upward: Vec<_> = cells
        .iter()
        .filter(|cell| !folds(cell))
        .map(|cell| (-cell.at.0, cell.area.low.y, cell.area.high.y))
        .collect();
    let (columns, width) = origins(&across, gap);
    let (lines, height) = origins(&upward, row);
    let find = |list: &[(i32, f64)], key: i32| {
        list.iter()
            .find(|(known, _)| *known == key)
            .map_or(0.0, |(_, at)| *at)
    };
    let mut places: Vec<P2> = cells
        .iter()
        .map(|cell| P2::new(find(&columns, cell.at.1), find(&lines, -cell.at.0)))
        .collect();
    let (width, height) = folded(cells, &mut places, (width, height, gap));
    let free = (
        "free",
        width + margins.left + margins.right,
        height + margins.bottom + margins.top,
    );
    let (name, wide, high) = frame.as_ref().map_or(free, |(paper, _)| *paper);
    let mut border = Vec::new();
    let mut start = P2::new(margins.left, margins.bottom);
    let mut fits = true;
    let mut loss = 0.0;
    let mut floats: Vec<Option<(usize, P2)>> = vec![None; cells.len()];
    if let Some((_, blocks)) = frame {
        let (outer, inner): (Vec<_>, Vec<_>) = blocks
            .into_iter()
            .partition(|block| block.span == Span::Outer);
        let left = outer
            .iter()
            .map(|block| block.area.low.x)
            .fold(margins.left, f64::max);
        let inner_margins = Margins { left, ..margins };
        let areas: Vec<Box2> = cells
            .iter()
            .zip(&places)
            .filter(|(cell, _)| !loose(cell))
            .map(|(cell, by)| Box2 {
                low: cell.area.low.shift(by.x, by.y),
                high: cell.area.high.shift(by.x, by.y),
            })
            .collect();
        let (found, placed, found_loss) = spot(&areas, &inner, (wide, high), inner_margins);
        let inside = inner
            .iter()
            .all(|block| within(block.area, (wide, high), inner_margins));
        fits = placed && inside && apart(&inner);
        loss = found_loss;
        start = found;
        let room = Box2 {
            low: P2::new(left, margins.bottom),
            high: P2::new(wide - margins.right, high - margins.top),
        };
        let fixed: Vec<Box2> = inner.iter().map(|block| block.area).collect();
        for (cell, slot) in cells.iter().zip(&mut floats) {
            if !loose(cell) {
                continue;
            }
            if !fits {
                loss += 1.0;
                continue;
            }
            let starts = corners(&areas, &inner, room, found);
            let found = cell.spare.iter().enumerate().find_map(|(index, own)| {
                starts.iter().find_map(|by| {
                    let mut taken = fixed.clone();
                    taken.extend(areas.iter().map(|area| Box2 {
                        low: area.low.shift(by.x, by.y),
                        high: area.high.shift(by.x, by.y),
                    }));
                    float(own.area, &taken, room).map(|at| (index, at, *by))
                })
            });
            if let Some((index, at, by)) = found {
                *slot = Some((index, at));
                start = by;
            } else {
                fits = false;
                loss += 1.0;
            }
        }
        for block in inner.into_iter().chain(outer) {
            border.extend(block.items);
        }
        let (a, b) = (
            P2::new(left, margins.bottom),
            P2::new(wide - margins.right, high - margins.top),
        );
        let corners = [a, P2::new(b.x, a.y), b, P2::new(a.x, b.y)];
        for (p, q) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            border.push(Item::Stroke(Stroke {
                ink: Ink::Frame,
                path: Path2::Line(*p, *q),
            }));
        }
    }
    let mut items = Vec::new();
    let mut shades = Vec::new();
    let mut parts = Vec::new();
    let mut views = Vec::new();
    for ((cell, by), slot) in cells.iter().zip(places).zip(floats) {
        let placed = slot.and_then(|(index, at)| Some((cell.spare.get(index)?, at)));
        let (cell, by) = placed.unwrap_or_else(|| (cell, start.shift(by.x, by.y)));
        parts.extend(drawings(cell, by));
        views.push((
            cell.name.clone(),
            [
                cell.area.low.x + by.x,
                cell.area.low.y + by.y,
                cell.area.high.x + by.x,
                cell.area.high.y + by.y,
            ],
        ));
        items.extend(cell.items.iter().map(|item| turned(item, 0.0, by)));
        shades.extend_from_slice(&cell.shades);
    }
    let mut look = Look::usual();
    look.margins = margins;
    look.set_shade_tints(shades);
    let sheet = Sheet {
        name: name.to_owned(),
        width: wide,
        height: high,
        scale,
        text: TEXT,
        arrow: ARROW,
        items,
        frame: border,
        told: Vec::new(),
        owed: Vec::new(),
        source: None,
        look,
        parts,
        views,
    };
    (sheet, fits, loss)
}
