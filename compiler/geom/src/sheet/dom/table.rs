use std::collections::HashSet;

use super::super::{Item, Lettering, Mark};
use super::page::Page;
use super::say::{ROUGH, count, handle, num, quote};
use super::shape::{Blocks, spots};
use super::{TEXT_MOST, layer};
use crate::{BBox, Point};

const SAME: f64 = 1e-3;
const STEP: f64 = 1e-2;
const FEWEST_ROWS: usize = 3;
const FEWEST_COLUMNS: usize = 3;
const WIDEST: usize = 64;

struct Rule {
    at: f64,
    from: f64,
    to: f64,
}

impl Rule {
    fn covers(&self, spot: f64) -> bool {
        self.from - SAME <= spot && spot <= self.to + SAME
    }
}

struct Grid {
    level: Vec<Rule>,
    upright: Vec<Rule>,
}

fn around(rules: &[Rule], along: f64, across: f64) -> [Option<&Rule>; 2] {
    let split = rules.partition_point(|own| own.at <= along);
    let (below, above) = rules.split_at(split);
    [
        below.iter().rev().find(|own| own.covers(across)),
        above.iter().find(|own| own.covers(across)),
    ]
}

impl Grid {
    fn of(items: &[Item]) -> Self {
        let (mut level, mut upright) = (Vec::new(), Vec::new());
        let mut edge = |[ax, ay]: [f64; 2], [bx, by]: [f64; 2]| {
            let (wide, high) = ((ax - bx).abs(), (ay - by).abs());
            if high <= SAME && wide > SAME {
                level.push(Rule {
                    at: ay,
                    from: ax.min(bx),
                    to: ax.max(bx),
                });
            } else if wide <= SAME && high > SAME {
                upright.push(Rule {
                    at: ax,
                    from: ay.min(by),
                    to: ay.max(by),
                });
            }
        };
        for item in items {
            match &item.mark {
                Mark::Line([ax, ay, bx, by]) => edge([*ax, *ay], [*bx, *by]),
                Mark::Poly {
                    points,
                    bulges,
                    closed,
                } if bulges.iter().all(|bulge| *bulge == 0.0) => {
                    let all: Vec<[f64; 2]> = spots(points).collect();
                    for (a, b) in all.iter().zip(all.iter().skip(1)) {
                        edge(*a, *b);
                    }
                    if let (true, Some(last), Some(first)) = (*closed, all.last(), all.first()) {
                        edge(*last, *first);
                    }
                }
                _ => {}
            }
        }
        for rules in [&mut level, &mut upright] {
            rules.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
        Self { level, upright }
    }

    fn cell(&self, spot: Point) -> Option<BBox> {
        let [low, high] = around(&self.level, spot.y, spot.x);
        let (low, high) = low.zip(high)?;
        let [left, right] = around(&self.upright, spot.x, spot.y);
        let left = left.map_or_else(|| low.from.max(high.from), |own| own.at);
        let right = right.map_or_else(|| low.to.min(high.to), |own| own.at);
        Some(BBox {
            min: Point::new(left, low.at),
            max: Point::new(right, high.at),
        })
    }

    fn row(&self, spot: Point) -> Option<Row> {
        let own = self.cell(spot)?;
        let y = f64::midpoint(own.min.y, own.max.y);
        let next = |x: f64| {
            self.cell(Point::new(x, y)).filter(|cell| {
                (cell.min.y - own.min.y).abs() <= SAME && (cell.max.y - own.max.y).abs() <= SAME
            })
        };
        let mut left = vec![own.min.x];
        while let Some(cell) = left.last().and_then(|x| next(x - STEP)) {
            if left.len() >= WIDEST {
                return None;
            }
            left.push(cell.min.x);
        }
        left.reverse();
        let mut edges = left;
        edges.push(own.max.x);
        while let Some(cell) = edges.last().and_then(|x| next(x + STEP)) {
            if edges.len() >= WIDEST {
                return None;
            }
            edges.push(cell.max.x);
        }
        Some(Row {
            low: own.min.y,
            high: own.max.y,
            edges,
        })
    }
}

struct Row {
    low: f64,
    high: f64,
    edges: Vec<f64>,
}

impl Row {
    fn holds(&self, spot: Point) -> bool {
        self.low <= spot.y
            && spot.y < self.high
            && self.edges.first().is_some_and(|x| *x <= spot.x)
            && self.edges.last().is_some_and(|x| spot.x < *x)
    }

    fn below(&self, other: &Self) -> bool {
        (self.high - other.low).abs() <= SAME
            && self.edges.len() == other.edges.len()
            && self
                .edges
                .iter()
                .zip(&other.edges)
                .all(|(a, b)| (a - b).abs() <= SAME)
    }
}

type Cell<'a> = Vec<(Point, &'a Item)>;

