use arc_cad::{Ink, P2, Path2};

use super::more::{More, Plate, Use};
use super::{Finding, Sure};
use crate::page::{Page, short};
use crate::ring::{Area, area};

const SMALL: f64 = 1.5;

fn inner(own: Area, by: f64) -> Area {
    let (x, y) = (own.wide() * by, own.high() * by);
    Area {
        low: own.low.shift(x, y),
        high: own.high.shift(-x, -y),
    }
}

fn overlap(a: Area, b: Area) -> f64 {
    let wide = a.high.x.min(b.high.x) - a.low.x.max(b.low.x);
    let high = a.high.y.min(b.high.y) - a.low.y.max(b.low.y);
    if wide <= 0.0 || high <= 0.0 {
        return 0.0;
    }
    let least = (a.wide() * a.high()).min(b.wide() * b.high());
    wide * high / least.max(1e-9)
}

fn crosses(box4: Area, a: P2, b: P2) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (p, d, low, high) in [
        (a.x, b.x - a.x, box4.low.x, box4.high.x),
        (a.y, b.y - a.y, box4.low.y, box4.high.y),
    ] {
        if d.abs() < 1e-12 {
            if p < low || p > high {
                return false;
            }
            continue;
        }
        let (one, two) = ((low - p) / d, (high - p) / d);
        from = from.max(one.min(two));
        to = to.min(one.max(two));
    }
    from < to
}

fn covered(page: &Page, plate: &Plate) -> bool {
    let core = inner(plate.area, 0.2);
    let own = page
        .drawing
        .strokes
        .iter()
        .filter(|stroke| stroke.ink == Ink::Outline);
    own.filter(|stroke| area(&stroke.path).is_some_and(|own| own.meets(core, 0.0)))
        .any(|stroke| match &stroke.path {
            Path2::Line(a, b) => crosses(core, *a, *b),
            path => (0..48).any(|step| {
                let at = |step: i32| path.at(f64::from(step) / 48.0);
                crosses(core, at(step), at(step + 1))
            }),
        })
}

fn quote(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let short: String = line.chars().take(40).collect();
    format!("\"{short}\"")
}

pub(super) fn check(page: &Page, more: &More, zoom: Option<f64>, out: &mut Vec<Finding>) {
    let on_view = |plate: &Plate| {
        let middle = plate.area.middle();
        page.real().any(|(_, seen)| seen.view.area.holds(middle))
    };
    let sized = !page.drawing.marks.is_empty();
    for (index, one) in more.plates.iter().enumerate() {
        let at = Some(one.area.low);
        if one.text.contains('\u{fffd}') || one.text.contains("???") || one.text.contains("\\U+") {
            let say = format!(
                "the text {} has letters that did not survive",
                quote(&one.text)
            );
            out.push(Finding::sheet(
                "text",
                Sure::Measured,
                at,
                say,
                "type it again".to_owned(),
            ));
        }
        let twin = more.plates.iter().skip(index + 1).find(|two| {
            two.paper == one.paper
                && two.text != one.text
                && ![one, two].iter().any(|own| own.text.contains("  "))
                && one.level == two.level
                && overlap(inner(one.area, 0.08), inner(two.area, 0.08)) > 0.2
        });
        if let Some(two) = twin {
            let say = format!(
                "{} and {} lie on top of each other",
                quote(&one.text),
                quote(&two.text)
            );
            let fix = "move one of them clear".to_owned();
            out.push(Finding::sheet("text", Sure::Likely, at, say, fix));
        } else if sized && !one.paper && one.level && on_view(one) && covered(page, one) {
            let say = format!("a visible line runs through {}", quote(&one.text));
            let fix = "move the text off the line".to_owned();
            out.push(Finding::sheet("text", Sure::Likely, at, say, fix));
        }
    }
    let shown = |plate: &Plate| {
        let by = if plate.paper { Some(1.0) } else { zoom };
        by.map(|by| by * plate.height)
    };
    let small = more
        .plates
        .iter()
        .filter(|plate| plate.job == Use::Note || plate.height > 0.0);
    let small: Vec<(&Plate, f64)> = small
        .filter_map(|plate| Some((plate, shown(plate)?)))
        .filter(|(_, high)| *high < SMALL && *high > 0.0)
        .collect();
    if let Some((plate, high)) = small.first() {
        let say = format!(
            "{} of {} texts are under {SMALL} mm high on paper, such as {} at {} mm",
            small.len(),
            more.plates.len(),
            quote(&plate.text),
            short(*high)
        );
        let fix = "make them 2.5 mm or more".to_owned();
        out.push(Finding::sheet(
            "text",
            Sure::Measured,
            Some(plate.area.low),
            say,
            fix,
        ));
    }
}
