use vello_cpu::color::palette::css::{BLACK, WHITE};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{BezPath, Cap, Join, Point, Rect, Stroke};
use vello_cpu::peniko::Fill;
use vello_cpu::{Pixmap, RenderContext, Resources};

use super::dedup;
use super::font::Font;
use super::page::{Mark, Plot, Step, straight_len};
use crate::check::Told;
use crate::flat::P2;
use crate::paper::{STACK, Sheet, Words, fit_dash};

const FINE: f64 = 8.0;
const MOST: f64 = 7000.0;
const CLOSEST: f64 = 1000.0;

#[derive(Clone, Copy, Debug)]
pub struct Crop {
    pub low: P2,
    pub high: P2,
    pub wide: u32,
}

#[derive(Clone, Copy)]
pub(super) struct View {
    pub(super) left: f64,
    pub(super) top: f64,
    pub(super) scale: f64,
    pub(super) size: [u32; 2],
}

impl View {
    fn whole(sheet: &Plot) -> Self {
        let scale = FINE.min(MOST / sheet.width.max(sheet.height));
        Self {
            left: 0.0,
            top: sheet.height,
            scale,
            size: [sheet.width, sheet.height].map(|side| pixels(side * scale)),
        }
    }

    fn of(crop: &Crop) -> Result<Self, String> {
        let (wide, high) = (crop.high.x - crop.low.x, crop.high.y - crop.low.y);
        if !(wide > 0.0 && high > 0.0) {
            return Err("the crop has no size\n    fix: give a crop whose high corner is above and right of its low corner\n".to_owned());
        }
        let scale = (f64::from(crop.wide.clamp(1, 7000)) / wide)
            .min(MOST / high)
            .min(CLOSEST);
        Ok(Self {
            left: crop.low.x,
            top: crop.high.y,
            scale,
            size: [wide, high].map(|side| pixels(side * scale)),
        })
    }

    fn at(&self, p: &P2) -> Point {
        Point::new(
            (p.x - self.left) * self.scale,
            (self.top - p.y) * self.scale,
        )
    }

    fn sees(&self, steps: &[Step], reach: f64) -> bool {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        let mut take = |p: &P2| {
            let q = self.at(p);
            low = [low[0].min(q.x), low[1].min(q.y)];
            high = [high[0].max(q.x), high[1].max(q.y)];
        };
        for step in steps {
            match step {
                Step::Move(p) | Step::Line(p) => take(p),
                Step::Curve(a, b, p) => {
                    take(a);
                    take(b);
                    take(p);
                }
                Step::Close => {}
            }
        }
        let [w, h] = self.size.map(f64::from);
        high[0] >= -reach && high[1] >= -reach && low[0] <= w + reach && low[1] <= h + reach
    }

    fn trace(&self, steps: &[Step], out: &mut BezPath) {
        for step in steps {
            match step {
                Step::Move(p) => out.move_to(self.at(p)),
                Step::Line(p) => out.line_to(self.at(p)),
                Step::Curve(a, b, p) => out.curve_to(self.at(a), self.at(b), self.at(p)),
                Step::Close => out.close_path(),
            }
        }
    }

    fn path(&self, steps: &[Step]) -> BezPath {
        let mut out = BezPath::new();
        self.trace(steps, &mut out);
        out
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::as_conversions,
    reason = "a sheet is at most 7000 pixels wide"
)]
pub(super) fn pixels(value: f64) -> u32 {
    value.round().clamp(1.0, MOST) as u32
}

