pub(crate) use crate::ink::flat::{Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::norm::{GLYPH_ASC, GLYPH_DESC};
pub(crate) use crate::ink::paper::{Anchor, Item, Sign, Tag, Words, wide};
use crate::layout::table::title::Plain;
use crate::layout::table::{tagged, wrap};

pub(crate) const WIDTH: f64 = 140.0;
pub(crate) const TITLE: f64 = 24.0;
pub(crate) const ISO_W: f64 = 180.0;
pub(crate) const ISO_H: f64 = 40.0;
const ROW_H: f64 = 10.0;
const LEAST: f64 = 2.5;
const MIN_ISO: f64 = 1.8;
const ISO_HEAD: f64 = 1.8;
const ISO_VALUE: f64 = 2.8;
const LEAD: f64 = 1.5;
const PAD_Y: f64 = 1.55;
const HEAD_GAP: f64 = 0.25;

type Room = (f64, f64);

#[derive(Default)]
struct Ground {
    parts: Vec<Item>,
    tags: Vec<Tag>,
}

fn words((x, y): Room, height: f64, text: &str) -> Words {
    Words {
        at: P2::new(x, y),
        text: text.to_owned(),
        height,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }
}

fn fitted((left, right): Room, height: f64, text: &str) -> f64 {
    let room = (right - left - 4.0).max(0.0);
    if room <= 0.0 {
        return height;
    }
    height * (room / wide(text, height).max(room))
}

fn asc(text: &str) -> f64 {
    if text.is_ascii() { 1.0 } else { GLYPH_ASC }
}

fn band_height((low, high): Room, count: usize, top: f64) -> f64 {
    let extra = f64::from(u32::try_from(count.saturating_sub(1)).unwrap_or(u32::MAX));
    ((high - low).max(0.0) / extra.mul_add(LEAD, top + GLYPH_DESC)).max(0.0)
}

fn boxed_lines(span: Room, band: Room, max_h: f64, text: &str) -> (Vec<String>, f64) {
    let room = (span.1 - span.0 - 4.0).max(1.0);
    let top = asc(text);
    let lines = if text.contains('\n') {
        text.split('\n').map(str::to_owned).collect()
    } else {
        let one_h = fitted(span, max_h, text);
        let two_h = band_height(band, 2, top).min(max_h);
        let wrapped = wrap(text, two_h, room);
        if one_h < two_h && wrapped.len() > 1 {
            wrapped
        } else {
            vec![text.to_owned()]
        }
    };
    let cap = band_height(band, lines.len(), top).min(max_h);
    let height = lines
        .iter()
        .fold(cap, |best, line| best.min(fitted(span, cap, line)));
    (lines, height)
}

impl Ground {
    fn line(&mut self, ink: Ink, a: Room, b: Room) {
        self.parts.push(Item::Stroke(Stroke {
            ink,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        }));
    }

    fn head(&mut self, span: Room, y: f64, (height, least): (f64, f64), text: &str) {
        let height = fitted(span, height, text).max(least);
        let words = words((span.0 + 2.0, y), height, text);
        self.parts.push(Item::Words(words));
    }

    fn banded(&mut self, tag: &str, span: Room, band: Room, max_h: f64, text: &str) {
        let (lines, height) = boxed_lines(span, band, max_h, text);
        let extra = f64::from(u32::try_from(lines.len().saturating_sub(1)).unwrap_or(u32::MAX));
        let block = extra.mul_add(LEAD, asc(text) + GLYPH_DESC) * height;
        let bottom = band.0 + ((band.1 - band.0) - block) / 2.0 + GLYPH_DESC * height;
        let mut y = extra.mul_add(LEAD * height, bottom);
        for (index, line) in lines.iter().enumerate() {
            self.tags.push(Tag {
                name: tagged(tag, index),
                words: words((span.0 + 2.0, y), height, line),
            });
            y -= LEAD * height;
        }
    }
}

impl Plain {
    pub(crate) const fn draws_symbol(&self) -> bool {
        self.rich && self.projection.is_some()
    }

    pub(crate) fn size(&self) -> (f64, f64) {
        if self.rich {
            (ISO_W, ISO_H)
        } else {
            (WIDTH, TITLE)
        }
    }

    fn sheet_text(&self) -> String {
        match (self.page.is_empty(), self.pages.is_empty()) {
            (false, false) => format!("{}/{}", self.page, self.pages),
            (false, true) => self.page.clone(),
            (true, false) => self.pages.clone(),
            (true, true) => String::new(),
        }
    }

    pub(crate) fn draw(&self, low: P2, items: &mut Vec<Item>) {
        let mut ground = Ground::default();
        if self.rich {
            self.draw_iso(&mut ground);
        } else {
            self.draw_bare(&mut ground);
        }
        items.push(Item::Sign(Box::new(Sign {
            name: crate::ink::paper::TITLE,
            at: low,
            turn: 0.0,
            parts: ground.parts,
            tags: ground.tags,
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        })));
    }

    fn draw_bare(&self, ground: &mut Ground) {
        ground.line(Ink::Frame, (0.0, 0.0), (0.0, TITLE));
        ground.line(Ink::Frame, (0.0, TITLE), (WIDTH, TITLE));
        ground.line(Ink::Dim, (80.0, 0.0), (80.0, TITLE));
        ground.line(Ink::Dim, (80.0, 12.0), (WIDTH, 12.0));
        let weighed = !self.mass.is_empty();
        let low_row: &[(Room, &str, &str, &str)] = if weighed {
            ground.line(Ink::Dim, (110.0, 12.0), (110.0, TITLE));
            ground.line(Ink::Dim, (100.0, 0.0), (100.0, 12.0));
            ground.line(Ink::Dim, (120.0, 0.0), (120.0, 12.0));
            &[
                ((80.0, 100.0), "SHEET", "FORMAT", self.paper.as_str()),
                ((100.0, 120.0), "MASS", "MASS", self.mass.as_str()),
                ((120.0, WIDTH), "UNITS", "UNITS", self.units),
            ]
        } else {
            ground.line(Ink::Dim, (110.0, 0.0), (110.0, TITLE));
            &[
                ((80.0, 110.0), "SHEET", "FORMAT", self.paper.as_str()),
                ((110.0, WIDTH), "UNITS", "UNITS", self.units),
            ]
        };
        ground.banded("NAME", (1.0, 80.0), (10.5, 22.0), 5.0, &self.name);
        ground.banded("NOTE", (1.0, 80.0), (PAD_Y, 9.5), 2.5, &self.note);
        let high_row = [
            (
                (80.0, 110.0),
                "MATERIAL",
                "MATERIAL",
                self.material.as_str(),
            ),
            ((110.0, WIDTH), "SCALE", "SCALE", self.scale.as_str()),
        ];
        let high_row = high_row.iter().map(|cell| (12.0, cell));
        for (y, (span, head, tag, value)) in high_row.chain(low_row.iter().map(|cell| (0.0, cell)))
        {
            let head_y = y + 8.8;
            let band = (y + PAD_Y, GLYPH_DESC.mul_add(-LEAST, head_y) - HEAD_GAP);
            ground.banded(tag, *span, band, 3.5, value);
            let head = self.tongue.say(head);
            ground.head(*span, head_y, (LEAST, MIN_ISO), &head);
        }
    }

    fn draw_projection(&self, ground: &mut Ground, third: bool) {
        let y = 5.0;
        let (cone_x, ring_x) = if third { (136.0, 129.5) } else { (126.0, 140.5) };
        let corners = [(0.0, -2.0), (8.0, -3.5), (8.0, 3.5), (0.0, 2.0)]
            .map(|(dx, dy)| (cone_x + dx, y + dy));
        for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            ground.line(Ink::Outline, *a, *b);
        }
        let center = P2::new(ring_x, y);
        for radius in [2.0, 3.5] {
            ground.parts.push(Item::Stroke(Stroke {
                ink: Ink::Outline,
                path: Path2::Arc {
                    center,
                    radius,
                    from: 0.0,
                    sweep: std::f64::consts::TAU,
                },
            }));
        }
        ground.line(Ink::Center, (cone_x - 1.0, y), (cone_x + 9.0, y));
        ground.line(Ink::Center, (ring_x - 4.5, y), (ring_x + 4.5, y));
        ground.line(Ink::Center, (ring_x, y - 4.3), (ring_x, y + 4.3));
    }

    fn draw_iso(&self, ground: &mut Ground) {
        ground.line(Ink::Frame, (0.0, 0.0), (0.0, ISO_H));
        ground.line(Ink::Frame, (0.0, ISO_H), (ISO_W, ISO_H));
        let has_symbol = self.projection.is_some();
        for (a, b) in [
            ((0.0, ROW_H), (ISO_W, ROW_H)),
            ((0.0, 2.0 * ROW_H), (60.0, 2.0 * ROW_H)),
            ((120.0, 2.0 * ROW_H), (ISO_W, 2.0 * ROW_H)),
            ((0.0, 3.0 * ROW_H), (ISO_W, 3.0 * ROW_H)),
            ((38.0, ROW_H), (38.0, ISO_H)),
            ((60.0, 0.0), (60.0, ISO_H)),
            ((120.0, if has_symbol { 0.0 } else { ROW_H }), (120.0, ISO_H)),
            ((150.0, 0.0), (150.0, ISO_H)),
        ] {
            ground.line(Ink::Dim, a, b);
        }
        let org_end = if has_symbol { 120.0 } else { 150.0 };
        let sheet = self.sheet_text();
        let [drawn_by, drawn_on] = &self.drawn;
        let [second_by, second_on] = &self.second;
        let [approved_by, approved_on] = &self.approved;
        let second = self.second_role;
        let second_date = format!("{second}_DATE");
        let cells: [(f64, Room, &str, &str, &str); 16] = [
            (30.0, (0.0, 38.0), "DRAWN", "DRAWN", drawn_by),
            (30.0, (38.0, 60.0), "DATE", "DRAWN_DATE", drawn_on),
            (30.0, (60.0, 120.0), "PROJECT", "PROJECT", &self.project),
            (30.0, (120.0, 150.0), "MATERIAL", "MATERIAL", &self.material),
            (30.0, (150.0, ISO_W), "SCALE", "SCALE", &self.scale),
            (20.0, (0.0, 38.0), second, second, second_by),
            (20.0, (38.0, 60.0), "DATE", &second_date, second_on),
            (20.0, (120.0, 150.0), "MASS", "MASS", &self.mass),
            (20.0, (150.0, ISO_W), "SHEET", "SHEET", &sheet),
            (10.0, (0.0, 38.0), "APPROVED", "APPROVED", approved_by),
            (10.0, (38.0, 60.0), "DATE", "APPROVED_DATE", approved_on),
            (10.0, (120.0, 150.0), "QTY", "QUANTITY", &self.quantity),
            (10.0, (150.0, ISO_W), "UNITS", "UNITS", self.units),
            (0.0, (0.0, 60.0), "DRAWING NO.", "NUMBER", &self.number),
            (
                0.0,
                (60.0, org_end),
                "ORGANISATION",
                "ORGANISATION",
                &self.organisation,
            ),
            (0.0, (150.0, ISO_W), "FORMAT", "FORMAT", &self.paper),
        ];
        for (y, span, head, tag, value) in cells {
            let head_y = y + 7.4;
            let band = (y + PAD_Y, GLYPH_DESC.mul_add(-ISO_HEAD, head_y) - HEAD_GAP);
            ground.head(span, head_y, (ISO_HEAD, 0.0), &self.tongue.say(head));
            ground.banded(tag, span, band, ISO_VALUE, value);
        }
        if let Some(third) = self.projection {
            self.draw_projection(ground, third);
        }
        let span = (60.0, 120.0);
        let head_y = 27.4;
        let top = GLYPH_DESC.mul_add(-ISO_HEAD, head_y) - HEAD_GAP;
        ground.head(span, head_y, (ISO_HEAD, 0.0), &self.tongue.say("TITLE"));
        if !self.note.is_empty() {
            ground.banded("NAME", span, (16.5, top), 4.0, &self.name);
            ground.banded("NOTE", span, (ROW_H + PAD_Y, 16.0), 2.5, &self.note);
            return;
        }
        ground.banded("NAME", span, (ROW_H + PAD_Y, top), 4.5, &self.name);
        ground.banded("NOTE", span, (ROW_H + PAD_Y, 16.0), 2.5, "");
    }
}
