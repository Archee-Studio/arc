use std::f64::consts::{FRAC_PI_2, PI};

pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Anchor, Item, TEXT, Tag, turned, wide};
use crate::layout::signs::draw::{Drawn, arc, line, ring, words};

pub(crate) const WELDS: [&str; 9] = [
    "fillet", "square", "v", "bevel", "y", "u", "j", "plug", "spot",
];
const GAP: f64 = 1.6;
const SIZE: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Near,
    Far,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heading {
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub(crate) struct Joint {
    pub(crate) kind: usize,
    pub(crate) size: String,
    pub(crate) length: String,
    pub(crate) process: String,
    pub(crate) place: Place,
    pub(crate) around: bool,
    pub(crate) site: bool,
}

fn groove(kind: &str) -> Vec<Item> {
    let half = SIZE / 2.0;
    match kind {
        "fillet" => vec![
            line((0.0, 0.0), (0.0, SIZE)),
            line((0.0, SIZE), (SIZE, 0.0)),
            line((0.0, 0.0), (SIZE, 0.0)),
        ],
        "square" => vec![line((1.4, 0.0), (1.4, SIZE)), line((2.6, 0.0), (2.6, SIZE))],
        "v" => vec![
            line((half, 0.0), (0.0, SIZE)),
            line((half, 0.0), (SIZE, SIZE)),
        ],
        "bevel" => vec![
            line((1.0, 0.0), (1.0, SIZE)),
            line((1.0, 0.0), (SIZE, SIZE)),
        ],
        "y" => vec![
            line((half, 0.0), (half, 1.6)),
            line((half, 1.6), (0.2, SIZE)),
            line((half, 1.6), (SIZE - 0.2, SIZE)),
        ],
        "u" => vec![
            line((half, 0.0), (half, 1.4)),
            arc(half, 1.4 + half, half, PI, PI),
            line((0.0, 1.4 + half), (0.0, SIZE)),
            line((SIZE, 1.4 + half), (SIZE, SIZE)),
        ],
        "j" => vec![
            line((1.0, 0.0), (1.0, SIZE)),
            arc(1.0, 1.4 + half, half, -FRAC_PI_2, FRAC_PI_2),
            line((1.0 + half, 1.4 + half), (1.0 + half, SIZE)),
        ],
        "plug" => vec![
            line((0.0, 0.0), (0.0, SIZE - 1.0)),
            line((0.0, SIZE - 1.0), (SIZE, SIZE - 1.0)),
            line((SIZE, SIZE - 1.0), (SIZE, 0.0)),
        ],
        _ => vec![ring(half, half, half)],
    }
}

fn flipped(item: &Item) -> Item {
    match item {
        Item::Stroke(stroke) => {
            let mut stroke = stroke.clone();
            stroke.path = match stroke.path {
                crate::ink::flat::Path2::Line(a, b) => {
                    crate::ink::flat::Path2::Line(P2::new(a.x, -a.y), P2::new(b.x, -b.y))
                }
                crate::ink::flat::Path2::Arc {
                    center,
                    radius,
                    from,
                    sweep,
                } => crate::ink::flat::Path2::Arc {
                    center: P2::new(center.x, -center.y),
                    radius,
                    from: -from,
                    sweep: -sweep,
                },
                other => other,
            };
            Item::Stroke(stroke)
        }
        other => other.clone(),
    }
}

pub(crate) fn weld(joint: &Joint, heading: Heading) -> Drawn {
    let back = heading == Heading::Left;
    let both = joint.place == Place::Both;
    let kind = WELDS.get(joint.kind).copied().unwrap_or("fillet");
    let lead = if joint.around || joint.site { 4.0 } else { 2.0 };
    let before = wide(&joint.size, TEXT);
    let after = wide(&joint.length, TEXT);
    let mut x = if back { 2.0 } else { lead };
    let mut tags = Vec::new();
    let below = joint.place == Place::Far;
    let base = if below { -GAP } else { 0.0 };
    let y = if below { base - 1.0 - TEXT } else { 1.0 };
    let mut put = |name: &'static str, text: &str, x: f64, y: f64| {
        if !text.is_empty() {
            tags.push(Tag {
                name,
                words: words(P2::new(x, y), text, Anchor::Left),
            });
        }
    };
    put("SIZE", &joint.size, x, y);
    x += before + if joint.size.is_empty() { 0.0 } else { 1.0 };
    let shape: Vec<Item> = groove(kind)
        .iter()
        .map(|item| turned(item, 0.0, P2::new(x, 0.0)))
        .collect();
    let mut parts: Vec<Item> = Vec::new();
    let lift = P2::new(0.0, base);
    if both || !below {
        parts.extend(shape.iter().cloned());
    }
    if both || below {
        parts.extend(
            shape
                .iter()
                .map(flipped)
                .map(|item| turned(&item, 0.0, lift)),
        );
    }
    x += SIZE + 1.0;
    put("LENGTH", &joint.length, x, y);
    x += after + if back { lead } else { 2.0 };
    parts.push(line((0.0, 0.0), (x, 0.0)));
    if !both {
        let mut at = 0.0;
        while at < x {
            parts.push(line((at, -GAP), ((at + 1.8).min(x), -GAP)));
            at += 2.8;
        }
    }
    let (tip, tail, way) = if back { (x, 0.0, -1.0) } else { (0.0, x, 1.0) };
    if joint.around {
        parts.push(ring(tip, 0.0, 1.5));
    }
    if joint.site {
        parts.push(line((tip, 0.0), (tip, 7.0)));
        parts.push(Item::Fill(vec![
            P2::new(tip, 7.0),
            P2::new(tip, 4.6),
            P2::new(tip - way * 3.2, 5.8),
        ]));
    }
    if !joint.process.is_empty() {
        for up in [-2.5, 2.5] {
            parts.push(line((tail, 0.0), (way.mul_add(2.5, tail), up)));
        }
        let room = wide(&joint.process, TEXT);
        let at = if back { tail - 3.5 - room } else { tail + 3.5 };
        put("PROCESS", &joint.process, at, -TEXT / 2.0);
    }
    Drawn {
        parts,
        tags,
        width: x,
        code: None,
    }
}
