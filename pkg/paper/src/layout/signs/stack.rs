pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Item, Tag, turned};
pub(crate) use crate::layout::rules::steer::Side;
use crate::layout::signs::draw::{AROUND_R, AROUND_X, CELL, Drawn, SIGNS, glyph_lines, line, ring};
use crate::layout::signs::place::{LOWER, TagNames, TierSpec, UPPER, draw_datum, draw_tier};
use crate::layout::signs::read::{Look, Mark};

const TIERS: [TagNames; 4] = [
    UPPER,
    LOWER,
    TagNames {
        value: "ROW3_VALUE",
        material: "ROW3_MATERIAL",
        zone: "ROW3_ZONE",
        datum: "ROW3_DATUM",
        datum_mod: "ROW3_DATUM_MOD",
    },
    TagNames {
        value: "ROW4_VALUE",
        material: "ROW4_MATERIAL",
        zone: "ROW4_ZONE",
        datum: "ROW4_DATUM",
        datum_mod: "ROW4_DATUM_MOD",
    },
];

pub(crate) enum Entry<'a> {
    Single(&'a Mark),
    Stack(Vec<&'a Mark>),
}

type GroupKey<'a> = (&'a str, &'a str, bool, bool, Option<Side>, Option<&'a str>);

fn stack_key(mark: &Mark) -> Option<GroupKey<'_>> {
    match &mark.look {
        Look::Gauge {
            all_around,
            lower: None,
            ..
        } => Some((
            mark.path.as_str(),
            mark.name.as_str(),
            mark.axis,
            *all_around,
            mark.steer.side,
            mark.steer.layer.as_deref(),
        )),
        _ => None,
    }
}

pub(crate) fn group<'a>(marks: &[&'a Mark]) -> Vec<Entry<'a>> {
    let mut keys: Vec<(GroupKey<'a>, Vec<&'a Mark>)> = Vec::new();
    let mut order: Vec<Option<usize>> = Vec::with_capacity(marks.len());
    let mut singles: Vec<&'a Mark> = Vec::new();
    for mark in marks {
        let Some(key) = stack_key(mark) else {
            order.push(None);
            singles.push(mark);
            continue;
        };
        if let Some((index, (_, bucket))) = keys
            .iter_mut()
            .enumerate()
            .find(|(_, (known, _))| *known == key)
        {
            bucket.push(mark);
            order.push(Some(index));
        } else {
            let index = keys.len();
            keys.push((key, vec![mark]));
            order.push(Some(index));
        }
    }
    let mut emitted = vec![false; keys.len()];
    let mut single_iter = singles.into_iter();
    let mut out = Vec::new();
    for slot in order {
        match slot {
            None => {
                if let Some(mark) = single_iter.next() {
                    out.push(Entry::Single(mark));
                }
            }
            Some(index) => {
                if let Some(flag) = emitted.get_mut(index)
                    && !*flag
                {
                    *flag = true;
                    if let Some((_, bucket)) = keys.get(index) {
                        if bucket.len() >= 2 {
                            out.push(Entry::Stack(bucket.clone()));
                        } else if let Some(first) = bucket.first() {
                            out.push(Entry::Single(first));
                        }
                    }
                }
            }
        }
    }
    out
}

struct Row<'a> {
    symbol: &'static str,
    value: &'a str,
    round: bool,
    material: Option<char>,
    zone: Option<&'a str>,
    to: &'a [String],
}

fn row_of(mark: &Mark) -> Option<(Row<'_>, bool)> {
    let Look::Gauge {
        sign,
        value,
        round,
        material,
        zone,
        to,
        all_around,
        lower: None,
    } = &mark.look
    else {
        return None;
    };
    let glyph = SIGNS.get(*sign)?;
    Some((
        Row {
            symbol: glyph.name,
            value: value.as_str(),
            round: *round,
            material: *material,
            zone: zone.as_deref(),
            to: to.as_slice(),
        },
        *all_around,
    ))
}

fn row_y(row_count: usize, idx: usize) -> f64 {
    let from_bottom = u32::try_from(row_count.saturating_sub(1 + idx)).unwrap_or(0);
    f64::from(from_bottom) * CELL
}

