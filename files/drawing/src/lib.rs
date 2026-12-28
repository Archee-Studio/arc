mod angle;
#[cfg(feature = "cadaver-backend")]
pub mod cadaver;
mod edits;
mod groove;
mod holes;
mod ink;
mod judge;
mod label;
mod lathe;
mod locale;
mod page;
mod pdf;
mod plot;
mod prism;
mod probe;
mod proof;
mod put;
mod review;
mod ring;
mod rolled;
mod solid;
mod spun;
mod title;
mod titled;
mod twin;
mod view;
mod write;

use std::path::{Path, PathBuf};

use arc_cad::Ink;
use arc_solid::V3;
use thiserror::Error;

pub use edits::{Change, Changes, changes};
pub use ink::{Found, How, Standard, pictured, standard};
pub use judge::{Judged, ViewScore, judge};
pub use label::{Balloon, Frame, Hold, Labels, Line, Wire, areas, balloons, labels, spaces};
pub use page::{Page, Row};
pub use pdf::page_count;
pub use plot::{
    CloseUp, Opening, Picture, Plotted, Space, Stacked, close_up, frame_width, lined, picture,
    plot, plots, scene, scene_of, space, stacked, worded,
};
pub use probe::{Entry, Probe, ask as probe};
pub use put::{Piece, Placed, Stuck, put};
pub use review::{Finding, Review, Sure, review};
pub use rolled::{Numbered, Parts, Rolled, folded, numbered, rolled, rolled_parts, rolled_text};
pub use titled::titled_text;
pub use twin::{Part, Twin, twins};

use crate::prism::{OPEN, STAND, Setup};
use crate::proof::{Guess, Proof, prove};
use crate::ring::{Hand, moved};
use crate::solid::Task;
use crate::spun::Turned;
use crate::view::{Layout, View};
use crate::write::{Pen, number};

const LISTED: usize = 6;
const DEPTH: &str =
    "one view shows no depth: each hole and cut is taken as through, a second view would decide";
const FACE: &str = "lines inside the outline are kept as lines on the face; each may be the edge of a step, a second view or a section would decide";

#[derive(Debug, Error)]
pub enum Broken {
    #[error("{} cannot be read: {why}", path.display())]
    Unread { path: PathBuf, why: String },
    #[error("{} holds no shape Arc can read: {why}", path.display())]
    Empty { path: PathBuf, why: String },
    #[error(
        "{} is not understood: the best part found explains {known} of {all} lines and adds {extra}",
        path.display()
    )]
    Vague {
        path: PathBuf,
        known: usize,
        all: usize,
        extra: usize,
    },
}

#[derive(Debug)]
pub struct Lifted {
    pub text: String,
    pub said: Vec<String>,
    pub lines: usize,
    pub explained: usize,
    pub extra: usize,
    pub open: bool,
    pub missing: Option<&'static str>,
}

struct Best {
    guess: Guess,
    proof: Proof,
    doubts: Vec<String>,
    taken: Vec<String>,
}

struct Hunt<'h> {
    name: &'h str,
    views: &'h [View],
    best: Option<Best>,
}

impl Hunt<'_> {
    fn weigh(&mut self, guess: Option<Guess>) -> bool {
        let Some(guess) = guess else { return false };
        let Ok(proof) = prove(self.name, &guess, self.views) else {
            return false;
        };
        let whole = proof.whole();
        let known = self.best.as_ref();
        if known.is_none_or(|best| proof.worth() > best.proof.worth()) {
            self.best = Some(Best {
                guess,
                proof,
                doubts: Vec::new(),
                taken: Vec::new(),
            });
        }
        whole
    }
}

fn upright(name: &str, head: &str, views: &[View], pen: &Pen) -> Option<Best> {
    let mut hunt = Hunt {
        name,
        views,
        best: None,
    };
    for main in 0..views.len().min(4) {
        for (layout, whole) in [
            (Layout::First, false),
            (Layout::First, true),
            (Layout::Third, false),
            (Layout::Third, true),
        ] {
            let setup = Turned {
                main,
                upright: true,
                layout,
                whole,
            };
            if hunt.weigh(spun::guess(head, views, pen, setup)) {
                return hunt.best;
            }
        }
    }
    hunt.best
}

