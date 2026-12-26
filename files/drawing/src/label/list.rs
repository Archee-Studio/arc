use std::collections::BTreeSet;

use acadrust::entities::AttributeEntity;
use acadrust::{CadDocument, EntityType, Handle};
use arc_cad::P2;

use super::{Balloon, Hold, Line, counted, spaces};
use crate::ink::plain;
use crate::review::more::{Hand, broad};

const NUMBERED: [&str; 12] = [
    "no",
    "no.",
    "item",
    "pos",
    "pos.",
    "#",
    "part",
    "ref",
    "stt",
    "tt",
    "vt",
    "v\u{1ecb} tr\u{ed}",
];
const COUNTED: [&str; 8] = [
    "qty",
    "qty.",
    "quantity",
    "pcs",
    "q'ty",
    "count",
    "sl",
    "s\u{1ed1} l\u{1b0}\u{1ee3}ng",
];

#[derive(Clone, Debug)]
struct Word {
    text: String,
    at: P2,
    height: f64,
    hold: Hold,
    group: Handle,
}

impl Word {
    fn table(&self) -> bool {
        matches!(self.hold, Hold::Cell(..))
    }
}

fn field(own: &AttributeEntity) -> P2 {
    use acadrust::entities::attribute_definition::HorizontalAlignment as Along;
    let base = own.insertion_point;
    let wide = broad(&own.value, own.height);
    let x = match own.horizontal_alignment {
        Along::Left => base.x + wide / 2.0,
        _ => own.alignment_point.x,
    };
    P2::new(x, base.y + own.height / 2.0)
}

fn words(doc: &CadDocument) -> (Vec<Word>, Vec<(P2, P2, Handle)>) {
    let spaces = spaces(doc);
    let (mut out, mut lines) = (Vec::new(), Vec::new());
    for entity in doc.entities() {
        let common = entity.common();
        if common.invisible || !spaces.contains(&common.owner_handle) {
            continue;
        }
        let group = common.owner_handle;
        let plate = match entity {
            EntityType::Text(own) => Hand::STILL.text(own),
            EntityType::MText(own) => Hand::STILL.lines(own),
            EntityType::Insert(own) => {
                let fields = own.attributes.iter().enumerate();
                out.extend(fields.map(|(at, held)| Word {
                    text: plain(&held.value),
                    at: field(held),
                    height: held.height,
                    hold: Hold::Field(common.handle, at),
                    group,
                }));
                continue;
            }
            EntityType::Table(own) => {
                let mut y = 0.0;
                for (row, held) in own.rows.iter().enumerate() {
                    let mut x = 0.0;
                    for (column, cell) in held.cells.iter().enumerate() {
                        let text = cell.contents.first();
                        out.push(Word {
                            text: text.map_or_else(String::new, |own| plain(&own.value.text)),
                            at: P2::new(x, y),
                            height: 0.5,
                            hold: Hold::Cell(common.handle, row, column),
                            group: common.handle,
                        });
                        x += 10.0;
                    }
                    y -= 1.0;
                }
                continue;
            }
            EntityType::Line(own) => {
                lines.push((
                    P2::new(own.start.x, own.start.y),
                    P2::new(own.end.x, own.end.y),
                    group,
                ));
                continue;
            }
            EntityType::LwPolyline(own) => {
                let spots: Vec<P2> = own
                    .vertices
                    .iter()
                    .map(|one| P2::new(one.location.x, one.location.y))
                    .collect();
                let ends = spots.iter().zip(spots.iter().cycle().skip(1));
                let count = spots.len() - usize::from(!own.is_closed && !spots.is_empty());
                lines.extend(ends.take(count).map(|(a, b)| (*a, *b, group)));
                continue;
            }
            _ => continue,
        };
        out.push(Word {
            at: plate.area.middle(),
            height: plate.height,
            text: plate.text,
            hold: Hold::Text(common.handle),
            group,
        });
    }
    (out, lines)
}

