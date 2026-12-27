mod picture;
mod tell;
mod thing;

use std::path::Path;

use arc_cad::{Ink, P2, Stroke};

use crate::Broken;
use crate::ink::{self, Drawing, Kind, Lead, Mark, Word};
use crate::plot::leaves;
use crate::ring::{Area, NEAR, Ring, area};
use crate::view::{self, View};
pub use tell::Row;
pub(crate) use tell::{ink, path, spot};
use thing::Body;
pub(crate) use thing::{Body as Form, Thing, level, scaled, short};

const TABLE: usize = 3;
const NICE: [f64; 10] = [1.0, 2.0, 2.5, 4.0, 5.0, 10.0, 20.0, 25.4, 50.0, 100.0];

fn near(a: f64, b: f64) -> bool {
    (a / b - 1.0).abs() < 0.01
}

#[derive(Debug)]
pub(crate) struct Seen {
    pub(crate) name: String,
    pub(crate) view: View,
    pub(crate) scale: f64,
    pub(crate) things: Vec<Thing>,
    pub(crate) table: bool,
}

#[derive(Debug)]
pub struct Page {
    pub(crate) file: String,
    pub(crate) drawing: Drawing,
    pub(crate) views: Vec<Seen>,
    pub(crate) scale: Option<f64>,
    pub(crate) words: Vec<Word>,
    pub(crate) leaves: Vec<String>,
}

pub(crate) fn stated(text: &str) -> Option<f64> {
    let text = text.replace(',', ".");
    let digit = |c: char| c.is_ascii_digit();
    let mut rest = text.as_str();
    if let Some((count, after)) = rest.split_once(['x', 'X', '\u{d7}'])
        && !count.trim().is_empty()
        && count.trim().chars().all(digit)
        && after.contains(digit)
    {
        rest = after;
    }
    let from = rest.find(digit)?;
    let rest = rest.get(from..)?;
    let end = rest.find(|c: char| !digit(c) && c != '.');
    let end = end.unwrap_or(rest.len());
    rest.get(..end)?.trim_end_matches('.').parse().ok()
}

fn common(ratios: &[f64]) -> Option<f64> {
    let count = |one: f64| ratios.iter().filter(|own| near(**own, one)).count();
    let best = ratios
        .iter()
        .copied()
        .max_by(|a, b| count(*a).cmp(&count(*b)).then(b.total_cmp(a)))?;
    let mut same: Vec<f64> = ratios
        .iter()
        .copied()
        .filter(|own| near(*own, best))
        .collect();
    same.sort_by(f64::total_cmp);
    let middle = same.get(same.len() / 2).copied()?;
    let nice = NICE.into_iter().flat_map(|k| [k, 1.0 / k]);
    Some(
        nice.min_by(|a, b| {
            (a / middle - 1.0)
                .abs()
                .total_cmp(&(b / middle - 1.0).abs())
        })
        .filter(|k| near(*k, middle))
        .unwrap_or(middle),
    )
}

fn ratios<'m>(marks: impl Iterator<Item = &'m Mark>) -> Vec<f64> {
    marks
        .filter(|mark| mark.kind != Kind::Angle && mark.value > 1e-6)
        .filter_map(|mark| Some(stated(&mark.text)? / mark.value))
        .filter(|ratio| *ratio > 0.0)
        .collect()
}

fn away(own: Area, p: P2) -> f64 {
    let gap = |low: f64, high: f64, at: f64| (low - at).max(at - high).max(0.0);
    gap(own.low.x, own.high.x, p.x).hypot(gap(own.low.y, own.high.y, p.y))
}

fn beside(words: &[Word], lead: &Lead) -> Option<(usize, f64)> {
    let real = words
        .iter()
        .enumerate()
        .filter(|(_, word)| !word.paper && !word.text.is_empty());
    let (index, _, word) = real
        .map(|(index, word)| {
            let far = word.at.to(lead.end).min(word.at.to(lead.knee));
            (index, far, word)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, far, word)| *far < 6.0 * word.height)?;
    let area = word.area();
    Some((index, away(area, lead.end).min(away(area, lead.knee))))
}

