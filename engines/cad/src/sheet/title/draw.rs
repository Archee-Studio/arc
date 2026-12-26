use super::Plain;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::norm::{GLYPH_ASC, GLYPH_DESC};
use crate::paper::{Anchor, Item, Sign, Tag, Words, wide};
use crate::sheet::table::{tagged, wrap};

pub(super) const WIDTH: f64 = 140.0;
pub(super) const TITLE: f64 = 24.0;
pub(super) const ISO_W: f64 = 180.0;
pub(super) const ISO_H: f64 = 40.0;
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
    pub(in crate::sheet) fn size(&self) -> (f64, f64) {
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

    pub(in crate::sheet) fn draw(&self, low: P2, items: &mut Vec<Item>) {
        let mut ground = Ground::default();
        if self.rich {
            self.draw_iso(&mut ground);
        } else {
            self.draw_bare(&mut ground);
        }
        items.push(Item::Sign(Box::new(Sign {
            name: crate::paper::TITLE,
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

    fn draw_iso(&self, ground: &mut Ground) {
        ground.line(Ink::Frame, (0.0, 0.0), (0.0, ISO_H));
        ground.line(Ink::Frame, (0.0, ISO_H), (ISO_W, ISO_H));
        let sheet = self.sheet_text();
        let [drawn_by, drawn_on] = &self.drawn;
        let [second_by, second_on] = &self.second;
        let [approved_by, approved_on] = &self.approved;
        let has_sigs = [
            drawn_by,
            drawn_on,
            second_by,
            second_on,
            approved_by,
            approved_on,
        ]
        .iter()
        .any(|v| !v.is_empty());
        let compact = !has_sigs && self.project.is_empty();
        if compact {
            self.draw_iso_compact(ground, &sheet);
            return;
        }
        for (a, b) in [
            ((0.0, ROW_H), (ISO_W, ROW_H)),
            ((0.0, 2.0 * ROW_H), (60.0, 2.0 * ROW_H)),
            ((120.0, 2.0 * ROW_H), (ISO_W, 2.0 * ROW_H)),
            ((0.0, 3.0 * ROW_H), (ISO_W, 3.0 * ROW_H)),
            ((38.0, ROW_H), (38.0, ISO_H)),
            ((60.0, 0.0), (60.0, ISO_H)),
            ((120.0, ROW_H), (120.0, ISO_H)),
            ((150.0, 0.0), (150.0, ISO_H)),
        ] {
            ground.line(Ink::Dim, a, b);
        }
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
                (60.0, 150.0),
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

    fn draw_iso_compact(&self, ground: &mut Ground, sheet: &str) {
        let has_org = !self.organisation.is_empty();
        let has_mass = !self.mass.is_empty();
        for (a, b) in [
            ((0.0, ROW_H), (ISO_W, ROW_H)),
            ((120.0, 3.0 * ROW_H), (ISO_W, 3.0 * ROW_H)),
            ((120.0, ROW_H), (120.0, ISO_H)),
            ((150.0, 0.0), (150.0, ISO_H)),
        ] {
            ground.line(Ink::Dim, a, b);
        }
        if has_mass {
            ground.line(Ink::Dim, (120.0, 2.0 * ROW_H), (ISO_W, 2.0 * ROW_H));
        } else {
            ground.line(Ink::Dim, (150.0, 2.0 * ROW_H), (ISO_W, 2.0 * ROW_H));
        }
        if has_org {
            ground.line(Ink::Dim, (60.0, 0.0), (60.0, ROW_H));
        }
        let mut cells: Vec<(f64, Room, &str, &str, &str)> = vec![
            (30.0, (120.0, 150.0), "MATERIAL", "MATERIAL", &self.material),
            (30.0, (150.0, ISO_W), "SCALE", "SCALE", &self.scale),
            (20.0, (150.0, ISO_W), "SHEET", "SHEET", sheet),
            (10.0, (150.0, ISO_W), "UNITS", "UNITS", self.units),
            (0.0, (150.0, ISO_W), "FORMAT", "FORMAT", &self.paper),
        ];
        if has_mass {
            cells.push((20.0, (120.0, 150.0), "MASS", "MASS", &self.mass));
            cells.push((10.0, (120.0, 150.0), "QTY", "QUANTITY", &self.quantity));
        } else {
            let head_y = 27.4;
            let band = (
                ROW_H + PAD_Y,
                GLYPH_DESC.mul_add(-ISO_HEAD, head_y) - HEAD_GAP,
            );
            ground.head(
                (120.0, 150.0),
                head_y,
                (ISO_HEAD, 0.0),
                &self.tongue.say("QTY"),
            );
            ground.banded("QUANTITY", (120.0, 150.0), band, ISO_VALUE, &self.quantity);
        }
        if has_org {
            cells.push((0.0, (0.0, 60.0), "DRAWING NO.", "NUMBER", &self.number));
            cells.push((
                0.0,
                (60.0, 150.0),
                "ORGANISATION",
                "ORGANISATION",
                &self.organisation,
            ));
        } else {
            cells.push((0.0, (0.0, 150.0), "DRAWING NO.", "NUMBER", &self.number));
        }
        for (y, span, head, tag, value) in cells {
            let head_y = y + 7.4;
            let band = (y + PAD_Y, GLYPH_DESC.mul_add(-ISO_HEAD, head_y) - HEAD_GAP);
            ground.head(span, head_y, (ISO_HEAD, 0.0), &self.tongue.say(head));
            ground.banded(tag, span, band, ISO_VALUE, value);
        }
        let span = (0.0, 120.0);
        let head_y = 37.4;
        let top = GLYPH_DESC.mul_add(-ISO_HEAD, head_y) - HEAD_GAP;
        ground.head(span, head_y, (ISO_HEAD, 0.0), &self.tongue.say("TITLE"));
        if !self.note.is_empty() {
            ground.banded("NAME", span, (18.0, top), 5.0, &self.name);
            ground.banded("NOTE", span, (ROW_H + PAD_Y, 17.5), 2.8, &self.note);
            return;
        }
        ground.banded("NAME", span, (ROW_H + PAD_Y, top), 5.5, &self.name);
        ground.banded("NOTE", span, (ROW_H + PAD_Y, 17.5), 2.8, "");
    }
}