fn bounds(column: &[&Word], lines: &[(P2, P2, Handle)]) -> Option<(f64, f64)> {
    let first = column.first()?;
    let (low, high) = column.iter().fold((f64::MAX, f64::MIN), |span, own| {
        (span.0.min(own.at.y), span.1.max(own.at.y))
    });
    let slack = 3.0 * first.height;
    let mut rules: Vec<(f64, f64)> = lines
        .iter()
        .filter(|(a, b, group)| {
            let held = (low - slack..high + slack).contains(&a.y);
            *group == first.group && held && (a.y - b.y).abs() < 0.01 * first.height
        })
        .map(|(a, b, _)| (a.x.min(b.x), a.x.max(b.x)))
        .collect();
    rules.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut runs: Vec<(f64, f64)> = Vec::new();
    for rule in rules {
        match runs.last_mut() {
            Some(run) if rule.0 <= run.1 + 0.01 * first.height => run.1 = run.1.max(rule.1),
            _ => runs.push(rule),
        }
    }
    runs.into_iter()
        .find(|run| (run.0..=run.1).contains(&first.at.x))
}

struct Stop {
    x: f64,
    low: f64,
    high: f64,
    group: Handle,
}

impl Stop {
    fn of(column: &[&Word]) -> Option<Self> {
        let mut held: Vec<(f64, usize)> = column
            .iter()
            .filter_map(|own| Some((own.at.y, counted(&own.text)?)))
            .collect();
        held.sort_by(|a, b| a.0.total_cmp(&b.0));
        let steps = held.iter().zip(held.iter().skip(1));
        let (up, down) = steps.fold((0, 0), |(up, down), (a, b)| {
            (
                up + usize::from(b.1 == a.1 + 1),
                down + usize::from(a.1 == b.1 + 1),
            )
        });
        let turns = up.max(down);
        let (low, high) = (held.first()?.0, held.last()?.0);
        (held.len() > 2 && turns + 2 >= held.len()).then_some(Self {
            x: column.first()?.at.x,
            low,
            high,
            group: column.first()?.group,
        })
    }

    fn parts(&self, own: &Word, other: &Word) -> bool {
        let slack = 2.0 * own.height;
        let nearer = self.x <= other.at.x && (other.at.x < own.at.x || self.x > own.at.x);
        self.group == own.group
            && (self.x - own.at.x).abs() > 1.2 * own.height
            && (self.low - slack..=self.high + slack).contains(&other.at.y)
            && nearer
    }
}

fn lined(
    column: &[&Word],
    words: &[Word],
    lines: &[(P2, P2, Handle)],
    stops: &[Stop],
) -> Vec<Line> {
    let steps = column.iter().zip(column.iter().skip(1));
    let pitch = steps
        .map(|(a, b)| (a.at.y - b.at.y).abs())
        .fold(f64::MAX, f64::min);
    let span = bounds(column, lines);
    let mut out: Vec<Line> = column
        .iter()
        .filter_map(|own| {
            Some(Line {
                number: counted(&own.text)?,
                hold: own.hold,
                at: own.at,
                cells: Vec::new(),
            })
        })
        .collect();
    for word in words {
        let own = |line: &Line| line.hold == word.hold;
        if word.text.trim().is_empty() && matches!(word.hold, Hold::Text(_)) || out.iter().any(own)
        {
            continue;
        }
        let row = match word.hold {
            Hold::Field(insert, _) => out
                .iter_mut()
                .find(|line| matches!(line.hold, Hold::Field(own, _) if own == insert)),
            _ => {
                let same = column.first().is_some_and(|own| own.group == word.group);
                let held =
                    word.table() || span.is_some_and(|span| (span.0..=span.1).contains(&word.at.x));
                let held = held
                    && !column.first().is_some_and(|own| {
                        !word.table() && stops.iter().any(|stop| stop.parts(own, word))
                    });
                let gap = |line: &Line| (line.at.y - word.at.y).abs();
                out.iter_mut()
                    .filter(|line| !matches!(line.hold, Hold::Field(..)))
                    .filter(|line| same && held && gap(line) < 0.5 * pitch)
                    .min_by(|a, b| gap(a).total_cmp(&gap(b)))
            }
        };
        if let Some(row) = row {
            row.cells.push((word.hold, word.text.clone(), word.at));
        }
    }
    let before = |line: &Line, cell: &(Hold, String, P2)| {
        matches!(cell.0, Hold::Text(_)) && cell.2.x < line.at.x
    };
    let led = out
        .iter()
        .filter(|line| line.cells.iter().any(|cell| before(line, cell)));
    if 2 * led.count() < out.len() {
        for line in &mut out {
            let at = line.at.x;
            line.cells
                .retain(|cell| !matches!(cell.0, Hold::Text(_)) || cell.2.x >= at);
        }
    }
    for line in &mut out {
        line.cells.sort_by(|a, b| a.2.x.total_cmp(&b.2.x));
    }
    out
}