fn turned(hunt: &mut Hunt<'_>, head: &str, pen: &Pen, layouts: &[Layout]) -> bool {
    let views = hunt.views;
    for main in 0..views.len().min(4) {
        for layout in layouts.iter().copied() {
            for whole in [false, true] {
                let setup = Turned {
                    main,
                    upright: false,
                    layout,
                    whole,
                };
                if hunt.weigh(spun::guess(head, views, pen, setup)) {
                    return true;
                }
            }
        }
    }
    false
}

fn flat(hunt: &mut Hunt<'_>, head: &str, pen: &Pen, layouts: &[Layout], stated: Option<f64>) {
    let views = hunt.views;
    let alone = views.len() == 1;
    let sides: &[bool] = if alone { &[false] } else { &[false, true] };
    let hands: &[Hand] = if alone {
        &[Hand::Same]
    } else {
        &[Hand::Same, Hand::Mirror]
    };
    for face in 0..views.len().min(4) {
        for layout in layouts.iter().copied() {
            for hand in hands.iter().copied() {
                for etch in sides.iter().copied() {
                    let setup = Setup {
                        face,
                        hand,
                        layout,
                        etch,
                    };
                    if hunt.weigh(prism::guess(head, views, pen, setup, stated)) {
                        return;
                    }
                }
            }
        }
    }
}

fn search(task: &Task<'_>, thick: Option<f64>) -> Option<Best> {
    let Task {
        name,
        head,
        views,
        pen,
        ..
    } = *task;
    let mut hunt = Hunt {
        name,
        views,
        best: None,
    };
    let layouts: &[Layout] = match task.stated {
        _ if views.len() == 1 => &[Layout::First],
        Some(Layout::First) => &[Layout::First],
        Some(Layout::Third) => &[Layout::Third],
        None => &[Layout::First, Layout::Third],
    };
    if turned(&mut hunt, head, pen, layouts) {
        return hunt.best;
    }
    let mut keep = |guess: Guess, proof: Proof| {
        let known = hunt.best.as_ref();
        if known.is_none_or(|best| proof.worth() > best.proof.worth()) {
            hunt.best = Some(Best {
                guess,
                proof,
                doubts: Vec::new(),
                taken: Vec::new(),
            });
        }
    };
    if views.len() > 1
        && let Some(made) = solid::rebuild(task, &mut keep)
    {
        return Some(Best {
            guess: made.guess,
            proof: made.proof,
            doubts: made.doubts,
            taken: made.taken,
        });
    }
    flat(&mut hunt, head, pen, layouts, thick);
    if let Some(best) = &mut hunt.best {
        if best.guess.text.contains(" lines = [") {
            best.doubts.push(FACE.to_owned());
        }
        if views.len() > 1 {
            best.doubts.push(solid::UNSURE.to_owned());
        } else if best.guess.solids > 1 {
            best.doubts.push(DEPTH.to_owned());
        }
    }
    hunt.best
}

fn head(best: &Best) -> &'static str {
    if !best.proof.whole() {
        "partial, check it against the sheet: "
    } else if best.guess.text.contains(STAND) {
        "the outline is read, the thickness is open: "
    } else if best.doubts.is_empty() {
        "whole: "
    } else if best
        .doubts
        .iter()
        .all(|own| [solid::UNSURE, DEPTH, FACE].contains(&own.as_str()))
    {
        "fits every line, another part may too: "
    } else {
        "fits every line, and so does another part: "
    }
}

fn missing(best: &Best) -> Option<&'static str> {
    let along = |get: fn(V3) -> f64| {
        let mut shots = best.guess.shots.iter();
        shots.any(|shot| get(shot.camera.toward).abs() > 0.5)
    };
    if !along(|way| way.y) {
        Some("front")
    } else if !along(|way| way.z) {
        Some("top")
    } else if !along(|way| way.x) {
        Some("right")
    } else {
        None
    }
}

