use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::place::{LOWER, TierSpec, UPPER, draw_tier};
use super::read::Look;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Item, Sign, TEXT, Tag, Words, turned, wide};

pub const CELL: f64 = 7.0;
const LOW: f64 = 5.0;
const HIGH: f64 = 10.5;
const SLOPE: f64 = 0.577_350_269_189_625_8;
pub(super) const AROUND_X: f64 = -4.0;
pub(super) const AROUND_R: f64 = 1.0;

#[derive(Debug)]
pub(crate) struct Glyph {
    pub(crate) name: &'static str,
    pub(crate) code: char,
    pub(crate) datum: bool,
}

const fn free(name: &'static str, code: char) -> Glyph {
    Glyph {
        name,
        code,
        datum: false,
    }
}

const fn tied(name: &'static str, code: char) -> Glyph {
    Glyph {
        name,
        code,
        datum: true,
    }
}

pub(crate) const SIGNS: [Glyph; 14] = [
    free("straightness", 'u'),
    free("flatness", 'c'),
    free("roundness", 'e'),
    free("cylindricity", 'g'),
    free("line profile", 'k'),
    free("surface profile", 'd'),
    tied("parallelism", 'f'),
    tied("perpendicularity", 'b'),
    tied("angularity", 'a'),
    free("position", 'j'),
    tied("concentricity", 'r'),
    tied("symmetry", 'i'),
    tied("run-out", 'h'),
    tied("total run-out", 't'),
];

pub(super) fn line(a: (f64, f64), b: (f64, f64)) -> Item {
    thin(Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)))
}

pub(super) const fn thin(path: Path2) -> Item {
    Item::Stroke(Stroke {
        ink: Ink::Dim,
        path,
    })
}

pub(super) fn arc(x: f64, y: f64, radius: f64, from: f64, sweep: f64) -> Item {
    thin(Path2::Arc {
        center: P2::new(x, y),
        radius,
        from,
        sweep,
    })
}

pub(super) fn ring(x: f64, y: f64, radius: f64) -> Item {
    arc(x, y, radius, 0.0, TAU)
}

pub(super) fn words(at: P2, text: &str, anchor: Anchor) -> Words {
    Words {
        at,
        text: text.to_owned(),
        height: TEXT,
        turn: 0.0,
        anchor,
        ink: Ink::Dim,
    }
}

fn arrowed(a: (f64, f64), b: (f64, f64)) -> [Item; 2] {
    let (tip, from) = (P2::new(b.0, b.1), P2::new(a.0, a.1));
    let base = tip.along(tip.way(from), 1.8);
    let side = tip.way(from).left();
    [
        line(a, (base.x, base.y)),
        Item::Fill(vec![tip, base.along(side, 0.45), base.along(side, -0.45)]),
    ]
}

pub(super) fn glyph_lines(name: &str) -> Vec<Item> {
    match name {
        "straightness" => vec![line((1.2, 3.5), (5.8, 3.5))],
        "flatness" => vec![
            line((0.9, 2.0), (4.5, 2.0)),
            line((4.5, 2.0), (6.1, 5.0)),
            line((6.1, 5.0), (2.5, 5.0)),
            line((2.5, 5.0), (0.9, 2.0)),
        ],
        "roundness" => vec![ring(3.5, 3.5, 1.8)],
        "cylindricity" => vec![
            ring(3.5, 3.5, 1.3),
            line((1.1, 1.4), (3.5, 5.9)),
            line((3.5, 1.1), (5.9, 5.6)),
        ],
        "line profile" => vec![arc(3.5, 2.4, 2.2, 0.0, PI)],
        "surface profile" => vec![arc(3.5, 2.4, 2.2, 0.0, PI), line((1.3, 2.4), (5.7, 2.4))],
        "parallelism" => vec![line((1.6, 1.4), (3.6, 5.6)), line((3.4, 1.4), (5.4, 5.6))],
        "perpendicularity" => vec![line((1.4, 1.6), (5.6, 1.6)), line((3.5, 1.6), (3.5, 5.6))],
        "angularity" => vec![line((1.2, 1.8), (5.8, 1.8)), line((1.2, 1.8), (5.0, 5.2))],
        "position" => vec![
            ring(3.5, 3.5, 1.4),
            line((1.1, 3.5), (5.9, 3.5)),
            line((3.5, 1.1), (3.5, 5.9)),
        ],
        "concentricity" => vec![ring(3.5, 3.5, 1.1), ring(3.5, 3.5, 2.1)],
        "symmetry" => vec![
            line((2.2, 4.8), (4.8, 4.8)),
            line((1.2, 3.5), (5.8, 3.5)),
            line((2.2, 2.2), (4.8, 2.2)),
        ],
        "run-out" => arrowed((1.9, 1.4), (4.9, 5.6)).to_vec(),
        _ => {
            let mut out = arrowed((0.9, 1.5), (3.5, 5.6)).to_vec();
            out.extend(arrowed((3.3, 1.5), (5.9, 5.6)));
            out.push(line((0.9, 1.5), (3.3, 1.5)));
            out
        }
    }
}

