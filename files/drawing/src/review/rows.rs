use arc_cad::{P2, Path2};

use super::look::{Axis, Look};
use super::{Finding, Sure};
use crate::ink::{Kind, Mark};
use crate::page::{Page, short};

const CLOSE: f64 = 0.5;
const LEAST: f64 = 6.0;
const UNEVEN: f64 = 1.6;

struct Row {
    out: f64,
    ends: (f64, f64),
    at: P2,
}

fn lies<'l, 'p>(looks: &'l [Look<'p>], mark: &Mark) -> Option<&'l Look<'p>> {
    let spot = mark.spots.first()?;
    let gap = |look: &Look<'_>| {
        let area = look.seen.view.area;
        let held = P2::new(
            spot.x.clamp(area.low.x, area.high.x),
            spot.y.clamp(area.low.y, area.high.y),
        );
        held.to(*spot)
    };
    looks.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)))
}

fn read(look: &Look<'_>, mark: &Mark, zoom: f64) -> Option<(usize, Row)> {
    let (Kind::Along(turn), Some(line)) = (mark.kind, mark.line) else {
        return None;
    };
    let along = if turn.sin().abs() < 1e-4 {
        Axis::X
    } else if turn.cos().abs() < 1e-4 {
        Axis::Y
    } else {
        return None;
    };
    let deep = along.other();
    let area = look.seen.view.area;
    let (low, high, at) = (deep.of(area.low), deep.of(area.high), deep.of(line));
    let (side, out) = if at < low {
        (0, low - at)
    } else if at > high {
        (1, at - high)
    } else {
        return None;
    };
    let (a, b) = (mark.spots.first()?, mark.spots.last()?);
    let ends = (
        along.of(*a).min(along.of(*b)),
        along.of(*a).max(along.of(*b)),
    );
    let middle = f64::midpoint(ends.0, ends.1);
    let at = match along {
        Axis::X => P2::new(middle, at),
        Axis::Y => P2::new(at, middle),
    };
    let row = Row {
        out: out * zoom,
        ends,
        at,
    };
    Some((usize::from(along == Axis::Y) * 2 + side, row))
}

fn steps(rows: &[Row]) -> Vec<(f64, P2)> {
    let mut out = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let under = rows.iter().take(index).rev().find(|own| {
            own.out < row.out - CLOSE && own.ends.0 < row.ends.1 && row.ends.0 < own.ends.1
        });
        if let Some(under) = under {
            out.push((row.out - under.out, row.at));
        }
    }
    out
}

fn sized(looks: &[Look<'_>], page: &Page, zoom: f64, out: &mut Vec<Finding>) {
    for look in looks {
        let mut sides: [Vec<Row>; 4] = Default::default();
        for mark in &page.drawing.marks {
            let own = lies(looks, mark).is_some_and(|own| std::ptr::eq(own, look));
            let row = own.then(|| read(look, mark, zoom)).flatten();
            if let Some((side, row)) = row
                && let Some(rows) = sides.get_mut(side)
            {
                rows.push(row);
            }
        }
        for rows in &mut sides {
            rows.sort_by(|a, b| a.out.total_cmp(&b.out));
            let steps = steps(rows);
            let least = steps.iter().min_by(|a, b| a.0.total_cmp(&b.0));
            let most = steps.iter().max_by(|a, b| a.0.total_cmp(&b.0));
            let (Some(least), Some(most)) = (least, most) else {
                continue;
            };
            let (say, at) = if least.0 < LEAST {
                let say = format!(
                    "two size lines are {} mm apart on paper, which is crowded",
                    short(least.0)
                );
                (say, least.1)
            } else if most.0 > UNEVEN * least.0 {
                let say = format!(
                    "the rows of size lines stand {} to {} mm apart on paper",
                    short(least.0),
                    short(most.0)
                );
                (say, most.1)
            } else {
                continue;
            };
            let fix = "set the first line about 10 mm from the outline and each next one 10 mm further, never under 7 mm".to_owned();
            out.push(Finding::new("spacing", Sure::Likely, look, at, say, fix));
        }
    }
}

fn numbered(page: &Page, zoom: f64, out: &mut Vec<Finding>) {
    let number = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let mut rings: Vec<(P2, f64)> = Vec::new();
    for stroke in &page.drawing.strokes {
        let words = page.drawing.words.iter();
        if let Path2::Line(a, b) = stroke.path {
            let (middle, half) = (a.along(a.way(b), a.to(b) / 2.0), a.to(b) / 2.0);
            let mut above = words.filter(|word| {
                let up = word.at.y - middle.y;
                let close = (0.0..0.6 * word.height).contains(&up) && half < 1.5 * word.height;
                close && (word.at.x - middle.x).abs() < half && number(word.text.trim())
            });
            if (a.y - b.y).abs() * zoom < 0.01 && above.next().is_some() {
                rings.push((middle, half));
            }
            continue;
        }
        let Path2::Arc { center, radius, .. } = stroke.path else {
            continue;
        };
        let mut inside = words.filter(|word| {
            let up = word.at.shift(0.0, word.height / 2.0);
            number(word.text.trim()) && up.to(center) < 0.5 * radius && radius < 3.0 * word.height
        });
        if stroke.path.closed() && inside.next().is_some() {
            rings.push((center, radius));
        }
    }
    for axis in Axis::BOTH {
        let level = |ring: &(P2, f64)| axis.other().of(ring.0);
        let mut rest = rings.clone();
        rest.sort_by(|a, b| level(a).total_cmp(&level(b)));
        for row in rest.chunk_by(|a, b| (level(a) - level(b)).abs() * zoom < CLOSE) {
            let mut row = row.to_vec();
            row.sort_by(|a, b| axis.of(a.0).total_cmp(&axis.of(b.0)));
            let tight = row.windows(2).find_map(|pair| match pair {
                [a, b] => {
                    let gap = axis.of(b.0) - axis.of(a.0);
                    (gap < 1.02 * (a.1 + b.1)).then_some((gap * zoom, b.0))
                }
                _ => None,
            });
            if let Some((gap, at)) = tight {
                let say = format!("two part numbers touch, {} mm apart on paper", short(gap));
                let fix = "stand the part numbers in one row at an even pitch of about 30 mm, never under 14 mm";
                let at = Some(at);
                out.push(Finding::sheet(
                    "spacing",
                    Sure::Likely,
                    at,
                    say,
                    fix.to_owned(),
                ));
            }
        }
    }
}

pub(super) fn check(page: &Page, looks: &[Look<'_>], zoom: Option<f64>, out: &mut Vec<Finding>) {
    if let Some(zoom) = zoom {
        sized(looks, page, zoom, out);
        numbered(page, zoom, out);
    }
}
