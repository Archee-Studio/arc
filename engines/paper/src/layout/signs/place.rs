use crate::lower::Value;
use arc_kernel::solid::V3;

pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Anchor, Item, TEXT, Tag, wide};
use crate::layout::signs::draw::{CELL, Drawn, line, ring, words};
use crate::layout::signs::read::{datum_parts, shown};
use crate::layout::signs::site::Site;

const CLOSE: f64 = 1e-6;
const ROW: f64 = 1.4 * TEXT;
const ROUND: f64 = 5.5;
const CROSS: f64 = 1.2;
const MOD_R: f64 = 2.15;
const MOD_H: f64 = 2.3;

pub(crate) struct TagNames {
    pub(crate) value: &'static str,
    pub(crate) material: &'static str,
    pub(crate) zone: &'static str,
    pub(crate) datum: &'static str,
    pub(crate) datum_mod: &'static str,
}

pub(crate) const UPPER: TagNames = TagNames {
    value: "VALUE",
    material: "MATERIAL",
    zone: "ZONE",
    datum: "DATUM",
    datum_mod: "DATUM_MOD",
};

pub(crate) const LOWER: TagNames = TagNames {
    value: "LOWER_VALUE",
    material: "LOWER_MATERIAL",
    zone: "LOWER_ZONE",
    datum: "LOWER_DATUM",
    datum_mod: "LOWER_DATUM_MOD",
};

pub(crate) struct TierSpec<'a> {
    pub(crate) value: &'a str,
    pub(crate) round: bool,
    pub(crate) material: Option<char>,
    pub(crate) zone: Option<&'a str>,
    pub(crate) to: &'a [String],
    pub(crate) tags: &'static TagNames,
}

fn gdt_char(code: char) -> String {
    format!("{{\\Fgdt;{code}}}")
}

fn push_circled(
    parts: &mut Vec<Item>,
    tags: &mut Vec<Tag>,
    name: &'static str,
    cursor: f64,
    y0: f64,
    letter: char,
) -> f64 {
    let cx = cursor + MOD_R;
    let cy = y0 + CELL / 2.0;
    parts.push(ring(cx, cy, MOD_R));
    let mut text = words(
        P2::new(cx, y0 + f64::midpoint(CELL, -MOD_H)),
        &letter.to_string(),
        Anchor::Middle,
    );
    text.height = MOD_H;
    tags.push(Tag { name, words: text });
    cursor + 2.0 * MOD_R
}

pub(crate) fn draw_datum(
    raw: &str,
    x: f64,
    y0: f64,
    names: &TagNames,
    parts: &mut Vec<Item>,
    tags: &mut Vec<Tag>,
) -> (f64, String) {
    let middle = y0 + f64::midpoint(CELL, -TEXT);
    let pieces = datum_parts(raw).unwrap_or_else(|_| vec![(raw.to_owned(), None)]);
    if !pieces.iter().any(|(_, kind)| kind.is_some()) {
        let width = (wide(raw, TEXT) + 3.0).max(CELL);
        tags.push(Tag {
            name: names.datum,
            words: words(P2::new(x + width / 2.0, middle), raw, Anchor::Middle),
        });
        return (x + width, raw.to_owned());
    }
    let dash_w = wide("-", TEXT);
    let content_w = pieces
        .iter()
        .enumerate()
        .fold(0.0, |sum, (idx, (letter, kind))| {
            let sep = if idx > 0 { dash_w + 0.6 } else { 0.0 };
            let circle = if kind.is_some() {
                0.6 + 2.0 * MOD_R
            } else {
                0.0
            };
            sum + sep + wide(letter, TEXT) + circle
        });
    let width = (content_w + 3.0).max(CELL);
    let mut cursor = x + (width - content_w) / 2.0;
    let mut code = String::new();
    for (idx, (letter, kind)) in pieces.iter().enumerate() {
        if idx > 0 {
            tags.push(Tag {
                name: names.datum,
                words: words(P2::new(cursor, middle), "-", Anchor::Left),
            });
            cursor += dash_w + 0.6;
            code.push('-');
        }
        tags.push(Tag {
            name: names.datum,
            words: words(P2::new(cursor, middle), letter, Anchor::Left),
        });
        cursor += wide(letter, TEXT);
        code.push_str(letter);
        if let Some(ch) = kind {
            cursor += 0.6;
            cursor = push_circled(parts, tags, names.datum_mod, cursor, y0, *ch);
            code.push_str(&gdt_char(ch.to_ascii_lowercase()));
        }
    }
    (x + width, code)
}

