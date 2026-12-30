use crate::ink::flat::{Box2, P2, bounds};
use crate::layout::marks::Frame;
use crate::ink::paper::Sheet;
use crate::layout::pack::{FitMode, Ghost, Pack, Packed};
use crate::layout::plan::{self, Cell, GAPS, Paper, arrange, arrange_scored};
use crate::layout::sheet::Note;
use crate::layout::table::block;
use crate::project::view::facing::Fold;

impl Pack<'_> {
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
            name: String::new(),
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
                    name: view.name.clone(),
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

    fn sized(
        &self,
        choices: &[(Paper, f64)],
        sheet: &Sheet,
        (fits, fixed): (bool, Option<f64>),
    ) -> Option<Note> {
        let name = &sheet.name;
        let size = choices.iter().find(|own| own.0.0 == *name).copied();
        let other = fixed.zip(size).filter(|_| fits && !self.asm).and_then(|(scale, (paper, _))| {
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
            (false, _) => {
                "the drawing is larger than the sheet; set cad.scale or cad.sheet".to_owned()
            }
            (true, None) => return None,
        };
        Some(Note(say))
    }

    pub(crate) fn settle(
        &self,
        choices: &[(Paper, f64)],
        fixed: Option<f64>,
    ) -> (Packed, Option<Note>) {
        let packed = self.lay(choices);
        if let Some((smaller, note)) = fixed
            .filter(|_| !packed.fits)
            .and_then(|scale| self.shrunk(&packed.sheet.name, scale))
        {
            return (smaller, Some(note));
        }
        let note = self.sized(choices, &packed.sheet, (packed.fits, fixed));
        (packed, note)
    }

    fn shrunk(&self, name: &str, scale: f64) -> Option<(Packed, Note)> {
        let paper = plan::paper(name)?;
        let smaller = plan::SCALES.into_iter().filter(|own| *own < scale - 1e-9);
        let packed = smaller
            .filter(|own| self.raw_fits(paper, *own))
            .map(|own| self.lay(&[(paper, own)]))
            .find(|packed| packed.fits)?;
        let note = format!(
            "{} does not fit the {name}, so the views are drawn at {}: write cad.scale = {}, or choose a larger cad.sheet",
            block::ratio(scale),
            block::ratio(packed.sheet.scale),
            packed.sheet.scale
        );
        Some((packed, Note(note)))
    }
}
