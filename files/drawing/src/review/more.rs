use acadrust::CadDocument;
use acadrust::entities::{AttachmentPoint, EntityType, MText, Text};
use acadrust::types::Vector3;
use arc_cad::P2;

use crate::ink::{factor, plain, unfolded, window};
use crate::ring::Area;

const LETTER: f64 = 0.6;
const PITCH: f64 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Use {
    Note,
    Size,
}

#[derive(Clone, Debug)]
pub(crate) struct Plate {
    pub(crate) text: String,
    pub(crate) area: Area,
    pub(crate) height: f64,
    pub(crate) paper: bool,
    pub(crate) level: bool,
    pub(crate) job: Use,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub(crate) sign: Option<&'static str>,
    pub(crate) drawn: bool,
    pub(crate) value: Option<f64>,
    pub(crate) text: String,
    pub(crate) datums: Vec<String>,
    pub(crate) at: P2,
}

#[derive(Debug, Default)]
pub(crate) struct More {
    pub(crate) plates: Vec<Plate>,
    pub(crate) fields: Vec<(String, String)>,
    pub(crate) frames: Vec<Frame>,
    pub(crate) datums: Vec<(String, P2)>,
    pub(crate) zoom: Option<f64>,
}

const SIGNS: [(char, &str); 14] = [
    ('a', "angularity"),
    ('b', "perpendicularity"),
    ('c', "flatness"),
    ('d', "profile of a surface"),
    ('e', "circularity"),
    ('f', "parallelism"),
    ('g', "cylindricity"),
    ('h', "circular runout"),
    ('i', "symmetry"),
    ('j', "position"),
    ('k', "profile of a line"),
    ('r', "concentricity"),
    ('t', "total runout"),
    ('u', "straightness"),
];

pub(crate) fn letters(text: &str) -> Vec<String> {
    let parts = text.split(|c: char| !c.is_ascii_alphanumeric());
    parts
        .filter(|part| part.len() == 1 && part.chars().all(|c| c.is_ascii_uppercase()))
        .map(str::to_owned)
        .collect()
}

fn coded(cell: &str) -> Option<char> {
    let low = cell.to_ascii_lowercase();
    let start = low.find("\\fgdt;")? + "\\fgdt;".len();
    low.get(start..)?.chars().next().filter(|c| *c != '}')
}

pub(crate) fn told(text: &str) -> Option<f64> {
    let text = super::value::tidy(text);
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let rest = text.get(start..)?;
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.');
    rest.get(..end.unwrap_or(rest.len()))?.parse().ok()
}

fn control(text: &str, at: P2) -> Vec<Frame> {
    let mut last: Option<char> = None;
    text.split("^J")
        .flat_map(|row| row.split('\n'))
        .filter(|row| !row.trim().is_empty())
        .filter_map(|row| {
            let mut cells = row.split("%%v");
            let head = cells.next().unwrap_or_default();
            let code = coded(head).or_else(|| last.filter(|_| head.trim().is_empty()));
            last = code;
            let rest: Vec<&str> = cells.collect();
            let value = rest.first().copied().unwrap_or_default();
            let value = value.replace("{\\Fgdt;n}", "\u{2300}");
            if code.is_none() && rest.iter().all(|cell| cell.trim().is_empty()) {
                return None;
            }
            let found = SIGNS.iter().find(|own| Some(own.0) == code);
            Some(Frame {
                sign: found.map(|own| own.1),
                drawn: code.is_some() || !plain(head).is_empty(),
                value: told(&plain(&value)),
                text: plain(&value),
                datums: rest
                    .iter()
                    .skip(2)
                    .flat_map(|cell| letters(&plain(&cell.replace("{\\Fgdt;", "{|"))))
                    .collect(),
                at,
            })
        })
        .collect()
}

fn long(text: &str, height: f64) -> (f64, f64) {
    let count = |count: usize| f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    let most = text.lines().map(|line| line.chars().count()).max();
    let rows = count(text.lines().count().max(1));
    (
        count(most.unwrap_or(0)) * LETTER * height,
        (rows - 1.0).mul_add(PITCH, 1.0) * height,
    )
}

fn area(at: P2, size: (f64, f64), anchor: (f64, f64)) -> Area {
    let low = at.shift(-anchor.0 * size.0, -anchor.1 * size.1);
    Area {
        low,
        high: low.shift(size.0, size.1),
    }
}

fn level(turn: f64) -> bool {
    turn.sin().abs() < 0.02
}

fn turned(own: Area, at: P2, turn: f64) -> Area {
    let spin = |x: f64, y: f64| {
        let (dx, dy) = (x - at.x, y - at.y);
        at.shift(
            dx.mul_add(turn.cos(), -(dy * turn.sin())),
            dx.mul_add(turn.sin(), dy * turn.cos()),
        )
    };
    let corners = [
        spin(own.low.x, own.low.y),
        spin(own.high.x, own.low.y),
        spin(own.high.x, own.high.y),
        spin(own.low.x, own.high.y),
    ];
    Area::around(corners).unwrap_or(own)
}

