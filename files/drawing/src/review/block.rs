use arc_cad::P2;

use super::call::agrees;
use super::look::Look;
use super::more::More;
use super::value::tidy;
use super::{Finding, Sure};
use crate::page::{Page, short};
use crate::ring::{Area, extent};

const LABELS: [&str; 22] = [
    "material",
    "matl",
    "scale",
    "title",
    "part name",
    "drawing no",
    "drawing number",
    "dwg no",
    "dwg_no",
    "drawn",
    "drawn by",
    "date",
    "rev",
    "revision",
    "sheet",
    "units",
    "unit",
    "checked",
    "checked by",
    "approved",
    "name",
    "finish",
];
pub(super) const LIST: [&str; 5] = ["qty", "quantity", "pcs", "item", "q'ty"];
const LIMITS: [&str; 12] = [
    "general tol",
    "2768",
    "22081",
    "7168",
    "b 0405",
    "y14.5",
    "unless otherwise",
    "unspecified tol",
    "limits not shown",
    "untoleranced",
    "tolerance:",
    "tolerances",
];
const SERIES: [(f64, f64); 7] = [
    (1189.0, 841.0),
    (841.0, 594.0),
    (594.0, 420.0),
    (420.0, 297.0),
    (297.0, 210.0),
    (279.4, 215.9),
    (431.8, 279.4),
];

struct Cell {
    label: String,
    value: String,
    at: Option<P2>,
}

pub(crate) fn label(text: &str) -> Option<&'static str> {
    let low = text.trim().trim_end_matches([':', '.']).to_lowercase();
    LABELS.into_iter().find(|own| *own == low).or_else(|| {
        crate::locale::vi::TITLE_LABELS
            .iter()
            .find(|(own, _)| *own == low)
            .map(|(_, known)| *known)
    })
}

fn label_in(text: &str) -> Option<&'static str> {
    LABELS
        .into_iter()
        .find(|own| own.len() > 4 && text.contains(own))
        .or_else(|| {
            crate::locale::vi::TITLE_LABELS
                .iter()
                .find(|(own, _)| own.len() > 4 && text.contains(own))
                .map(|(_, known)| *known)
        })
}

fn cells(page: &Page, more: &More) -> Vec<Cell> {
    let mut out: Vec<Cell> = Vec::new();
    for (tag, value) in &more.fields {
        let tag = tag.to_lowercase().replace('_', " ");
        let found = label(&tag).or_else(|| label_in(&tag));
        if let Some(label) = found {
            out.push(Cell {
                label: label.to_owned(),
                value: value.trim().to_owned(),
                at: None,
            });
        }
    }
    let words: Vec<_> = page
        .drawing
        .words
        .iter()
        .filter(|word| !word.text.is_empty())
        .collect();
    for word in &words {
        if let Some((head, rest)) = word.text.split_once(':')
            && let Some(label) = label(head)
            && !rest.trim().is_empty()
        {
            out.push(Cell {
                label: label.to_owned(),
                value: rest.trim().to_owned(),
                at: Some(word.at),
            });
            continue;
        }
        let Some(name) = label(&word.text) else {
            continue;
        };
        if out.iter().any(|own| own.label == name && own.at.is_none()) {
            continue;
        }
        let below = words.iter().filter(|own| {
            let (dx, dy) = (own.at.x - word.at.x, word.at.y - own.at.y);
            own.paper == word.paper
                && label(&own.text).is_none()
                && ((dx.abs() < 2.0 * word.height
                    && dy > 0.2 * word.height
                    && dy < 5.0 * word.height)
                    || (dy.abs() < 0.6 * word.height && dx > 0.0 && dx < 25.0 * word.height))
        });
        let value = below.min_by(|a, b| a.at.to(word.at).total_cmp(&b.at.to(word.at)));
        out.push(Cell {
            label: name.to_owned(),
            value: value.map(|own| own.text.clone()).unwrap_or_default(),
            at: Some(word.at),
        });
    }
    out
}

fn ratio(text: &str) -> Option<f64> {
    let text = tidy(text);
    let (a, b) = text.trim().trim_matches(['(', ')']).split_once(':')?;
    let (a, b) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    (a > 0.0 && b > 0.0).then_some(a / b)
}

fn zoom(page: &Page, more: &More) -> Option<f64> {
    if more.zoom.is_some() {
        return more.zoom;
    }
    let all: Area = extent(page.drawing.strokes.iter().map(|stroke| &stroke.path))?;
    let (wide, high) = (all.wide().max(all.high()), all.wide().min(all.high()));
    [1.0, 2.0, 5.0, 10.0, 20.0, 0.5, 0.2, 0.1]
        .into_iter()
        .find(|k| {
            let fits = |real: f64, size: f64| (real / (size * k) - 1.0).abs() < 5e-4;
            SERIES
                .into_iter()
                .any(|(long, short)| fits(wide, long) && fits(high, short))
        })
        .map(|k| 1.0 / k)
}

