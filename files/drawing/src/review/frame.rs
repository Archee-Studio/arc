use arc_cad::{Ink, P2, Path2};

use super::more::{Frame, More, letters, told};
use super::{Finding, Sure};
use crate::ink::{Drawing, Word};
use crate::page::Page;
use crate::ring::Area;

const FREE: [&str; 5] = [
    "straightness",
    "flatness",
    "circularity",
    "cylindricity",
    "none",
];
const TIED: [&str; 7] = [
    "parallelism",
    "perpendicularity",
    "angularity",
    "concentricity",
    "symmetry",
    "circular runout",
    "total runout",
];

struct Grid {
    walls: Vec<(f64, f64, f64)>,
    floors: Vec<(f64, f64, f64)>,
}

impl Grid {
    fn new(drawing: &Drawing) -> Self {
        let (mut walls, mut floors) = (Vec::new(), Vec::new());
        for stroke in &drawing.strokes {
            if matches!(stroke.ink, Ink::Center | Ink::Hidden) {
                continue;
            }
            if let Path2::Line(a, b) = &stroke.path {
                if (a.x - b.x).abs() < 1e-3 {
                    walls.push((a.x, a.y.min(b.y), a.y.max(b.y)));
                } else if (a.y - b.y).abs() < 1e-3 {
                    floors.push((a.y, a.x.min(b.x), a.x.max(b.x)));
                }
            }
        }
        Self { walls, floors }
    }

    fn side(rows: &[(f64, f64, f64)], at: f64, across: f64) -> (Option<f64>, Option<f64>) {
        let hit = rows
            .iter()
            .filter(|row| row.1 - 1e-3 <= across && across <= row.2 + 1e-3)
            .map(|row| row.0);
        let low = hit.clone().filter(|own| *own < at).reduce(f64::max);
        let high = hit.filter(|own| *own > at).reduce(f64::min);
        (low, high)
    }

    fn cell(&self, p: P2) -> Option<Area> {
        let (left, right) = Self::side(&self.walls, p.x, p.y);
        let (low, high) = Self::side(&self.floors, p.y, p.x);
        Some(Area {
            low: P2::new(left?, low?),
            high: P2::new(right?, high?),
        })
    }
}

fn heart(word: &Word) -> P2 {
    word.at.shift(0.3 * word.height, 0.5 * word.height)
}

fn beside(grid: &Grid, own: Area, by: f64) -> Option<Area> {
    let x = if by > 0.0 { own.high.x } else { own.low.x };
    let high = grid
        .walls
        .iter()
        .filter(|wall| wall.1 < own.low.y + 0.01 && wall.2 > own.high.y - 0.01)
        .map(|wall| wall.0);
    let (low, high) = if by > 0.0 {
        (x, high.filter(|own| *own > x + 0.01).reduce(f64::min)?)
    } else {
        (high.filter(|own| *own < x - 0.01).reduce(f64::max)?, x)
    };
    let middle = f64::midpoint(low, high);
    let floored = [own.low.y, own.high.y].into_iter().all(|y| {
        let mut floors = grid.floors.iter();
        floors.any(|row| (row.0 - y).abs() < 0.01 && row.1 < middle && row.2 > middle)
    });
    floored.then(|| Area {
        low: P2::new(low, own.low.y),
        high: P2::new(high, own.high.y),
    })
}

fn value(text: &str) -> Option<f64> {
    let text = super::value::tidy(text);
    let rest = text.trim().trim_start_matches('\u{2300}').trim();
    let plain = rest.chars().next()?.is_ascii_digit() && rest.contains('.');
    told(rest).filter(|size| plain && *size > 0.0 && *size < 2.0)
}