pub(crate) struct Hand {
    size: f64,
    paper: bool,
}

pub(crate) fn broad(text: &str, height: f64) -> f64 {
    long(text, height).0
}

impl Hand {
    pub(crate) const STILL: Self = Self {
        size: 1.0,
        paper: false,
    };

    fn spot(&self, p: Vector3) -> P2 {
        P2::new(p.x * self.size, p.y * self.size)
    }

    pub(crate) fn text(&self, own: &Text) -> Plate {
        use acadrust::entities::TextHorizontalAlignment as Along;
        use acadrust::entities::TextVerticalAlignment as Up;
        let text = plain(&own.value);
        let height = own.height * self.size;
        let (wide, high) = long(&text, height);
        let wide = wide * own.width_factor.clamp(0.3, 2.0);
        let across = match own.horizontal_alignment {
            Along::Center | Along::Middle => 0.5,
            Along::Right => 1.0,
            _ => 0.0,
        };
        let up = match own.vertical_alignment {
            Up::Middle => 0.5,
            Up::Top => 1.0,
            _ if own.horizontal_alignment == Along::Middle => 0.5,
            _ => 0.0,
        };
        let plain = across == 0.0 && up == 0.0;
        let at = own.alignment_point.filter(|_| !plain);
        let at = self.spot(at.unwrap_or(own.insertion_point));
        Plate {
            text,
            area: turned(area(at, (wide, high), (across, up)), at, own.rotation),
            height,
            paper: self.paper,
            level: level(own.rotation),
            job: Use::Note,
        }
    }

    pub(crate) fn lines(&self, own: &MText) -> Plate {
        let text = plain(&own.value);
        let height = own.height * self.size;
        let size = long(&text, height);
        let point = own.attachment_point;
        let across = match point {
            AttachmentPoint::TopCenter
            | AttachmentPoint::MiddleCenter
            | AttachmentPoint::BottomCenter => 0.5,
            AttachmentPoint::TopRight
            | AttachmentPoint::MiddleRight
            | AttachmentPoint::BottomRight => 1.0,
            _ => 0.0,
        };
        let up = match point {
            AttachmentPoint::MiddleLeft
            | AttachmentPoint::MiddleCenter
            | AttachmentPoint::MiddleRight => 0.5,
            AttachmentPoint::BottomLeft
            | AttachmentPoint::BottomCenter
            | AttachmentPoint::BottomRight => 0.0,
            _ => 1.0,
        };
        let at = self.spot(own.insertion_point);
        Plate {
            text,
            area: turned(area(at, size, (across, up)), at, own.rotation),
            height,
            paper: self.paper,
            level: level(own.rotation),
            job: Use::Note,
        }
    }
}

impl More {
    fn visit(&mut self, entity: &EntityType, hand: &Hand, doc: &CadDocument) {
        if entity.common().invisible {
            return;
        }
        match entity {
            EntityType::Text(own) => self.plates.push(hand.text(own)),
            EntityType::MText(own) => self.plates.push(hand.lines(own)),
            EntityType::Dimension(own) => {
                let base = own.base();
                let name = &base.block_name;
                let found = doc
                    .block_records
                    .iter()
                    .find(|block| !name.is_empty() && block.name.eq_ignore_ascii_case(name));
                for handle in found.iter().flat_map(|block| &block.entity_handles) {
                    let plate = match doc.get_entity(*handle) {
                        Some(EntityType::MText(own)) => hand.lines(own),
                        Some(EntityType::Text(own)) => hand.text(own),
                        _ => continue,
                    };
                    self.plates.push(Plate {
                        job: Use::Size,
                        ..plate
                    });
                }
            }
            EntityType::Insert(own) => {
                let at = hand.spot(own.insert_point);
                let datum = own.block_name.to_ascii_lowercase().contains("datum");
                for field in &own.attributes {
                    let value = plain(&field.value);
                    if datum {
                        let found = letters(&value);
                        self.datums.extend(found.into_iter().map(|one| (one, at)));
                    } else {
                        self.fields.push((field.tag.clone(), value));
                    }
                }
            }
            EntityType::Tolerance(own) => {
                let at = hand.spot(own.insertion_point);
                self.frames.extend(control(&own.text, at));
            }
            _ => {}
        }
    }

    pub(crate) fn from_doc(doc: &CadDocument) -> Self {
        let mut out = Self {
            zoom: window(doc).map(|window| window.zoom),
            ..Self::default()
        };
        let hand = Hand {
            size: factor(doc),
            paper: false,
        };
        for entity in doc.model_space_entities() {
            out.visit(entity, &hand, doc);
        }
        let hand = Hand {
            size: 1.0,
            paper: true,
        };
        for entity in doc.entities_in_block("*Paper_Space") {
            out.visit(entity, &hand, doc);
            if matches!(entity, EntityType::Insert(_) | EntityType::Table(_)) {
                for inner in unfolded(doc, entity, 0) {
                    out.visit(&inner, &hand, doc);
                }
            }
        }
        out.plates.retain(|plate| !plate.text.is_empty());
        out
    }
}