fn draw_shared(
    rows: &[Row<'_>],
    datums: &[String],
    total_h: f64,
    parts: &mut Vec<Item>,
    tags: &mut Vec<Tag>,
) -> f64 {
    let mut tol_right = CELL;
    for (idx, row) in rows.iter().enumerate() {
        let y0 = row_y(rows.len(), idx);
        let tag_names = TIERS.get(idx).unwrap_or(&LOWER);
        parts.extend(
            glyph_lines(row.symbol)
                .into_iter()
                .map(|item| turned(&item, 0.0, P2::new(0.0, y0))),
        );
        let spec = TierSpec {
            value: row.value,
            round: row.round,
            material: row.material,
            zone: row.zone,
            to: &[],
            tags: tag_names,
        };
        let (_, row_end, _, _) = draw_tier(&spec, y0, parts, tags);
        tol_right = tol_right.max(row_end);
    }
    let datum_y0 = (total_h - CELL) / 2.0;
    let mut x = tol_right;
    let mut datum_walls = vec![x];
    for raw in datums {
        let (next, _) = draw_datum(raw, x, datum_y0, &UPPER, parts, tags);
        x = next;
        datum_walls.push(x);
    }
    parts.extend([
        line((0.0, 0.0), (0.0, total_h)),
        line((CELL, 0.0), (CELL, total_h)),
        line((0.0, total_h), (x, total_h)),
        line((0.0, 0.0), (x, 0.0)),
    ]);
    parts.extend(
        datum_walls
            .iter()
            .map(|wx| line((*wx, 0.0), (*wx, total_h))),
    );
    for step in 1..rows.len() {
        let y = f64::from(u32::try_from(step).unwrap_or(0)) * CELL;
        parts.push(line((0.0, y), (tol_right, y)));
    }
    x
}

fn draw_separate(
    rows: &[Row<'_>],
    total_h: f64,
    parts: &mut Vec<Item>,
    tags: &mut Vec<Tag>,
) -> f64 {
    let mut row_ends = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let y0 = row_y(rows.len(), idx);
        let tag_names = TIERS.get(idx).unwrap_or(&LOWER);
        parts.extend(
            glyph_lines(row.symbol)
                .into_iter()
                .map(|item| turned(&item, 0.0, P2::new(0.0, y0))),
        );
        let spec = TierSpec {
            value: row.value,
            round: row.round,
            material: row.material,
            zone: row.zone,
            to: row.to,
            tags: tag_names,
        };
        let (walls, row_end, _, _) = draw_tier(&spec, y0, parts, tags);
        parts.extend(walls.iter().map(|wx| line((*wx, y0), (*wx, y0 + CELL))));
        row_ends.push(row_end);
    }
    let top_end = row_ends.first().copied().unwrap_or(CELL);
    let bot_end = row_ends.last().copied().unwrap_or(CELL);
    let width = row_ends.iter().copied().fold(CELL, f64::max);
    parts.extend([
        line((0.0, 0.0), (0.0, total_h)),
        line((CELL, 0.0), (CELL, total_h)),
        line((0.0, total_h), (top_end, total_h)),
        line((0.0, 0.0), (bot_end, 0.0)),
    ]);
    for pair in row_ends.windows(2).enumerate() {
        let (idx, &[above_end, below_end]) = pair else {
            continue;
        };
        let divider_y = row_y(rows.len(), idx);
        parts.push(line(
            (0.0, divider_y),
            (above_end.max(below_end), divider_y),
        ));
    }
    width
}

pub(crate) fn draw(marks: &[&Mark]) -> Option<(Drawn, f64)> {
    if marks.len() < 2 {
        return None;
    }
    let mut rows = Vec::with_capacity(marks.len());
    let mut all_around = false;
    for mark in marks {
        let (row, around) = row_of(mark)?;
        all_around = around;
        rows.push(row);
    }
    let total_h = f64::from(u32::try_from(rows.len()).unwrap_or(1)) * CELL;
    let shared_to = rows
        .first()
        .map(|first| first.to)
        .filter(|to| !to.is_empty())
        .filter(|to| rows.iter().all(|row| row.to == *to));
    let mut parts = Vec::new();
    let mut tags = Vec::new();
    let width = match shared_to {
        Some(datums) => draw_shared(&rows, datums, total_h, &mut parts, &mut tags),
        None => draw_separate(&rows, total_h, &mut parts, &mut tags),
    };
    if all_around {
        parts.push(ring(AROUND_X, total_h / 2.0, AROUND_R));
    }
    Some((
        Drawn {
            parts,
            tags,
            width,
            code: None,
        },
        total_h,
    ))
}