#[must_use]
pub fn symbol(code: char) -> Vec<Item> {
    SIGNS
        .iter()
        .find(|sign| sign.code == code)
        .map_or_else(Vec::new, |sign| glyph_lines(sign.name))
}

pub(super) struct Drawn {
    pub(super) parts: Vec<Item>,
    pub(super) tags: Vec<Tag>,
    pub(super) width: f64,
    pub(super) code: Option<String>,
}

pub(super) fn gauge(look: &Look) -> Option<Drawn> {
    let Look::Gauge {
        sign,
        value,
        round,
        material,
        zone,
        to,
        all_around,
        lower,
    } = look
    else {
        return None;
    };
    let sign = SIGNS.get(*sign)?;
    let upper = TierSpec {
        value,
        round: *round,
        material: *material,
        zone: zone.as_deref(),
        to,
        tags: &UPPER,
    };
    let mut tags = Vec::new();
    let Some(second) = lower else {
        let mut parts = glyph_lines(sign.name);
        let (walls, width, coded_ok, body_code) = draw_tier(&upper, 0.0, &mut parts, &mut tags);
        parts.extend([
            line((0.0, 0.0), (width, 0.0)),
            line((0.0, CELL), (width, CELL)),
            line((0.0, 0.0), (0.0, CELL)),
            line((CELL, 0.0), (CELL, CELL)),
        ]);
        parts.extend(walls.iter().map(|wx| line((*wx, 0.0), (*wx, CELL))));
        if *all_around {
            parts.push(ring(AROUND_X, CELL / 2.0, AROUND_R));
        }
        let code = (coded_ok && !*all_around).then(|| {
            let mut out = format!("{{\\Fgdt;{}}}%%v", sign.code);
            out.push_str(&body_code);
            out
        });
        return Some(Drawn {
            parts,
            tags,
            width,
            code,
        });
    };
    let mut parts: Vec<Item> = glyph_lines(sign.name)
        .iter()
        .map(|item| turned(item, 0.0, P2::new(0.0, CELL / 2.0)))
        .collect();
    let lower_spec = TierSpec {
        value: &second.value,
        round: second.round,
        material: second.material,
        zone: second.zone.as_deref(),
        to: &second.to,
        tags: &LOWER,
    };
    let (upper_walls, upper_end, _, _) = draw_tier(&upper, CELL, &mut parts, &mut tags);
    let (lower_walls, lower_end, _, _) = draw_tier(&lower_spec, 0.0, &mut parts, &mut tags);
    let width = upper_end.max(lower_end);
    let top = 2.0 * CELL;
    parts.extend([
        line((0.0, 0.0), (0.0, top)),
        line((CELL, 0.0), (CELL, top)),
        line((CELL, CELL), (width, CELL)),
        line((0.0, top), (upper_end, top)),
        line((0.0, 0.0), (lower_end, 0.0)),
    ]);
    parts.extend(upper_walls.iter().map(|wx| line((*wx, CELL), (*wx, top))));
    parts.extend(lower_walls.iter().map(|wx| line((*wx, 0.0), (*wx, CELL))));
    if *all_around {
        parts.push(ring(AROUND_X, CELL, AROUND_R));
    }
    Some(Drawn {
        parts,
        tags,
        width,
        code: None,
    })
}