fn plain(text: &str) -> String {
    let words = text.split(|letter: char| letter.is_whitespace() || letter == STACK);
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

pub(super) fn stamp(sheet: &Plot) -> String {
    let mut lines = sheet.about.clone();
    lines.extend(sheet.source.clone());
    let mut seen: std::collections::HashSet<String> = lines.iter().cloned().collect();
    for mark in &sheet.marks {
        if let Mark::Text(Words { text, .. }, _) | Mark::Letters { text, .. } = mark {
            let line = format!("printed {}", plain(text));
            if seen.insert(line.clone()) {
                lines.push(line);
            }
        }
    }
    lines.join("\n")
}

#[derive(PartialEq)]
enum DashBits {
    Short([u64; 4], u8),
    Long(Vec<u64>),
}

impl DashBits {
    fn from_slice(dash: &[f64]) -> Self {
        if dash.len() <= 4 {
            let mut arr = [0_u64; 4];
            for (dst, src) in arr.iter_mut().zip(dash) {
                *dst = src.to_bits();
            }
            Self::Short(arr, u8::try_from(dash.len()).unwrap_or(0))
        } else {
            Self::Long(dash.iter().map(|part| part.to_bits()).collect())
        }
    }

    fn matches(&self, dash: &[f64]) -> bool {
        match self {
            Self::Short(arr, len) => {
                usize::from(*len) == dash.len()
                    && arr
                        .iter()
                        .take(usize::from(*len))
                        .zip(dash)
                        .all(|(&a, b)| a == b.to_bits())
            }
            Self::Long(vec) => {
                vec.len() == dash.len() && vec.iter().zip(dash).all(|(&a, b)| a == b.to_bits())
            }
        }
    }

    fn to_vec(&self) -> Vec<f64> {
        match self {
            Self::Short(arr, len) => arr
                .iter()
                .take(usize::from(*len))
                .copied()
                .map(f64::from_bits)
                .collect(),
            Self::Long(vec) => vec.iter().copied().map(f64::from_bits).collect(),
        }
    }
}

#[derive(PartialEq)]
struct Pen {
    width: u64,
    dash: DashBits,
}

struct Painter<'a> {
    ctx: RenderContext,
    view: View,
    join: Join,
    pens: Vec<(Pen, BezPath)>,
    clip: Option<BezPath>,
    font: &'a Font,
    tints: &'a [[f32; 3]],
    shade_idx: usize,
}