fn told(views: &[View], best: &Best, other: &[(String, usize)]) -> Vec<String> {
    let plural = |count: usize, word: &str| {
        let end = if count == 1 { "" } else { "s" };
        format!("{count} {word}{end}")
    };
    let proof = &best.proof;
    let mut out = best.guess.said.clone();
    let mut first = format!(
        "understood {}, {}, {}; {} of {} lines drawn again in place",
        plural(views.len(), "view"),
        plural(1, "part"),
        plural(best.guess.solids, "shape"),
        proof.known,
        proof.all
    );
    if proof.extra > 0 {
        first.push_str("; ");
        first.push_str(&plural(proof.extra, "line"));
        first.push_str(" the sheet does not show");
    }
    for (index, view) in views.iter().enumerate() {
        let mine: Vec<_> = proof
            .left
            .iter()
            .filter(|(own, ..)| *own == index)
            .collect();
        if mine.is_empty() {
            continue;
        }
        let hidden = mine
            .iter()
            .filter(|(_, ink, _)| *ink == Ink::Hidden)
            .count();
        let at = view.area.low;
        let shown = mine.iter().take(LISTED).map(|(_, ink, path)| {
            let own = moved(path, &|p| p.shift(-at.x, -at.y), Hand::Same);
            format!("{} {}", page::ink(*ink), page::path(&own))
        });
        let shown: Vec<String> = shown.collect();
        let rest = mine.len().saturating_sub(LISTED);
        let rest = if rest > 0 {
            format!("; and {rest} more")
        } else {
            String::new()
        };
        out.push(format!(
            "left out: {} ({hidden} hidden) in the {} x {} mm view at [{}, {}]: {}{rest}",
            plural(mine.len(), "line"),
            number(view.area.wide()),
            number(view.area.high()),
            number(at.x),
            number(at.y),
            shown.join("; ")
        ));
    }
    for index in &proof.zooms {
        if let Some(view) = views.get(*index) {
            out.push(format!(
                "the {} x {} mm view is an enlarged detail of another view",
                number(view.area.wide()),
                number(view.area.high())
            ));
        }
    }
    out.extend(
        other
            .iter()
            .map(|(kind, count)| format!("left out: {count} {kind}")),
    );
    if !best.taken.is_empty() {
        out.push(format!(
            "taken as square, as no view looks along it and a slope or a round there would not show: {}",
            best.taken.join(", ")
        ));
    }
    if proof.whole() {
        out.extend(best.doubts.iter().cloned());
    }
    first.insert_str(0, head(best));
    out.push(first);
    out
}

pub fn lift(path: &Path) -> Result<Lifted, Broken> {
    let drawing = ink::read(path)?;
    let empty = |why: &str| Broken::Empty {
        path: path.to_path_buf(),
        why: why.to_owned(),
    };
    let mut views = view::views(&drawing);
    let (tables, real): (Vec<View>, Vec<View>) = views
        .into_iter()
        .partition(|view| page::table(view, &drawing));
    views = if real.is_empty() { tables } else { real };
    if views.is_empty() {
        return Err(empty("the model space has no solid lines"));
    }
    let pen = Pen::new(&drawing.sizes);
    let title = title::title(&drawing, path);
    let stated = title::thickness(&drawing);
    let task = Task {
        name: &title.part,
        head: &title.head,
        views: &views,
        pen: &pen,
        marks: &drawing.marks,
        stated: angle::stated(&drawing),
    };
    let mut best = search(&task, stated);
    if !best.as_ref().is_some_and(|best| best.proof.whole()) {
        let turned: Vec<View> = views.iter().map(View::turned).collect();
        let other = upright(&title.part, &title.head, &turned, &pen);
        let worth = |best: &Option<Best>| best.as_ref().map(|best| best.proof.worth());
        if worth(&other) > worth(&best) {
            best = other;
            views = turned;
        }
    }
    let Some(best) = best else {
        return Err(empty("no view has one closed outline"));
    };
    if 2 * best.proof.known.saturating_sub(best.proof.extra) < best.proof.all {
        return Err(Broken::Vague {
            path: path.to_path_buf(),
            known: best.proof.known,
            all: best.proof.all,
            extra: best.proof.extra,
        });
    }
    let mut other: Vec<(String, usize)> = drawing
        .other
        .iter()
        .map(|(kind, count)| ((*kind).to_lowercase(), *count))
        .collect();
    if drawing.bare {
        other.push(("drawing unit; mm was used".to_owned(), 1));
    }
    let said = told(&views, &best, &other);
    let missing = missing(&best);
    let open = best.guess.text.contains(STAND);
    Ok(Lifted {
        text: best.guess.text.replace(STAND, OPEN),
        said,
        lines: best.proof.all,
        explained: best.proof.known,
        extra: best.proof.extra,
        open,
        missing,
    })
}