fn headed(column: &[&Word], words: &[Word], names: &[&str]) -> bool {
    let (Some(first), Some(last)) = (column.first(), column.last()) else {
        return false;
    };
    words.iter().any(|word| {
        let near = [first, last]
            .iter()
            .any(|own| (own.at.y - word.at.y).abs() < 8.0 * own.height);
        word.group == first.group
            && near
            && (word.at.x - first.at.x).abs() < 2.5 * first.height
            && names.contains(&word.text.trim().to_lowercase().as_str())
    })
}

pub(super) fn list(doc: &CadDocument, balloons: &[Balloon]) -> Vec<Line> {
    let (words, lines) = words(doc);
    let taken: BTreeSet<Hold> = balloons.iter().map(|own| own.hold).collect();
    let mut columns: Vec<Vec<&Word>> = Vec::new();
    let held = |word: &&Word| counted(&word.text).is_some() && !taken.contains(&word.hold);
    for word in words.iter().filter(held) {
        let same = |column: &&mut Vec<&Word>| {
            column.first().is_some_and(|own| {
                own.group == word.group
                    && (own.height / word.height - 1.0).abs() < 0.1
                    && (own.at.x - word.at.x).abs() < 1.2 * word.height
            })
        };
        match columns.iter_mut().find(same) {
            Some(column) => column.push(word),
            None => columns.push(vec![word]),
        }
    }
    let known: BTreeSet<usize> = balloons.iter().map(|own| own.number).collect();
    let stops: Vec<Stop> = columns.iter().filter_map(|own| Stop::of(own)).collect();
    let mut best: Option<(usize, (bool, Vec<Line>))> = None;
    let mut more: Vec<(bool, Vec<Line>)> = Vec::new();
    for mut column in columns {
        column.sort_by(|a, b| b.at.y.total_cmp(&a.at.y));
        let rows = lined(&column, &words, &lines, &stops);
        let named = rows.iter().filter(|row| !row.name().is_empty()).count();
        if rows.is_empty() || 2 * named < rows.len() || headed(&column, &words, &COUNTED) {
            continue;
        }
        let values: BTreeSet<usize> = rows.iter().map(|row| row.number).collect();
        let shared = values.intersection(&known).count();
        let titled = headed(&column, &words, &NUMBERED);
        if !titled
            && (rows.len() < 2 || 2 * shared < values.len() || 3 * values.len() < 2 * rows.len())
        {
            continue;
        }
        let score = 2 * (shared + values.len()) + if titled { rows.len() } else { 0 };
        let kept = if best.as_ref().is_none_or(|own| score > own.0) {
            best.replace((score, (titled, rows))).map(|own| own.1)
        } else {
            Some((titled, rows))
        };
        more.extend(kept);
    }
    let mut out = best.map(|own| own.1.1).unwrap_or_default();
    for (titled, rows) in more {
        let shown = |row: &Line| known.contains(&row.number);
        let new = |row: &Line| !out.iter().any(|own| own.number == row.number);
        let known = rows.iter().all(shown) || titled && rows.iter().any(shown);
        if known && rows.iter().all(new) {
            out.extend(rows);
        }
    }
    out
}