impl Painter<'_> {
    fn stroke(&self, width: f64, dash: &[f64], offset: f64) -> Stroke {
        let stroke = Stroke::new(width * self.view.scale).with_join(self.join);
        if dash.is_empty() {
            return stroke.with_caps(Cap::Round);
        }
        let pattern: Vec<f64> = dash.iter().map(|part| part * self.view.scale).collect();
        stroke
            .with_caps(Cap::Butt)
            .with_dashes(offset * self.view.scale, pattern)
    }

    fn line_batched(&mut self, steps: &[Step], width: f64, dash: &[f64]) {
        let width_bits = width.to_bits();
        let slot = match self
            .pens
            .iter()
            .position(|(own, _)| own.width == width_bits && own.dash.matches(dash))
        {
            Some(slot) => slot,
            None => {
                let pen = Pen {
                    width: width_bits,
                    dash: DashBits::from_slice(dash),
                };
                self.pens.push((pen, BezPath::new()));
                self.pens.len() - 1
            }
        };
        if let Some((_, path)) = self.pens.get_mut(slot) {
            self.view.trace(steps, path);
        }
    }

    fn line(&mut self, steps: &[Step], width: f64, dash: &[f64]) {
        if !self.view.sees(steps, width * self.view.scale) {
            return;
        }
        if !dash.is_empty()
            && let Some(len) = straight_len(steps)
        {
            let (fitted, offset) = fit_dash(len, dash);
            if !fitted.is_empty() {
                self.flush();
                self.ctx.set_paint(BLACK);
                self.ctx.set_stroke(self.stroke(width, &fitted, offset));
                self.ctx.stroke_path(&self.view.path(steps));
                return;
            }
            self.line_batched(steps, width, &[]);
            return;
        }
        self.line_batched(steps, width, dash);
    }

    fn flush(&mut self) {
        self.ctx.set_paint(BLACK);
        for (pen, path) in std::mem::take(&mut self.pens) {
            let dash = pen.dash.to_vec();
            self.ctx
                .set_stroke(self.stroke(f64::from_bits(pen.width), &dash, 0.0));
            self.ctx.stroke_path(&path);
        }
    }

    fn fill(&mut self, steps: &[Step], color: AlphaColor<Srgb>, rule: Fill) {
        if !self.view.sees(steps, 1.0) {
            return;
        }
        self.ctx.set_paint(color);
        self.ctx.set_fill_rule(rule);
        self.ctx.fill_path(&self.view.path(steps));
    }

    fn unclipped(&mut self, draw: impl FnOnce(&mut Self)) {
        self.flush();
        if self.clip.is_some() {
            self.ctx.pop_layer();
        }
        draw(self);
        if let Some(clip) = &self.clip {
            self.ctx.set_fill_rule(Fill::EvenOdd);
            self.ctx.push_clip_layer(clip);
        }
    }

    fn mark(&mut self, mark: &Mark) {
        match mark {
            Mark::Line { steps, width, dash } => self.line(steps, *width, dash),
            Mark::Area(steps) => self.fill(steps, BLACK, Fill::NonZero),
            Mark::EvenOdd(steps) => self.fill(steps, BLACK, Fill::EvenOdd),
            Mark::Letters { text, place } => {
                let steps = self.font.letters(text, *place);
                self.fill(&steps, BLACK, Fill::NonZero);
            }
            Mark::Text(words, halo) => {
                let line = self.font.line(words);
                let steps = self.font.outline(&line);
                if !self.view.sees(&steps, self.view.scale) {
                    return;
                }
                let mask = halo
                    .then(|| self.font.mask_steps(&line, words.height))
                    .flatten();
                self.unclipped(|painter| {
                    if let Some(quad) = mask {
                        painter.ctx.set_paint(WHITE);
                        painter.ctx.set_fill_rule(Fill::NonZero);
                        painter.ctx.fill_path(&painter.view.path(&quad));
                    }
                    painter.ctx.set_paint(BLACK);
                    painter.ctx.set_fill_rule(Fill::NonZero);
                    painter.ctx.fill_path(&painter.view.path(&steps));
                });
            }
            Mark::Shade { steps, gray } => {
                self.flush();
                let color = match self.tints.get(self.shade_idx).copied() {
                    Some([r, g, b]) => AlphaColor::new([
                        r.clamp(0.0, 1.0),
                        g.clamp(0.0, 1.0),
                        b.clamp(0.0, 1.0),
                        1.0,
                    ]),
                    None => {
                        let tone = narrow(gray.clamp(0.0, 1.0));
                        AlphaColor::new([tone, tone, tone, 1.0])
                    }
                };
                self.shade_idx += 1;
                self.fill(steps, color, Fill::EvenOdd);
            }
            Mark::Clip(steps) => {
                self.flush();
                if self.clip.is_some() {
                    self.ctx.pop_layer();
                }
                let clip = self.view.path(steps);
                self.ctx.set_fill_rule(Fill::EvenOdd);
                self.ctx.push_clip_layer(&clip);
                self.clip = Some(clip);
            }
            Mark::Free => {
                self.flush();
                if self.clip.take().is_some() {
                    self.ctx.pop_layer();
                }
            }
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "a gray level between 0 and 1"
)]
const fn narrow(value: f64) -> f32 {
    value as f32
}

fn side(value: u32) -> Result<u16, String> {
    u16::try_from(value).map_err(|err| format!("the picture is {value} pixels across: {err}\n"))
}

pub(super) fn has_color(tints: &[[f32; 3]]) -> bool {
    tints
        .iter()
        .any(|[r, g, b]| (r - g).abs() > 1e-4 || (g - b).abs() > 1e-4)
}

pub(super) fn render_pixmap(
    sheet: &Plot,
    view: View,
    tints: &[[f32; 3]],
    planned: &dedup::Plan,
    resources: &mut Resources,
) -> Result<Pixmap, String> {
    let [wide, high] = [side(view.size[0])?, side(view.size[1])?];
    let font = Font::shared()?;
    let mut painter = Painter {
        ctx: RenderContext::new(wide, high),
        view,
        join: if sheet.smooth {
            Join::Round
        } else {
            Join::Miter
        },
        pens: Vec::new(),
        clip: None,
        font,
        tints,
        shade_idx: 0,
    };
    painter.ctx.set_paint(WHITE);
    painter
        .ctx
        .fill_rect(&Rect::new(0.0, 0.0, f64::from(wide), f64::from(high)));
    dedup::each_planned(&sheet.marks, planned, |mark| painter.mark(mark));
    painter.flush();
    if painter.clip.take().is_some() {
        painter.ctx.pop_layer();
    }
    painter.ctx.flush();
    let mut map = Pixmap::new(wide, high);
    painter.ctx.render(&mut map, resources);
    Ok(map)
}