pub(crate) fn draw_tier(
    spec: &TierSpec<'_>,
    y0: f64,
    parts: &mut Vec<Item>,
    tags: &mut Vec<Tag>,
) -> (Vec<f64>, f64, bool, String) {
    let middle = y0 + f64::midpoint(CELL, -TEXT);
    let mut cursor = CELL + 1.5;
    let label = format!("{}{}", if spec.round { "\u{2300}" } else { "" }, spec.value);
    tags.push(Tag {
        name: spec.tags.value,
        words: words(P2::new(cursor, middle), &label, Anchor::Left),
    });
    cursor += wide(&label, TEXT);
    let mut tol_code = String::new();
    if spec.round {
        tol_code.push_str(&gdt_char('n'));
    }
    tol_code.push_str(spec.value);
    let mut coded_ok = true;
    if let Some(letter) = spec.material {
        cursor += 0.9;
        cursor = push_circled(parts, tags, spec.tags.material, cursor, y0, letter);
        tol_code.push_str(&gdt_char(letter.to_ascii_lowercase()));
    }
    if let Some(zone) = spec.zone {
        cursor += 0.9;
        match zone {
            "P" | "F" | "T" => {
                if let Some(ch) = zone.chars().next() {
                    cursor = push_circled(parts, tags, spec.tags.zone, cursor, y0, ch);
                    tol_code.push_str(&gdt_char(ch.to_ascii_lowercase()));
                }
            }
            "U" => {
                cursor = push_circled(parts, tags, spec.tags.zone, cursor, y0, 'U');
                coded_ok = false;
            }
            _ => {
                tags.push(Tag {
                    name: spec.tags.zone,
                    words: words(P2::new(cursor, middle), zone, Anchor::Left),
                });
                cursor += wide(zone, TEXT);
                coded_ok = false;
            }
        }
    }
    let mut x = cursor + 1.5;
    let mut walls = vec![x];
    if !spec.to.is_empty() {
        tol_code.push_str("%%v");
    }
    for raw in spec.to {
        let (next, datum_code) = draw_datum(raw, x, y0, spec.tags, parts, tags);
        x = next;
        walls.push(x);
        tol_code.push_str("%%v");
        tol_code.push_str(&datum_code);
    }
    (walls, x, coded_ok, tol_code)
}

fn limit(value: &Value) -> Result<(f64, String), String> {
    match value {
        Value::Number(size) if size.dims.first() != Some(&0) => {
            let plus = if size.base > 0.0 { "+" } else { "" };
            Ok((size.base, format!("{plus}{}", shown(value))))
        }
        _ => Err(
            "an edge takes a length such as -0.3 mm, or two such as [-0.3 mm, -0.1 mm]".to_owned(),
        ),
    }
}

pub(crate) fn spread(value: &Value) -> Result<Vec<String>, String> {
    let mut all = match value {
        Value::List(items) if (1..=2).contains(&items.len()) => {
            items.iter().map(limit).collect::<Result<Vec<_>, _>>()?
        }
        one => vec![limit(one)?],
    };
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(all.into_iter().map(|(_, text)| text).collect())
}

pub(crate) fn limits(values: &[String]) -> Drawn {
    let widest = values.iter().map(|text| wide(text, TEXT));
    let width = widest.fold(0.0, f64::max) + 2.0;
    let mut tags = Vec::new();
    let mut high = 1.0;
    for (text, name) in values.iter().zip(["LEAST", "MOST"]) {
        tags.push(Tag {
            name,
            words: words(P2::new(1.0, high), text, Anchor::Left),
        });
        high += ROW;
    }
    Drawn {
        parts: vec![
            line((0.0, 0.0), (0.0, high)),
            line((0.0, 0.0), (width, 0.0)),
        ],
        tags,
        width,
        code: None,
    }
}

