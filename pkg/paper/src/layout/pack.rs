mod picture;

pub(crate) use crate::ink::flat::{Box2, Ink, P2, bounds};
pub(crate) use crate::ink::paper::{Anchor, Item, Sheet};
use crate::layout::draw::{Pen, drawn};
use crate::layout::plan;
use crate::layout::plan::{Cell, GAPS, Paper, SCALES, arrange, arrange_scored};
use crate::layout::sheet::Note;
use crate::layout::sheet::View;
use crate::layout::marks::{Frame, Style, Written};
pub(crate) use crate::project::part::ring::Form;
pub(crate) use crate::layout::rules::standard::Margins;
pub(crate) use crate::layout::rules::tongue::Tongue;
use crate::layout::table::block;
pub(crate) use crate::layout::table::block::{Count, RingMemo, Tag};
pub(crate) use crate::project::view::camera::Camera;
pub(crate) use crate::project::view::facing::Fold;
pub(crate) use crate::project::view::share::share_lpt;
pub(crate) use crate::project::view::side::{Beside, Front, Span};
use arc_kernel::solid::Box3;

pub(crate) struct Pack<'p> {
    pub(crate) views: &'p [View],
    pub(crate) tags: &'p [Vec<Tag>],
    pub(crate) front: Option<&'p Front<'p>>,
    pub(crate) margins: Margins,
    pub(crate) written: &'p Written,
    pub(crate) style: Style,
    pub(crate) turn: f64,
    pub(crate) rows: &'p [f64],
    pub(crate) form: Form,
    pub(crate) tongue: Tongue,
    pub(crate) count: &'p Count,
    pub(crate) asm: bool,
    pub(crate) rings: &'p RingMemo,
    pub(crate) fills: Option<&'p crate::project::view::level::FillSet<'p>>,
}

pub(crate) struct Packed {
    pub(crate) sheet: Sheet,
    pub(crate) fits: bool,
    pub(crate) wrong: Vec<String>,
    pub(crate) order: Vec<usize>,
    cells: Vec<Cell>,
}

#[derive(Clone, Copy)]
pub(crate) enum Room {
    At(Paper, f64),
    Under(f64),
}

pub(crate) struct Ghost {
    pub(crate) camera: Camera,
    pub(crate) cell: (i32, i32),
    pub(crate) reach: Box3,
}

const ALONG: [f64; 3] = [48.0, 80.0, 120.0];
const SHRINK: [f64; 4] = [1.0, 0.8, 0.65, 0.5];

type Made = (Cell, Vec<String>);
type Placed<'p> = (Vec<Cell>, Vec<usize>, Option<Front<'p>>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum FitMode {
    Full,
    TightOnly,
}