pub(super) struct Paper {
    pub(super) zoom: Option<f64>,
    pub(super) titled: bool,
    pub(super) named: bool,
}

fn core(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn note(words: &[String]) -> Option<String> {
    words.iter().find_map(|line| {
        let low = line.to_lowercase();
        let at = low.find("material")?;
        let lead = low.get(..at)?;
        let start = lead
            .chars()
            .all(|c| c.is_ascii_digit() || ". )".contains(c));
        let rest = line.get(at + "material".len()..)?;
        let rest = rest.trim().trim_start_matches([':', '=']).trim();
        (start && rest.chars().any(|c| c.is_ascii_digit())).then(|| rest.to_owned())
    })
}

fn lacks_fix(lacks: &[&str]) -> String {
    lacks
        .iter()
        .map(|item| match *item {
            "material" => "add material = \"C45\" in the part",
            "scale" => "add scale = 1 inside cad = { ... }",
            "unit" => "use mm or inch quantities in the design",
            "general tolerance" => "add general = \"ISO 2768-mK\" inside cad = { ... }",
            _ => "add it in the title block",
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub(super) fn check(
    page: &Page,
    looks: &[Look<'_>],
    more: &More,
    (lines, listed): (&[String], bool),
    out: &mut Vec<Finding>,
) -> Paper {
    let cells = cells(page, more);
    let zoom = zoom(page, more);
    let low: Vec<String> = lines.iter().map(|line| line.to_lowercase()).collect();
    let has = |words: &[&str]| {
        low.iter()
            .any(|line| words.iter().any(|word| line.contains(word)))
    };
    let mut kinds: Vec<&str> = cells.iter().map(|cell| cell.label.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    let paper = page.drawing.words.iter().filter(|word| word.paper);
    let named = kinds.len() > 1;
    let titled = named || paper.count() > 3;
    let find = |names: &[&str]| {
        cells
            .iter()
            .find(|cell| names.contains(&cell.label.as_str()) && !cell.value.is_empty())
    };
    let material = find(&["material", "matl"]);
    let written = note(lines);
    let mut lacks: Vec<&str> = Vec::new();
    if material.is_none() && written.is_none() && !listed && !has(&["material:", "matl"]) {
        lacks.push("material");
    }
    if !lines.iter().any(|line| {
        ratio(line).is_some() || line.split_whitespace().any(|word| ratio(word).is_some())
    }) && !has(&["not to scale", "nts"])
    {
        lacks.push("scale");
    }
    if !has(&["mm", "millimet", "inch", "metric"]) {
        lacks.push("unit");
    }
    if !has(&LIMITS) && !listed {
        lacks.push("general tolerance");
    }
    if !named {
        lacks.retain(|own| *own == "scale");
    }
    let marked = !page.drawing.marks.is_empty() || !page.drawing.leads.is_empty();
    if titled && marked && !lacks.is_empty() {
        let at = cells.iter().find_map(|cell| cell.at);
        let say = format!("the sheet gives no {}", lacks.join(", no "));
        let fix = lacks_fix(&lacks);
        out.push(Finding::sheet("title block", Sure::Measured, at, say, fix));
    }
    if let (Some(cell), Some(other)) = (material, &written) {
        let (one, two) = (core(&cell.value), core(other));
        if !one.contains(&two) && !two.contains(&one) {
            let say = format!(
                "the title block says material \"{}\", the notes say \"{other}\"",
                cell.value
            );
            let fix = "keep the right one in both places".to_owned();
            out.push(Finding::sheet(
                "title block",
                Sure::Measured,
                cell.at,
                say,
                fix,
            ));
        }
    }
    let full = page
        .scale
        .or_else(|| looks.iter().any(agrees).then_some(1.0));
    scale(page, zoom.zip(full), find(&["scale"]), out);
    Paper {
        zoom,
        titled,
        named,
    }
}

fn scale(page: &Page, zoom: Option<(f64, f64)>, cell: Option<&Cell>, out: &mut Vec<Finding>) {
    let Some((cell, (zoom, full))) = cell.zip(zoom) else {
        return;
    };
    let Some(stated) = ratio(&cell.value) else {
        return;
    };
    let real = zoom / full;
    let known = page
        .real()
        .any(|(_, seen)| (zoom / seen.scale / stated - 1.0).abs() < 0.01);
    if known || (real / stated - 1.0).abs() < 0.01 {
        return;
    }
    let shown = if real < 1.0 {
        format!("1:{}", short(1.0 / real))
    } else {
        format!("{}:1", short(real))
    };
    let say = format!(
        "the title block says scale {}, but the views are drawn {shown}",
        cell.value
    );
    let fix = format!("write {shown} or set scale inside cad = {{ ... }}");
    out.push(Finding::sheet(
        "title block",
        Sure::Measured,
        cell.at,
        say,
        fix,
    ));
}

#[cfg(test)]
#[path = "block.test.rs"]
mod tests;