pub(super) fn render_rgba(sheet: &Plot, view: View, tints: &[[f32; 3]]) -> Result<Vec<u8>, String> {
    let planned = dedup::plan(&sheet.marks);
    let mut resources = Resources::new();
    Ok(render_pixmap(sheet, view, tints, &planned, &mut resources)?
        .data_as_u8_slice()
        .to_vec())
}

#[cfg(test)]
fn gray(sheet: &Plot, view: View) -> Result<Vec<u8>, String> {
    Ok(render_rgba(sheet, view, &[])?
        .into_iter()
        .step_by(4)
        .collect())
}

#[derive(Clone, Copy)]
enum Mode {
    Gray,
    Rgb,
}

fn encode(sheet: &Plot, view: View, rgba: &[u8], mode: Mode) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let failed = |err: png::EncodingError| format!("the picture cannot be written: {err}\n");
    let mut encoder = png::Encoder::new(&mut out, view.size[0], view.size[1]);
    encoder.set_color(match mode {
        Mode::Rgb => png::ColorType::Rgb,
        Mode::Gray => png::ColorType::Grayscale,
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let dots = pixels(view.scale * 100.0) * 10;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: dots,
        yppu: dots,
        unit: png::Unit::Meter,
    }));
    encoder
        .add_itxt_chunk("arc".to_owned(), stamp(sheet))
        .map_err(failed)?;
    let mut writer = encoder.write_header().map_err(failed)?;
    let data: Vec<u8> = match mode {
        Mode::Rgb => rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[r, g, b, _]| [r, g, b])
            .collect(),
        Mode::Gray => rgba.iter().step_by(4).copied().collect(),
    };
    writer.write_image_data(&data).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

pub(super) fn sheet_plot(sheet: &Sheet) -> Plot {
    let faults = sheet.told.iter().filter(|one| one.kind == "fault");
    let faults = faults.filter_map(Told::say);
    let mut plot = Plot::of(sheet);
    plot.about = faults.map(|say| format!("fault {}", plain(say))).collect();
    plot
}

pub fn png(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let plot = sheet_plot(sheet);
    png_plot_colored(&plot, sheet.look.shade_tints())
}

pub fn png_sheet_crop(sheet: &Sheet, crop: &Crop) -> Result<Vec<u8>, String> {
    let plot = sheet_plot(sheet);
    if crop.low.x >= plot.width
        || crop.low.y >= plot.height
        || crop.high.x <= 0.0
        || crop.high.y <= 0.0
    {
        return Err(format!(
            "crop lies outside the {:.0} x {:.0} mm sheet\n    fix: choose X in 0..{:.0} and Y in 0..{:.0}\n",
            plot.width, plot.height, plot.width, plot.height
        ));
    }
    let view = View::of(crop)?;
    let tints = sheet.look.shade_tints();
    let mode = if has_color(tints) {
        Mode::Rgb
    } else {
        Mode::Gray
    };
    encode(&plot, view, &render_rgba(&plot, view, tints)?, mode)
}

pub fn png_plot(sheet: &Plot) -> Result<Vec<u8>, String> {
    png_plot_colored(sheet, &[])
}

pub(crate) fn png_plot_colored(sheet: &Plot, tints: &[[f32; 3]]) -> Result<Vec<u8>, String> {
    let view = View::whole(sheet);
    let mode = if has_color(tints) {
        Mode::Rgb
    } else {
        Mode::Gray
    };
    encode(sheet, view, &render_rgba(sheet, view, tints)?, mode)
}

pub fn png_crop(sheet: &Plot, crop: &Crop) -> Result<Vec<u8>, String> {
    let view = View::of(crop)?;
    encode(sheet, view, &render_rgba(sheet, view, &[])?, Mode::Gray)
}

#[cfg(test)]
#[path = "png.test.rs"]
mod tests;
