use std::collections::{BTreeMap, BTreeSet};

use arc_cad::P2;

use super::block::LIST;
use super::{Finding, Sure};
use crate::ink::Kind;
use crate::label::{Balloon, Hold, Labels, Line};
use crate::page::Page;

const OVERALL: usize = 3;
const NUMBERED: [&str; 7] = ["no", "no.", "pos", "pos.", "#", "part", "part no."];

fn spot(line: &Line, size: f64) -> Option<P2> {
    let placed = !matches!(line.hold, Hold::Cell(..));
    placed.then(|| P2::new(line.at.x * size, line.at.y * size))
}

pub(super) fn fitted(text: &str) -> bool {
    let graded = |text: &str, upper: bool| {
        let letter = text
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() && c.is_ascii_uppercase() == upper);
        let rest = text.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        letter && rest.starts_with(|c: char| c.is_ascii_digit())
    };
    text.split_whitespace().any(|word| {
        word.split_once('/')
            .is_some_and(|(hole, pin)| graded(hole, true) && graded(pin, false))
    })
}

fn crossed((a, b): (P2, P2), (c, d): (P2, P2)) -> bool {
    let turn = |a: P2, b: P2, c: P2| (b.x - a.x).mul_add(c.y - a.y, -((b.y - a.y) * (c.x - a.x)));
    turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
}

fn tangled(labels: &Labels, size: f64, out: &mut Vec<Finding>) {
    let lines = |own: &Balloon| -> Vec<(P2, P2)> {
        let pairs = own.wires.iter().flat_map(|wire| {
            let ends = wire.spots.iter().skip(1);
            wire.spots.iter().copied().zip(ends.copied())
        });
        pairs.collect()
    };
    let all: Vec<(&Balloon, Vec<(P2, P2)>)> = labels
        .balloons
        .iter()
        .map(|own| (own, lines(own)))
        .collect();
    let mut pairs = Vec::new();
    let mut first = None;
    for (index, (one, mine)) in all.iter().enumerate() {
        for (two, others) in all.iter().skip(index + 1) {
            let shared = one
                .wires
                .iter()
                .any(|wire| two.wires.iter().any(|other| other.handle == wire.handle));
            let met = mine.iter().any(|a| others.iter().any(|b| crossed(*a, *b)));
            if met && !shared && one.number != two.number {
                first = first.or(Some(one.at));
                pairs.push(format!("{} and {}", one.number, two.number));
            }
        }
    }
    if let Some(at) = first {
        out.push(Finding::sheet(
            "crossed leaders",
            Sure::Measured,
            Some(P2::new(at.x * size, at.y * size)),
            format!(
                "the leaders of these part numbers cross: {}",
                pairs.join("; ")
            ),
            "trade the places of the two numbers, or point one from another side".to_owned(),
        ));
    }
}

fn missed(page: &Page, lines: &[String], out: &mut Vec<Finding>) {
    let mut add = |kind, say: String, fix: &str| {
        out.push(Finding::sheet(
            kind,
            Sure::Likely,
            None,
            say,
            fix.to_owned(),
        ));
    };
    if page.drawing.fills.is_empty() {
        add(
            "nothing cut open",
            "no view is cut, so a reader cannot see how the parts sit inside".to_owned(),
            "cut one view along the most turning axes",
        );
    }
    if !lines.iter().any(|line| fitted(line)) {
        add(
            "no fit",
            "no size says how two parts fit, such as H7/k6".to_owned(),
            "write the fit where one part sits on or in another",
        );
    }
    let along = page
        .drawing
        .marks
        .iter()
        .filter(|mark| matches!(mark.kind, Kind::Along(_)));
    let along = along.count();
    if along <= OVERALL {
        add(
            "few sizes",
            format!("only {along} lengths: at most the overall sizes"),
            "add centre distances, the height of the axes above the feet, the ends that stick out and the holes of the feet",
        );
    }
}

pub(super) fn listed(labels: &Labels, lines: &[String]) -> bool {
    let known: BTreeSet<usize> = labels.list.iter().map(|row| row.number).collect();
    labels
        .balloons
        .iter()
        .any(|own| known.contains(&own.number))
        || headed(lines)
}

fn headed(lines: &[String]) -> bool {
    let has = |heads: &[&str]| {
        let mut words = lines.iter().map(|line| line.to_lowercase());
        words.any(|word| heads.contains(&word.as_str()))
    };
    has(&["item"]) || has(&LIST) && has(&NUMBERED)
}

pub(super) fn check(
    (labels, size): (&Labels, f64),
    (page, lines): (&Page, &[String]),
    out: &mut Vec<Finding>,
    unchecked: &mut Vec<String>,
) {
    if labels.closed > 0 {
        unchecked.push(format!(
            "{} part numbers or lists of AutoCAD Mechanical: only that program can read them",
            labels.closed
        ));
    }
    tangled(labels, size, out);
    if labels.list.is_empty() {
        return;
    }
    missed(page, lines, out);
    let shown: BTreeSet<usize> = labels.balloons.iter().map(|own| own.number).collect();
    let mut rows: BTreeMap<usize, &Line> = BTreeMap::new();
    for line in &labels.list {
        let number = line.number;
        if let Some(known) = rows.get(&number) {
            out.push(Finding::sheet(
                "number twice",
                Sure::Measured,
                spot(line, size),
                format!(
                    "number {number} stands on two rows of the parts list: {} and {}",
                    known.name(),
                    line.name()
                ),
                "give each part its own number, on its row and on its balloon".to_owned(),
            ));
            continue;
        }
        rows.insert(number, line);
    }
    let lost: Vec<&Line> = rows
        .iter()
        .filter(|(number, _)| !shown.contains(number))
        .map(|own| *own.1)
        .collect();
    if let Some(first) = lost.first() {
        let names: Vec<String> = lost
            .iter()
            .map(|line| format!("{} {}", line.number, line.name()))
            .collect();
        out.push(Finding::sheet(
            "no balloon",
            Sure::Measured,
            spot(first, size),
            format!(
                "{} of {} parts in the list have no number on a view: {}",
                lost.len(),
                rows.len(),
                names.join("; ")
            ),
            "show each in a section or a local section and point a number at it".to_owned(),
        ));
    }
    let mut told = BTreeSet::new();
    for own in &labels.balloons {
        if !rows.contains_key(&own.number) && told.insert(own.number) {
            out.push(Finding::sheet(
                "no row",
                Sure::Measured,
                Some(P2::new(own.at.x * size, own.at.y * size)),
                format!(
                    "number {} points at a part but has no row in the parts list",
                    own.number
                ),
                "add its row, or correct the number".to_owned(),
            ));
        }
    }
}