struct Line<'a> {
    row: Row,
    cells: Vec<Cell<'a>>,
}

fn middle(own: &Lettering) -> Point {
    let [x, y] = own.at;
    let half = own.height / 2.0;
    let side = 0.6 * half;
    let up = match own.anchor {
        Some(1..=3) => -half,
        Some(4..=6) => 0.0,
        _ => half,
    };
    let along = match own.anchor {
        Some(2 | 5 | 8) => 0.0,
        Some(3 | 6 | 9) => -side,
        _ => side,
    };
    let (sin, cos) = own.rotation.to_radians().sin_cos();
    Point::new(x + along * cos - up * sin, y + along * sin + up * cos)
}

fn height(item: &Item) -> f64 {
    match &item.mark {
        Mark::Text(own) => own.height,
        _ => 0.0,
    }
}

fn level(a: &(Point, &Item), b: &(Point, &Item)) -> bool {
    (a.0.y - b.0.y).abs() <= 0.5 * height(a.1).max(height(b.1))
}

impl Line<'_> {
    fn stacked(&self) -> bool {
        let several: Vec<&Cell<'_>> = self
            .cells
            .iter()
            .filter(|own| {
                own.first()
                    .zip(own.last())
                    .is_some_and(|(a, b)| !level(a, b))
            })
            .collect();
        several.iter().enumerate().any(|(index, one)| {
            let others = several.iter().skip(index.saturating_add(1)).copied();
            others
                .flatten()
                .filter(|own| one.iter().any(|a| level(a, own)))
                .count()
                > 1
        })
    }

    fn crowded(&self) -> bool {
        self.cells
            .iter()
            .any(|own| own.iter().zip(own.iter().skip(1)).any(|(a, b)| level(a, b)))
    }

    fn many(&self) -> usize {
        self.cells
            .iter()
            .map(Vec::len)
            .fold(0usize, usize::saturating_add)
    }
}

struct Table<'a> {
    lines: Vec<Line<'a>>,
}

enum Reading {
    Table,
    Unclear,
    Loose,
}

impl Table<'_> {
    fn reading(&self) -> Reading {
        let full = self.lines.iter().filter(|own| own.many() > 0).count();
        if full < FEWEST_ROWS {
            return Reading::Loose;
        }
        let crowded = self.lines.iter().filter(|own| own.crowded()).count();
        let columns = self.lines.first().map_or(0, |own| own.cells.len());
        if crowded >= FEWEST_ROWS || self.lines.iter().any(Line::stacked) {
            Reading::Unclear
        } else if columns < FEWEST_COLUMNS {
            Reading::Loose
        } else {
            Reading::Table
        }
    }

    fn area(&self) -> Option<BBox> {
        let (first, last) = self.lines.first().zip(self.lines.last())?;
        let (left, right) = first.row.edges.first().zip(first.row.edges.last())?;
        Some(BBox {
            min: Point::new(*left, last.row.low),
            max: Point::new(*right, first.row.high),
        })
    }
}

fn tables<'a>(items: &'a [Item]) -> Vec<Table<'a>> {
    let mut texts: Vec<(Point, &'a Item)> = items
        .iter()
        .filter_map(|item| match &item.mark {
            Mark::Text(own) => Some((middle(own), item)),
            _ => None,
        })
        .filter(|(spot, _)| spot.x.is_finite() && spot.y.is_finite())
        .collect();
    if texts.len() < FEWEST_ROWS {
        return Vec::new();
    }
    texts.sort_by(|(a, _), (b, _)| b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x)));
    let grid = Grid::of(items);
    let mut out: Vec<Table<'a>> = Vec::new();
    for (spot, item) in texts {
        let held = out
            .iter_mut()
            .flat_map(|own| own.lines.iter_mut())
            .find(|own| own.row.holds(spot));
        if let Some(line) = held {
            fill(line, spot, item);
            continue;
        }
        let Some(row) = grid.row(spot) else {
            continue;
        };
        let mut lines = vec![Line {
            cells: row.edges.iter().skip(1).map(|_| Vec::new()).collect(),
            row,
        }];
        while let Some(last) = lines.last() {
            let Some(x) = last.row.edges.first() else {
                break;
            };
            let under = grid.row(Point::new(x + STEP, last.row.low - STEP));
            let Some(row) = under.filter(|own| own.below(&last.row) && own.low < last.row.low)
            else {
                break;
            };
            lines.push(Line {
                cells: row.edges.iter().skip(1).map(|_| Vec::new()).collect(),
                row,
            });
        }
        if let Some(first) = lines.first_mut() {
            fill(first, spot, item);
        }
        out.push(Table { lines });
    }
    for table in &mut out {
        while table.lines.last().is_some_and(|own| own.many() == 0) {
            table.lines.pop();
        }
    }
    out
}