fn nearest(views: &[Seen], p: P2) -> Option<(usize, f64)> {
    views
        .iter()
        .enumerate()
        .map(|(index, seen)| (index, away(seen.view.area, p)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

pub(crate) fn table(view: &View, drawing: &Drawing) -> bool {
    let inside = |p: P2| view.area.holds(p);
    let words = drawing
        .words
        .iter()
        .filter(|word| !word.paper && !word.text.is_empty() && inside(word.at))
        .count();
    let square = |stroke: &Stroke| match &stroke.path {
        arc_cad::Path2::Line(a, b) => (a.x - b.x).abs() < NEAR || (a.y - b.y).abs() < NEAR,
        _ => false,
    };
    let ruled = view.strokes.iter().filter(|stroke| square(stroke)).count();
    let sized = drawing
        .marks
        .iter()
        .any(|mark| mark.spots.iter().all(|spot| away(view.area, *spot) < NEAR));
    words >= TABLE && !sized && 10 * ruled >= 8 * view.strokes.len()
}

impl Seen {
    pub(crate) fn local(&self, p: P2) -> P2 {
        let low = self.view.area.low;
        P2::new((p.x - low.x) * self.scale, (p.y - low.y) * self.scale)
    }

    pub(crate) fn wide(&self) -> f64 {
        self.view.area.wide() * self.scale
    }

    pub(crate) fn high(&self) -> f64 {
        self.view.area.high() * self.scale
    }

    pub(crate) fn outline(&self) -> Option<&Ring> {
        self.view.shapes.rings.get(self.view.outline()?)
    }
}

impl Page {
    pub fn open(path: &Path) -> Result<Self, Broken> {
        let page = Self::bare(path)?;
        if page.views.is_empty() {
            return Err(Broken::Empty {
                path: path.to_path_buf(),
                why: "the model space has no solid lines".to_owned(),
            });
        }
        Ok(page)
    }

    pub fn leaf(path: &Path, name: &str) -> Result<Self, String> {
        let doc = ink::open(path).map_err(|err| err.to_string())?;
        let leaves = leaves(&doc)?;
        let own = leaves
            .iter()
            .find(|leaf| leaf.name.eq_ignore_ascii_case(name));
        let Some(own) = own else {
            let names: Vec<&str> = leaves.iter().map(|leaf| leaf.name.as_str()).collect();
            let fix = if names.is_empty() {
                "leave out --layout: the file is one sheet".to_owned()
            } else {
                format!("use one of {}", names.join(", "))
            };
            return Err(format!(
                "{} has no sheet of its own named {name}\n    fix: {fix}\n",
                path.display()
            ));
        };
        Self::from_doc(path, &own.doc).map_err(|err| format!("{err}\n"))
    }

    #[must_use]
    pub fn leaves(&self) -> &[String] {
        &self.leaves
    }

    pub(crate) fn from_doc(path: &Path, doc: &acadrust::CadDocument) -> Result<Self, Broken> {
        let drawing = ink::sketch(doc);
        let page = Self::from_drawing(path, drawing);
        if page.views.is_empty() {
            return Err(Broken::Empty {
                path: path.to_path_buf(),
                why: "the model space has no solid lines".to_owned(),
            });
        }
        Ok(page)
    }

    pub fn open_page(path: &Path, page_index: usize) -> Result<Self, Broken> {
        let bytes = std::fs::read(path).map_err(|error| Broken::Unread {
            path: path.to_path_buf(),
            why: error.to_string(),
        })?;
        let drawing = crate::pdf::read_page(&bytes, page_index)?;
        let page = Self::from_drawing(path, drawing);
        if page.views.is_empty() {
            return Err(Broken::Empty {
                path: path.to_path_buf(),
                why: "the page has no solid lines".to_owned(),
            });
        }
        Ok(page)
    }

    pub(crate) fn bare(path: &Path) -> Result<Self, Broken> {
        if path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("pdf"))
        {
            return Ok(Self::from_drawing(path, crate::pdf::read(path)?));
        }
        let doc = ink::open(path)?;
        let mut page = Self::from_drawing(path, ink::sketch(&doc));
        let leaves = leaves(&doc).unwrap_or_default();
        page.leaves = leaves.into_iter().map(|leaf| leaf.name).collect();
        Ok(page)
    }

    fn from_drawing(path: &Path, mut drawing: Drawing) -> Self {
        let bends = std::mem::take(&mut drawing.bends);
        drawing.strokes.extend(bends);
        let scale = common(&ratios(drawing.marks.iter()));
        let mut views: Vec<Seen> = view::views(&drawing)
            .into_iter()
            .map(|view| Seen {
                name: String::new(),
                table: table(&view, &drawing),
                view,
                scale: scale.unwrap_or(1.0),
                things: Vec::new(),
            })
            .collect();
        views.sort_by_key(|seen| seen.table);
        let (mut plain, mut tables) = (0, 0);
        for seen in &mut views {
            let (word, count) = if seen.table {
                ("table", &mut tables)
            } else {
                ("view", &mut plain)
            };
            *count += 1;
            seen.name = format!("{word}{count}");
        }
        let mut page = Self {
            file: path.to_string_lossy().into_owned(),
            drawing,
            views,
            scale,
            words: Vec::new(),
            leaves: Vec::new(),
        };
        page.sort();
        page
    }

    fn owner(&self, spots: &[P2]) -> Option<usize> {
        let mut found: Vec<(usize, f64)> = self
            .views
            .iter()
            .enumerate()
            .map(|(index, seen)| {
                let far = spots.iter().map(|p| away(seen.view.area, *p));
                (index, far.fold(0.0, f64::max))
            })
            .collect();
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (index, far) = *found.first()?;
        let own = self.views.get(index)?.view.area;
        (far < 0.25 * own.wide().hypot(own.high())).then_some(index)
    }

    fn sort(&mut self) {
        let marks = self.drawing.marks.clone();
        let homes: Vec<Option<usize>> = marks.iter().map(|mark| self.owner(&mark.spots)).collect();
        for (index, seen) in self.views.iter_mut().enumerate() {
            let own = marks.iter().zip(&homes);
            let own = own.filter(|(_, home)| **home == Some(index));
            let found = ratios(own.map(|(mark, _)| mark));
            let lone = |scale: &f64| {
                found.len() > 1
                    || NICE
                        .iter()
                        .any(|k| near(*scale, *k) || near(*scale, 1.0 / k))
            };
            let kept = found.iter().any(|own| near(*own, seen.scale));
            if let Some(scale) = common(&found).filter(|own| !kept && lone(own)) {
                seen.scale = scale;
            }
        }
        for seen in &mut self.views {
            seen.things = thing::things(seen);
        }
        for (mark, home) in marks.iter().zip(&homes) {
            if let Some(seen) = home.and_then(|home| self.views.get_mut(home)) {
                thing::size(seen, mark);
            }
        }
        let mut told: Vec<usize> = Vec::new();
        let leads = self.drawing.leads.clone();
        let near: Vec<Option<(usize, f64)>> = leads
            .iter()
            .map(|lead| beside(&self.drawing.words, lead).filter(|_| lead.text.is_none()))
            .collect();
        for (lead, own) in leads.iter().zip(&near) {
            let words = &self.drawing.words;
            let own = own.filter(|(index, far)| {
                let other = near.iter().flatten().filter(|one| one.0 == *index);
                let first = other.map(|one| one.1).fold(f64::INFINITY, f64::min);
                let high = words.get(*index).map_or(0.0, |word| word.height);
                *far < 0.5_f64.mul_add(high, first)
            });
            let text = lead.text.clone().or_else(|| {
                let (index, _) = own?;
                told.push(index);
                words.get(index).map(|word| word.text.clone())
            });
            let Some(text) = text else { continue };
            let home = nearest(&self.views, lead.tip);
            if let Some(seen) = home.and_then(|(home, _)| self.views.get_mut(home)) {
                thing::note(seen, &text, lead.tip, thing::Note::Pointed);
            }
        }
        let words = self.drawing.words.clone();
        for (index, word) in words.into_iter().enumerate() {
            if word.text.is_empty() || told.contains(&index) {
                continue;
            }
            let home = nearest(&self.views, word.at).filter(|_| !word.paper);
            let home = home.and_then(|(home, far)| {
                let seen = self.views.get_mut(home)?;
                let own = seen.view.area;
                (far < 0.3 * own.wide().hypot(own.high())).then_some(seen)
            });
            match home {
                Some(seen) => thing::note(seen, &word.text, word.at, thing::Note::Loose),
                None => self.words.push(word),
            }
        }
    }

    pub(crate) fn real(&self) -> impl Iterator<Item = (usize, &Seen)> {
        self.views
            .iter()
            .enumerate()
            .filter(|(_, seen)| !seen.table)
    }

    pub(crate) fn free(&self) -> Vec<Area> {
        let strokes = self.drawing.strokes.iter();
        let mut out: Vec<Area> = strokes.filter_map(|stroke| area(&stroke.path)).collect();
        let spots = self.drawing.marks.iter().map(|mark| {
            let spots = mark.spots.iter().copied().chain([mark.at]);
            Area::around(spots)
        });
        out.extend(spots.flatten());
        let words = self.drawing.words.iter().filter(|word| !word.paper);
        out.extend(words.map(Word::area));
        out
    }

    pub(crate) fn count(seen: &Seen, ink: Ink) -> usize {
        seen.view
            .strokes
            .iter()
            .filter(|stroke| stroke.ink == ink)
            .count()
    }
}