fn hand(drawing: &Drawing) -> (Vec<Frame>, Vec<(String, P2)>) {
    let grid = Grid::new(drawing);
    let words: Vec<&Word> = drawing
        .words
        .iter()
        .filter(|word| !word.text.is_empty())
        .collect();
    let within = |cell: Area| words.iter().filter(move |word| cell.holds(heart(word)));
    let mut frames = Vec::new();
    let mut used: Vec<Area> = Vec::new();
    for word in &words {
        let Some(size) = value(&word.text) else {
            continue;
        };
        let Some(cell) = grid.cell(heart(word)) else {
            continue;
        };
        if cell.high() > 4.0 * word.height {
            continue;
        }
        let Some(head) = beside(&grid, cell, -1.0) else {
            continue;
        };
        if head.wide() > 2.0 * cell.high() {
            continue;
        }
        let inner = |p: P2| {
            let edge = 0.02 * cell.high();
            p.x > head.low.x + edge
                && p.x < head.high.x - edge
                && p.y > head.low.y + edge
                && p.y < head.high.y - edge
        };
        let signs: Vec<&Path2> = drawing
            .strokes
            .iter()
            .map(|stroke| &stroke.path)
            .filter(|path| inner(path.at(0.0)) && inner(path.at(0.5)) && inner(path.at(1.0)))
            .collect();
        let lined = signs
            .iter()
            .filter(|path| matches!(path, Path2::Line(..)))
            .count();
        let round = signs.iter().filter(|path| path.closed()).count();
        let mut datums = Vec::new();
        let mut at = cell;
        while let Some(next) = beside(&grid, at, 1.0) {
            let text: Vec<String> = within(next).flat_map(|word| letters(&word.text)).collect();
            if text.is_empty() {
                break;
            }
            datums.extend(text);
            used.push(next);
            at = next;
        }
        frames.push(Frame {
            sign: (round == 1 && lined == 2).then_some("position"),
            drawn: !signs.is_empty() || within(head).next().is_some(),
            value: Some(size),
            text: word.text.clone(),
            datums,
            at: cell.low,
        });
    }
    let mut datums = Vec::new();
    for word in &words {
        let found = letters(&word.text);
        let [letter] = found.as_slice() else { continue };
        if word.text.trim() != letter {
            continue;
        }
        let Some(cell) = grid.cell(heart(word)) else {
            continue;
        };
        let square = cell.wide() < 1.5 * cell.high() && cell.high() < 1.5 * cell.wide();
        let small = cell.high() < 3.0 * word.height;
        let taken = used.iter().any(|own| own.holds(heart(word)));
        let alone = [-1.0, 1.0].into_iter().all(|by| {
            beside(&grid, cell, by)
                .is_none_or(|next| next.wide() > 3.0 * cell.wide() || within(next).next().is_none())
        });
        if square && small && !taken && alone {
            datums.push((letter.clone(), cell.middle()));
        }
    }
    (frames, datums)
}

fn say(frame: &Frame) -> String {
    let cells = [
        frame
            .sign
            .unwrap_or(if frame.drawn { "symbol" } else { "empty" })
            .to_owned(),
        frame.text.clone(),
    ];
    let cells: Vec<String> = cells
        .into_iter()
        .chain(frame.datums.iter().cloned())
        .collect();
    cells.join(" | ")
}

pub(super) struct Marked {
    pub(super) frames: Vec<Frame>,
    pub(super) datums: Vec<(String, P2)>,
}

pub(super) fn marked(page: &Page, more: &More) -> Marked {
    let (mut frames, mut datums) = hand(&page.drawing);
    frames.extend(more.frames.iter().cloned());
    datums.extend(more.datums.iter().cloned());
    Marked { frames, datums }
}

pub(super) fn check(found: &Marked, out: &mut Vec<Finding>) {
    let Marked { frames, datums } = found;
    let mut missed: Vec<&str> = Vec::new();
    for frame in frames {
        let told = say(frame);
        let mut add = |say: String, fix: &str| {
            out.push(Finding::sheet(
                "tolerance frame",
                Sure::Measured,
                Some(frame.at),
                say,
                fix.to_owned(),
            ));
        };
        if !frame.drawn {
            add(
                format!("the frame [{told}] has no symbol in its first box"),
                "draw the symbol of the tolerance, such as position or flatness",
            );
        }
        if frame.value.is_none_or(|value| value <= 0.0) {
            add(
                format!("the frame [{told}] gives no tolerance value"),
                "write the value in mm in the second box",
            );
        }
        let sign = frame.sign.unwrap_or("none");
        if TIED.contains(&sign) && frame.datums.is_empty() {
            add(
                format!("the frame [{told}] names no datum, and {sign} is measured from one"),
                "add the letter of the datum",
            );
        }
        if FREE.contains(&sign) && sign != "none" && !frame.datums.is_empty() {
            add(
                format!("the frame [{told}] names a datum, and {sign} takes none"),
                "take the letter out, or use another symbol",
            );
        }
        for letter in &frame.datums {
            let known = datums.iter().any(|own| own.0 == *letter);
            if known || missed.contains(&letter.as_str()) {
                continue;
            }
            missed.push(letter);
            let marked: Vec<&str> = datums.iter().map(|own| own.0.as_str()).collect();
            let marked = match marked.as_slice() {
                [] => "no datum is marked on the sheet".to_owned(),
                [one] => format!("only datum {one} is marked on the sheet"),
                _ => format!("only datums {} are marked on the sheet", marked.join(", ")),
            };
            let say = format!("the frame [{told}] refers to datum {letter}, but {marked}");
            let fix = format!("mark datum {letter} on its face, or take it out of the frame");
            out.push(Finding::sheet(
                "datum",
                Sure::Measured,
                Some(frame.at),
                say,
                fix,
            ));
        }
    }
    let mut seen: Vec<&str> = Vec::new();
    for (letter, at) in datums {
        if seen.contains(&letter.as_str()) {
            let say = format!("datum {letter} is marked more than once");
            let fix = "give each datum face a letter of its own".to_owned();
            out.push(Finding::sheet("datum", Sure::Measured, Some(*at), say, fix));
        }
        let used = frames.iter().any(|frame| frame.datums.contains(letter));
        if !used && !seen.contains(&letter.as_str()) {
            let say = format!("datum {letter} is marked, but no tolerance frame uses it");
            let fix = format!("add the frame that needs {letter}, or take the mark out");
            out.push(Finding::sheet("datum", Sure::Likely, Some(*at), say, fix));
        }
        seen.push(letter);
    }
}