fn fill<'a>(line: &mut Line<'a>, spot: Point, item: &'a Item) {
    let past = line.row.edges.iter().filter(|x| **x <= spot.x).count();
    if let Some(cell) = line.cells.get_mut(past.saturating_sub(1)) {
        cell.push((spot, item));
    }
}

fn said(cell: &Cell<'_>) -> String {
    let all: Vec<String> = cell
        .iter()
        .filter_map(|(_, item)| match &item.mark {
            Mark::Text(own) => Some(format!(
                "{} {}",
                handle(&item.look.handle),
                quote(&own.text, TEXT_MOST)
            )),
            _ => None,
        })
        .collect();
    if all.is_empty() {
        "-".to_owned()
    } else {
        all.join(" ")
    }
}

fn worded(cell: &Cell<'_>) -> String {
    let all: Vec<&str> = cell
        .iter()
        .filter_map(|(_, item)| match &item.mark {
            Mark::Text(own) => Some(own.text.as_str()),
            _ => None,
        })
        .collect();
    if all.is_empty() {
        "-".to_owned()
    } else {
        quote(&all.join(" "), TEXT_MOST)
    }
}

impl<'a> Page<'a> {
    pub(super) fn placed_tables(
        &mut self,
        space: &str,
        items: &'a [Item],
        blocks: &Blocks<'a>,
    ) -> HashSet<&'a str> {
        let mut used = HashSet::new();
        let place = if space.is_empty() {
            String::new()
        } else {
            format!(" in {space}")
        };
        for item in items {
            let held = tables(blocks.table(&item.mark));
            if held.is_empty() {
                continue;
            }
            let lines: Vec<&Line<'_>> = held.iter().flat_map(|own| &own.lines).collect();
            let own = item.look.handle.as_str();
            let area = blocks.area(&item.mark).map_or_else(String::new, |area| {
                format!(" {}", super::say::area(area, ROUGH))
            });
            self.line(format_args!(
                "table {}{place}{area}, {} from the top, on layer {}; it is one item, so move or delete it whole:",
                handle(own),
                count(lines.len(), "row"),
                quote(layer(self.sheet, item), TEXT_MOST)
            ));
            for line in lines.iter().take(self.most) {
                let cells: Vec<String> = line.cells.iter().map(worded).collect();
                self.line(format_args!(" | {}", cells.join(" | ")));
            }
            let left = lines.len().saturating_sub(self.most);
            if left > 0 {
                self.line(format_args!(" +{left} more rows: raise `most`"));
            }
            self.listed = self.listed.saturating_add(1);
            used.insert(own);
        }
        used
    }

    pub(super) fn tables(&mut self, space: &str, items: &'a [Item]) -> HashSet<&'a str> {
        let mut used = HashSet::new();
        let place = if space.is_empty() {
            String::new()
        } else {
            format!(" in {space}")
        };
        for table in tables(items) {
            let Some(area) = table.area() else {
                continue;
            };
            let area = super::say::area(area, ROUGH);
            let all: Vec<&'a Item> = table
                .lines
                .iter()
                .flat_map(|own| own.cells.iter().flatten())
                .map(|(_, item)| *item)
                .collect();
            match table.reading() {
                Reading::Loose => continue,
                Reading::Unclear => {
                    self.line(format_args!(
                        "ruled rows{place} {area} hold {} but do not give each its own cell, so they are listed as loose texts",
                        count(all.len(), "text")
                    ));
                    continue;
                }
                Reading::Table => {}
            }
            let mut names: Vec<String> = all
                .iter()
                .map(|item| quote(layer(self.sheet, item), TEXT_MOST))
                .collect();
            names.sort_unstable();
            names.dedup();
            let edges = table.lines.first().map_or(&[][..], |own| &own.row.edges);
            let edges: Vec<String> = edges.iter().map(|x| num(*x, ROUGH)).collect();
            self.line(format_args!(
                "table{place} {area}, {} from the top, columns split at x {}, on layer {}:",
                count(table.lines.len(), "row"),
                edges.join(" "),
                names.join(" ")
            ));
            for line in table.lines.iter().take(self.most) {
                let cells: Vec<String> = line.cells.iter().map(said).collect();
                self.line(format_args!(" | {}", cells.join(" | ")));
                self.listed = self.listed.saturating_add(line.many());
            }
            let left = table.lines.len().saturating_sub(self.most);
            if left > 0 {
                self.line(format_args!(" +{left} more rows: raise `most`"));
            }
            used.extend(all.iter().map(|item| item.look.handle.as_str()));
        }
        used
    }
}