pub(crate) fn target(name: &str, size: &str) -> Drawn {
    let above = if size.is_empty() {
        String::new()
    } else {
        format!("\u{2300}{size}")
    };
    let long = wide(&above, TEXT).max(wide(name, TEXT));
    let r = ROUND.max(long / 2.0 + 1.5);
    let middle = |name, text: &str, y| Tag {
        name,
        words: words(P2::new(r, y), text, Anchor::Middle),
    };
    let mut tags = vec![middle("NAME", name, -1.0 - TEXT)];
    if !above.is_empty() {
        tags.push(middle("SIZE", &above, 1.0));
    }
    Drawn {
        parts: vec![ring(r, 0.0, r), line((0.0, 0.0), (2.0 * r, 0.0))],
        tags,
        width: 2.0 * r,
        code: None,
    }
}

pub(crate) fn cross(at: P2) -> [Item; 2] {
    let bar = |up: f64| {
        line(
            (at.x - CROSS, up.mul_add(-CROSS, at.y)),
            (at.x + CROSS, up.mul_add(CROSS, at.y)),
        )
    };
    [bar(1.0), bar(-1.0)]
}

impl Site {
    pub(crate) fn met(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (
                Self::Ring { pose, a, b, out },
                Self::Ring {
                    a: c,
                    b: d,
                    out: away,
                    ..
                },
            ) => {
                let same = |p: &(f64, f64), q: &(f64, f64)| (p.0 - q.0).hypot(p.1 - q.1) < CLOSE;
                let at = [a, b]
                    .into_iter()
                    .find(|p| same(p, c) != same(p, d))
                    .copied()?;
                let (x, y) = (out.0 + away.0, out.1 + away.1);
                let long = x.hypot(y);
                (long > CLOSE).then_some(Self::Ring {
                    pose: *pose,
                    a: at,
                    b: at,
                    out: (x / long, y / long),
                })
            }
            (
                Self::Flat { corners, normal },
                Self::Flat {
                    corners: others,
                    normal: away,
                },
            ) => {
                let shared = |p: &&V3| others.iter().any(|q| (**p - *q).size() < CLOSE);
                let corners: Vec<V3> = corners.iter().filter(shared).copied().collect();
                let normal = *normal + *away;
                (corners.len() == 2 && normal.size() > CLOSE).then(|| Self::Flat {
                    corners,
                    normal: normal.unit(),
                })
            }
            _ => None,
        }
    }

    pub(crate) fn dotted(&self, at: Option<&Value>) -> Result<Self, String> {
        let Self::Flat { corners, normal } = self else {
            return Err("a datum target is a place on a flat face".to_owned());
        };
        let Some(at) = at else {
            return Ok(self.clone());
        };
        let Value::List(items) = at else {
            return Err("write at = [20 mm, 15 mm], across and then up".to_owned());
        };
        let [Value::Number(across), Value::Number(up)] = items.as_slice() else {
            return Err("write at = [20 mm, 15 mm], across and then up".to_owned());
        };
        let axes: Vec<V3> = [V3::X, V3::Y, V3::Z]
            .into_iter()
            .filter(|axis| axis.dot(*normal).abs() < CLOSE)
            .collect();
        let ([one, two], [first, ..]) = (axes.as_slice(), corners.as_slice()) else {
            return Err("a datum target takes `at` on a face square to the axes".to_owned());
        };
        let span = |axis: V3| {
            let all = corners.iter().map(move |p| p.dot(axis));
            let low = all.clone().fold(f64::MAX, f64::min);
            (low, all.fold(f64::MIN, f64::max) - low)
        };
        let ((left, wide), (low, high)) = (span(*one), span(*two));
        let inside = |at: f64, long: f64| (0.0..=long).contains(&at);
        if !inside(across.base, wide) || !inside(up.base, high) {
            return Err(format!(
                "the target is off its face, which is {wide:.2} by {high:.2} mm"
            ));
        }
        let flat = *normal * first.dot(*normal);
        let spot = flat + *one * (left + across.base) + *two * (low + up.base);
        Ok(Self::Flat {
            corners: vec![spot],
            normal: *normal,
        })
    }
}