impl Pack<'_> {
    fn frame(&self, view: &View, scale: f64) -> Frame {
        Frame {
            camera: view.camera,
            scale: view.scale.unwrap_or(scale),
            turn: self.turn,
        }
    }

    fn roomy(&self, (_, wide, high): Paper, scale: f64) -> bool {
        self.views.iter().all(|view| {
            let strokes = self.frame(view, scale).strokes(&view.strokes);
            bounds(&strokes)
                .is_none_or(|own| own.high.x - own.low.x < wide && own.high.y - own.low.y < high)
        })
    }

    fn cell(&self, index: usize, scale: f64, (row, form): (f64, Form)) -> Option<Made> {
        let view = self.views.get(index)?;
        let pen = Pen {
            style: self.style.squeezed(row),
            written: self.written,
            form,
            tongue: self.tongue,
            asm: self.asm,
            rings: self.rings,
            fills: self.fills,
        };
        let tags = self.tags.get(index).map_or(&[][..], Vec::as_slice);
        let mut lost = Vec::new();
        let mut cell = drawn(view, &self.frame(view, scale), &pen, tags, &mut lost);
        if view.name == "iso" && view.scale.is_none() && self.views.len() > 1 {
            let most = self.picture(index, scale);
            cell.spare = SHRINK
                .map(|by| {
                    let by = by * most;
                    let frame = self.frame(view, scale * by);
                    drawn(view, &frame, &pen, tags, &mut Vec::new())
                })
                .to_vec();
        }
        let redundant = view
            .title
            .as_deref()
            .filter(|_| {
                view.name.starts_with("partial ")
                    && view.scale.is_some_and(|s| (s - scale).abs() <= 1e-6)
            })
            .map(|title| self.tongue.say(title));
        if let Some(title) = redundant {
            cell.items.retain(|item| {
                !matches!(
                    item,
                    Item::Words(words)
                        if words.ink == Ink::Text
                            && words.anchor == Anchor::Middle
                            && (words.height - 5.0).abs() < 1e-6
                            && words.text == title
                )
            });
            if let Some(area) = plan::extent(&cell.items) {
                cell.area = area;
            }
        }
        Some((cell, lost))
    }

    fn cells(&self, scale: f64, look: (f64, Form)) -> Vec<Made> {
        let all: Vec<usize> = (0..self.views.len()).collect();
        let made = share_lpt(
            &all,
            |&index| {
                self.views
                    .get(index)
                    .map_or(0, |view| view.strokes.len() + view.sizes.len() * 16)
            },
            |index| self.cell(*index, scale, look),
        );
        made.into_iter().flatten().collect()
    }

    fn tall(&self, (_, wide, _): Paper) -> f64 {
        let rule = self.form.rule;
        if wide > rule.under {
            rule.size
        } else {
            rule.small
        }
    }

    fn placed(&self, cells: &[Cell], ats: &[(i32, i32)]) -> Placed<'_> {
        let mut cells = cells.to_vec();
        for (cell, at) in cells.iter_mut().zip(ats) {
            cell.at = *at;
        }
        let order = block::renumber(&mut cells, self.count);
        let front = self.front.map(|front| {
            let rows = order.iter().filter_map(|old| front.rows.get(*old));
            Front {
                rows: rows.cloned().collect(),
                ..*front
            }
        });
        (cells, order, front)
    }

    fn sheet(
        &self,
        (scale, gap): (f64, f64),
        made: Vec<Made>,
        papers: impl Iterator<Item = Paper>,
    ) -> Option<Packed> {
        let (all, lost): (Vec<Cell>, Vec<Vec<String>>) = made.into_iter().unzip();
        let ats: Vec<(i32, i32)> = all.iter().map(|cell| cell.at).collect();
        let layouts = plan::layouts(&ats);
        let mut tried: Vec<Option<Placed<'_>>> = layouts.iter().map(|_| None).collect();
        let mut last: Option<(Packed, f64)> = None;
        'paper: for size in papers {
            for (index, (ats, slot)) in layouts.iter().zip(&mut tried).enumerate() {
                let (cells, order, front) = slot.get_or_insert_with(|| self.placed(&all, ats));
                let mut wrong = Vec::new();
                let (mut sheet, fits, loss) = if let Some(front) = front.as_ref() {
                    let blocks = front.blocks_with(size, scale, Beside::AboveBom, &mut wrong);
                    let multi_bom = blocks.iter().filter(|b| b.span == Span::Bom).count() > 1;
                    let primary =
                        arrange_scored(cells, (scale, gap), Some((size, blocks)), self.margins);
                    let left = multi_bom.then_some(Beside::Left);
                    let along = ALONG.map(|most| Some(Beside::Along(most)));
                    let others = std::iter::once(left).chain(along).flatten();
                    let mut best = primary;
                    for beside in others {
                        if best.1 {
                            break;
                        }
                        let mut alt_wrong = Vec::new();
                        let blocks = front.blocks_with(size, scale, beside, &mut alt_wrong);
                        let alt =
                            arrange_scored(cells, (scale, gap), Some((size, blocks)), self.margins);
                        if alt.1 || (beside == Beside::Left && alt.2 + 1e-6 < best.2) {
                            wrong = alt_wrong;
                            best = alt;
                        }
                    }
                    best
                } else {
                    arrange_scored(cells, (scale, gap), None, self.margins)
                };
                (sheet.text, sheet.arrow) = (self.style.text, self.style.arrow);
                if fits
                    || index == 0
                    || last
                        .as_ref()
                        .is_none_or(|(prev, prev_loss)| !prev.fits && loss + 1e-6 < *prev_loss)
                {
                    last = Some((
                        Packed {
                            sheet,
                            fits,
                            wrong,
                            order: order.clone(),
                            cells: cells.clone(),
                        },
                        loss,
                    ));
                }
                if fits {
                    break 'paper;
                }
            }
        }
        last.map(|(mut packed, _)| {
            if packed.fits {
                packed.wrong.extend(lost.into_iter().flatten());
            }
            packed
        })
    }

    fn closer<P: Iterator<Item = Paper>>(
        &self,
        scale: f64,
        form: Form,
        papers: &dyn Fn() -> P,
        mode: FitMode,
    ) -> Option<Packed> {
        let fit = |cells: &[Made]| {
            let mut last = None;
            for gap in GAPS {
                last = self.sheet((scale, gap), cells.to_vec(), papers());
                if last.as_ref().is_some_and(|found| found.fits) {
                    break;
                }
            }
            last
        };
        let (first, rest) = self.rows.split_first()?;
        let (close, middle) = match rest.split_last() {
            Some((close, middle)) => (Some(close), middle),
            None => (None, rest),
        };
        let wide = self.cells(scale, (*first, form));
        let mut best = fit(&wide);
        let Some(close) = close.filter(|_| !best.as_ref().is_some_and(|own| own.fits)) else {
            return best;
        };
        let mut cells = self.cells(scale, (*close, form));
        best = fit(&cells);
        if mode == FitMode::TightOnly || !best.as_ref().is_some_and(|own| own.fits) {
            return best;
        }
        for index in 0..cells.len() {
            let wide = wide.get(index).cloned();
            let tries = std::iter::once_with(|| wide).chain(
                middle
                    .iter()
                    .map(|row| self.cell(index, scale, (*row, form))),
            );
            for own in tries.flatten() {
                let mut next = cells.clone();
                if let Some(slot) = next.get_mut(index) {
                    *slot = own;
                }
                let found = fit(&next);
                if found.as_ref().is_some_and(|own| own.fits) {
                    (best, cells) = (found, next);
                    break;
                }
            }
        }
        best
    }

    pub(crate) fn lay(&self, choices: &[(Paper, f64)]) -> Packed {
        self.lay_inner(choices, FitMode::Full)
    }

    fn lay_inner(&self, choices: &[(Paper, f64)], mode: FitMode) -> Packed {
        let mut last = None;
        let groups = || choices.chunk_by(|a, b| (a.1 - b.1).abs() < 1e-12);
        let count = groups().count();
        'found: for (index, group) in groups().enumerate() {
            let usual = || {
                group
                    .iter()
                    .filter(|(size, scale)| self.roomy(*size, *scale))
            };
            let mut sizes: Vec<&(Paper, f64)> = usual().collect();
            if sizes.is_empty() && index + 1 == count {
                sizes = group.iter().collect();
            }
            let Some((_, scale)) = sizes.first() else {
                continue;
            };
            let scale = *scale;
            let tall = |(size, _): &(Paper, f64)| self.form.tall(self.tall(*size));
            for part in sizes.chunks(1) {
                let Some(form) = part.first().map(|first| tall(first)) else {
                    continue;
                };
                let papers = || part.iter().map(|(size, _)| *size);
                let better = |a: Option<Packed>, b: Option<Packed>| match (a, b) {
                    (Some(a), _) if a.fits => Some(a),
                    (_, Some(b)) if b.fits => Some(b),
                    (Some(a), Some(b)) => {
                        let over = |p: &Packed| {
                            let m = p.sheet.look.margins;
                            plan::extent(&p.sheet.items).map_or(0.0, |box2| {
                                (m.left - box2.low.x).max(0.0)
                                    + (box2.high.x - (p.sheet.width - m.right)).max(0.0)
                                    + (m.bottom - box2.low.y).max(0.0)
                                    + (box2.high.y - (p.sheet.height - m.top)).max(0.0)
                            })
                        };
                        if over(&b) + 0.5 < over(&a) {
                            Some(b)
                        } else {
                            Some(a)
                        }
                    }
                    (a, b) => a.or(b),
                };
                let fits = |made: &Option<Packed>| made.as_ref().is_some_and(|made| made.fits);
                let tried = || {
                    let mut made = self.closer(scale, form, &papers, mode);
                    for other in [form.narrow(), form.short()] {
                        if self.count.all > 0 && !fits(&made) {
                            made = better(made, self.closer(scale, other, &papers, mode));
                        }
                    }
                    made
                };
                let mut made = tried();
                if self.count.all > 0 && !fits(&made) {
                    let plain = self.rings.plainly(tried);
                    if fits(&plain) {
                        made = plain;
                    }
                }
                if made.as_ref().is_some_and(|made| made.fits) {
                    last = made;
                    break 'found;
                }
                last = made.or(last);
            }
        }
        last.unwrap_or_else(|| Packed {
            sheet: Sheet::blank(SCALES.first().copied().unwrap_or(1.0)),
            fits: false,
            wrong: Vec::new(),
            order: (0..self.count.all).collect(),
            cells: Vec::new(),
        })
    }

    pub(crate) fn room(&self, packed: &Packed, ghost: &Ghost) -> bool {
        let scale = packed.sheet.scale;
        let Some(paper) = plan::paper(&packed.sheet.name) else {
            return false;
        };
        let pads = self
            .views
            .iter()
            .zip(&packed.cells)
            .filter_map(|(view, cell)| {
                let raw = bounds(&self.frame(view, scale).strokes(&view.strokes))?;
                let low = P2::new(raw.low.x - cell.area.low.x, raw.low.y - cell.area.low.y);
                let high = P2::new(cell.area.high.x - raw.high.x, cell.area.high.y - raw.high.y);
                Some((low, high))
            });
        let most = |a: P2, b: P2| P2::new(a.x.max(b.x), a.y.max(b.y));
        let (low, high) = pads.fold((P2::default(), P2::default()), |(a, b), (c, d)| {
            (most(a, c), most(b, d))
        });
        let frame = Frame {
            camera: ghost.camera,
            scale,
            turn: self.turn,
        };
        let Some(raw) = Box2::around(ghost.reach.corners().map(|p| frame.flat(p))) else {
            return false;
        };
        let area = Box2 {
            low: P2::new(raw.low.x - low.x, raw.low.y - low.y),
            high: P2::new(raw.high.x + high.x, raw.high.y + high.y),
        };
        let mut cells = packed.cells.clone();
        let last = cells.iter().map(|cell| cell.at.1).max().unwrap_or(0);
        let taken = cells.iter().any(|cell| cell.at == ghost.cell);
        let at = if taken { (0, last + 1) } else { ghost.cell };
        let items = Vec::new();
        cells.push(Cell {
            at,
            fold: None,
            area,
            items,
            shades: Vec::new(),
            parts: Vec::new(),
            axes: Vec::new(),
            faces: Vec::new(),
            spare: Vec::new(),
        });
        let ats: Vec<(i32, i32)> = cells.iter().map(|cell| cell.at).collect();
        plan::layouts(&ats).iter().any(|ats| {
            let (cells, _, front) = self.placed(&cells, ats);
            GAPS.into_iter().any(|gap| {
                let mut wrong = Vec::new();
                let wanted = front
                    .as_ref()
                    .map(|front| (paper, front.blocks(paper, scale, &mut wrong)));
                arrange(&cells, (scale, gap), wanted, self.margins).1
            })
        })
    }

    fn raw_fits(&self, paper: Paper, scale: f64) -> bool {
        if self.front.is_none()
            || self
                .views
                .iter()
                .any(|v| matches!(v.fold, Some(Fold::Along(..))))
        {
            return true;
        }
        let empty = Box2 {
            low: P2::default(),
            high: P2::default(),
        };
        let cells: Vec<Cell> = self
            .views
            .iter()
            .filter(|view| view.name != "iso" || self.views.len() == 1)
            .map(|view| {
                let area = bounds(&self.frame(view, scale).strokes(&view.strokes)).unwrap_or(empty);
                Cell {
                    at: view.cell,
                    fold: view.fold,
                    area,
                    items: Vec::new(),
                    shades: Vec::new(),
                    parts: Vec::new(),
                    axes: Vec::new(),
                    faces: Vec::new(),
                    spare: Vec::new(),
                }
            })
            .collect();
        let min_gap = GAPS.into_iter().fold(f64::INFINITY, f64::min);
        let ats: Vec<(i32, i32)> = cells.iter().map(|c| c.at).collect();
        plan::layouts(&ats).iter().any(|layout| {
            let mut next = cells.clone();
            for (cell, at) in next.iter_mut().zip(layout) {
                cell.at = *at;
            }
            arrange_scored(
                &next,
                (scale, min_gap),
                Some((paper, Vec::new())),
                self.margins,
            )
            .1
        })
    }

    pub(crate) fn sized(
        &self,
        choices: &[(Paper, f64)],
        sheet: &Sheet,
        (fits, fixed): (bool, Option<f64>),
    ) -> Option<Note> {
        let name = &sheet.name;
        let size = choices.iter().find(|own| own.0.0 == *name).copied();
        let other = fixed.zip(size).and_then(|(scale, (paper, _))| {
            plan::other(scale, &|wanted| {
                if (wanted / scale - 1.0).abs() < 1e-6 {
                    fits
                } else {
                    self.raw_fits(paper, wanted)
                        && self.lay_inner(&[(paper, wanted)], FitMode::TightOnly).fits
                }
            })
        });
        let say = match (fits, fixed.zip(other)) {
            (true, Some((scale, other))) => format!(
                "{} leaves room on the {name}; {} fits it too: write cad.scale = {other}, or leave scale out",
                block::ratio(scale),
                block::ratio(other)
            ),
            (false, Some((_, other))) => format!(
                "the drawing is larger than the {name}; {} fits: write cad.scale = {other}, or leave scale out",
                block::ratio(other)
            ),
            (false, None) => {
                "the drawing is larger than the sheet; set cad.scale or cad.sheet".to_owned()
            }
            (true, None) => return None,
        };
        Some(Note(say))
    }
}