pub(super) fn datum(letter: &str, at: P2, way: P2, stem: f64) -> Sign {
    let turn = way.y.atan2(way.x) - FRAC_PI_2;
    let half = CELL / 2.0;
    let top = 3.0 + stem;
    let parts = vec![
        Item::Fill(vec![
            P2::new(-1.75, 0.0),
            P2::new(1.75, 0.0),
            P2::new(0.0, 3.0),
        ]),
        line((0.0, 3.0), (0.0, top)),
        line((-half, top), (half, top)),
        line((half, top), (half, top + CELL)),
        line((half, top + CELL), (-half, top + CELL)),
        line((-half, top + CELL), (-half, top)),
    ];
    let center = P2::default().along(way, top + half);
    Sign {
        name: "ARC_DATUM",
        at,
        turn,
        parts,
        tags: vec![Tag {
            name: "LETTER",
            words: words(center.shift(0.0, -TEXT / 2.0), letter, Anchor::Middle),
        }],
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    }
}

pub(crate) fn finish(look: &Look, at: P2, turn: f64) -> Option<(Sign, f64)> {
    let Look::Finish {
        text,
        machined,
        around,
        process,
    } = look
    else {
        return None;
    };
    let bend = HIGH * SLOPE;
    let long = wide(text, TEXT).max(wide(process, TEXT)) + 2.0;
    let mut parts = vec![
        line((0.0, 0.0), (-LOW * SLOPE, LOW)),
        line((0.0, 0.0), (bend, HIGH)),
        line((bend, HIGH), (bend + long, HIGH)),
    ];
    match machined {
        Some(true) => parts.push(line((-LOW * SLOPE, LOW), (LOW * SLOPE, LOW))),
        Some(false) => parts.push(ring(0.0, LOW / 1.5, LOW / 3.0)),
        None => {}
    }
    if *around {
        parts.push(ring(bend, HIGH, 1.3));
    }
    let spin = |x: f64, y: f64| {
        let (sin, cos) = turn.sin_cos();
        P2::new(x.mul_add(cos, -(y * sin)), x.mul_add(sin, y * cos))
    };
    let process_y = if text.is_empty() {
        HIGH + 1.0
    } else {
        HIGH + 1.0 + TEXT + 1.2
    };
    let mut tags = Vec::new();
    for (name, text, y) in [("VALUE", text, HIGH + 1.0), ("PROCESS", process, process_y)] {
        if !text.is_empty() {
            let mut words = words(spin(bend + 1.0, y), text, Anchor::Left);
            words.turn = turn;
            tags.push(Tag { name, words });
        }
    }
    let sign = Sign {
        name: "ARC_FINISH",
        at,
        turn,
        parts,
        tags,
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    };
    Some((sign, bend + long))
}

pub(super) fn centre(text: &str, keep: Option<bool>, way: P2, knee: P2) -> (Sign, f64) {
    let reach = 4.0;
    let spot = |along: f64, up: f64| {
        let p = P2::default().along(way, along).along(way.left(), up);
        (p.x, p.y)
    };
    let mut parts = Vec::new();
    if keep.is_some() {
        parts.push(line((0.0, 0.0), spot(reach, reach * SLOPE)));
        parts.push(line((0.0, 0.0), spot(reach, -reach * SLOPE)));
    }
    if keep == Some(false) {
        parts.push(line(spot(0.0, -reach * SLOPE), spot(0.0, reach * SLOPE)));
    }
    let label = format!("ISO 6411-{text}");
    let width = wide(&label, TEXT) + 2.0;
    let end = if knee.x < 0.0 { -width } else { width };
    parts.push(line((0.0, 0.0), (knee.x, knee.y)));
    parts.push(line((knee.x, knee.y), (knee.x + end, knee.y)));
    let start = P2::new(knee.x.min(knee.x + end) + 1.0, knee.y + 1.0);
    let sign = Sign {
        name: "ARC_CENTRE",
        at: P2::default(),
        turn: 0.0,
        parts,
        tags: vec![Tag {
            name: "SIZE",
            words: words(start, &label, Anchor::Left),
        }],
        leads: Vec::new(),
        code: None,
        grid: None,
        layer: None,
    };
    (sign, width)
}

#[cfg(test)]
#[path = "draw.test.rs"]
mod tests;
