pub(crate) mod subset;

use ttf_parser::{Face, GlyphId, OutlineBuilder};

use crate::codec::print::page::Step;
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Anchor, Words};

pub(crate) const DATA: &[u8] = include_bytes!("../../../font/ArcLettering.ttf");
pub(crate) const TALL: f64 = 1.0 / 0.7;

#[derive(Debug)]
pub(crate) struct Font {
    pub(crate) face: Face<'static>,
}

pub(crate) struct Line {
    pub(crate) start: P2,
    pub(crate) way: P2,
    pub(crate) size: f64,
    pub(crate) lean: f64,
    pub(crate) glyphs: Vec<(char, GlyphId, f64)>,
}

struct Pen<'l> {
    line: &'l Line,
    along: f64,
    unit: f64,
    last: P2,
    steps: Vec<Step>,
}

impl Font {
    pub(crate) fn shared() -> Result<&'static Self, String> {
        static FONT: std::sync::OnceLock<Result<Font, String>> = std::sync::OnceLock::new();
        match FONT.get_or_init(Self::new) {
            Ok(font) => Ok(font),
            Err(err) => Err(err.clone()),
        }
    }

    pub(crate) fn new() -> Result<Self, String> {
        let face = Face::parse(DATA, 0).map_err(|err| format!("the font is broken: {err}\n"))?;
        Ok(Self { face })
    }

    pub(crate) fn units(&self) -> f64 {
        f64::from(self.face.units_per_em())
    }

    pub(crate) fn glyph(&self, letter: char) -> GlyphId {
        self.face.glyph_index(letter).unwrap_or_default()
    }

    pub(crate) fn advance(&self, glyph: GlyphId) -> f64 {
        f64::from(self.face.glyph_hor_advance(glyph).unwrap_or(0)) / self.units()
    }

    pub(crate) fn wide(&self, text: &str, height: f64) -> f64 {
        let along = |letter| self.advance(self.glyph(letter));
        text.chars().map(along).sum::<f64>() * height * TALL
    }

    pub(crate) fn line(&self, words: &Words, lean: f64) -> Line {
        let size = words.height * TALL;
        let glyphs: Vec<_> = words
            .text
            .chars()
            .map(|letter| {
                let glyph = self.glyph(letter);
                (letter, glyph, self.advance(glyph) * size)
            })
            .collect();
        let long: f64 = glyphs.iter().map(|glyph| glyph.2).sum();
        let way = P2::new(words.turn.cos(), words.turn.sin());
        let back = match words.anchor {
            Anchor::Left => 0.0,
            Anchor::Middle => long / 2.0,
            Anchor::Right => long,
        };
        Line {
            start: words.at.along(way, -back),
            way,
            size,
            lean: lean.tan(),
            glyphs,
        }
    }

    pub(crate) fn outline(&self, line: &Line) -> Vec<Step> {
        let mut pen = Pen {
            line,
            along: 0.0,
            unit: line.size / self.units(),
            last: P2::default(),
            steps: Vec::new(),
        };
        for (_, glyph, advance) in &line.glyphs {
            let _ = self.face.outline_glyph(*glyph, &mut pen);
            pen.along += advance;
        }
        pen.steps
    }

    fn line_bounds(&self, line: &Line) -> Option<[f64; 4]> {
        let unit = line.size / self.units();
        let mut along = 0.0;
        let mut bounds: Option<[f64; 4]> = None;
        for (_, glyph, advance) in &line.glyphs {
            if let Some(bb) = self.face.glyph_bounding_box(*glyph) {
                let x0 = f64::from(bb.x_min).mul_add(unit, along);
                let x1 = f64::from(bb.x_max).mul_add(unit, along);
                let y0 = f64::from(bb.y_min) * unit;
                let y1 = f64::from(bb.y_max) * unit;
                bounds = Some(match bounds {
                    Some([lx, ly, hx, hy]) => [lx.min(x0), ly.min(y0), hx.max(x1), hy.max(y1)],
                    None => [x0, y0, x1, y1],
                });
            }
            along += advance;
        }
        bounds
    }

    pub(crate) fn glyph_box(&self, words: &Words) -> Option<(P2, P2, P2)> {
        let line = self.line(words, 0.0);
        let [lx, ly, hx, hy] = self.line_bounds(&line)?;
        let up = line.way.left();
        let at = line
            .start
            .along(line.way, f64::midpoint(lx, hx))
            .along(up, f64::midpoint(ly, hy));
        let half = P2::new((hx - lx) * 0.5, (hy - ly) * 0.5);
        Some((at, line.way, half))
    }

    pub(crate) fn mask_steps(&self, line: &Line, height: f64) -> Option<[Step; 5]> {
        let [lx, ly, hx, hy] = self.line_bounds(line)?;
        let pad = (0.10 * height).clamp(0.25, 0.40);
        let (lx, ly, hx, hy) = (lx - pad, ly - pad, hx + pad, hy + pad);
        let up = line.way.left();
        let at = |x: f64, y: f64| {
            let along = y.mul_add(line.lean, x);
            line.start.along(line.way, along).along(up, y)
        };
        Some([
            Step::Move(at(lx, ly)),
            Step::Line(at(hx, ly)),
            Step::Line(at(hx, hy)),
            Step::Line(at(lx, hy)),
            Step::Close,
        ])
    }
}

impl Pen<'_> {
    fn spot(&self, x: f32, y: f32) -> P2 {
        let up = f64::from(y) * self.unit;
        let along = up.mul_add(self.line.lean, f64::from(x).mul_add(self.unit, self.along));
        self.line
            .start
            .along(self.line.way, along)
            .along(self.line.way.left(), up)
    }
}

impl OutlineBuilder for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.last = self.spot(x, y);
        self.steps.push(Step::Move(self.last));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.last = self.spot(x, y);
        self.steps.push(Step::Line(self.last));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (middle, end) = (self.spot(x1, y1), self.spot(x, y));
        self.steps.push(Step::Curve(
            self.last.mix(middle, 2.0 / 3.0),
            end.mix(middle, 2.0 / 3.0),
            end,
        ));
        self.last = end;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.last = self.spot(x, y);
        let step = Step::Curve(self.spot(x1, y1), self.spot(x2, y2), self.last);
        self.steps.push(step);
    }

    fn close(&mut self) {
        self.steps.push(Step::Close);
    }
}
