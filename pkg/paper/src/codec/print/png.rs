use vello_cpu::color::palette::css::{BLACK, WHITE};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{BezPath, Cap, Join, Point, Rect, Stroke};
use vello_cpu::peniko::Fill;
use vello_cpu::{Pixmap, RenderContext, Resources};

use crate::codec::print::font::Font;
use crate::codec::print::page::{Mark, Plot, Step, straight_len};
use crate::codec::print::{dedup, f64_to_f32};
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{STACK, Sheet, Words, fit_dash};
use crate::layout::check::Told;

const FINE: f64 = 8.0;
const MOST: f64 = 7000.0;

#[derive(Clone, Copy)]
pub(crate) struct View {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) scale: f64,
    pub(crate) size: [u32; 2],
}

impl View {
    fn whole(sheet: &Plot) -> Self {
        let wide = if sheet.width.is_finite() && sheet.width > 0.0 {
            sheet.width
        } else {
            0.0
        };
        let high = if sheet.height.is_finite() && sheet.height > 0.0 {
            sheet.height
        } else {
            0.0
        };
        let max_side = wide.max(high);
        let scale = if max_side > 0.0 {
            FINE.min(MOST / max_side)
        } else {
            FINE
        };
        Self {
            left: 0.0,
            top: high,
            scale,
            size: [wide, high].map(|side| pixels(side * scale)),
        }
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
        let mut valid = true;
        let mut take = |p: &P2| {
            let q = self.at(p);
            if !q.x.is_finite() || !q.y.is_finite() {
                valid = false;
                return;
            }
            let [lx, ly] = low;
            let [hx, hy] = high;
            low = [lx.min(q.x), ly.min(q.y)];
            high = [hx.max(q.x), hy.max(q.y)];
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
        if !valid {
            return false;
        }
        let [lx, ly] = low;
        let [hx, hy] = high;
        let [w, h] = self.size.map(f64::from);
        hx >= -reach && hy >= -reach && lx <= w + reach && ly <= h + reach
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

pub(crate) fn pixels(value: f64) -> u32 {
    if !value.is_finite() || value <= 1.0 {
        return 1;
    }
    let target = value.round().clamp(1.0, MOST);
    let mut lo = 1_u32;
    let mut hi = 7000_u32;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if f64::from(mid) < target {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn plain(text: &str) -> String {
    let words = text.split(|letter: char| letter.is_whitespace() || letter == STACK);
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ")
}

pub(crate) fn stamp(sheet: &Plot) -> String {
    let mut lines = sheet.about.clone();
    lines.extend(sheet.source.clone());
    for mark in &sheet.marks {
        if let Mark::Text(Words { text, .. }, _) = mark {
            let line = format!("printed {}", plain(text));
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    lines.join("\n")
}

#[derive(PartialEq)]
struct Pen {
    width: u64,
    dash: Vec<u64>,
}

struct Painter<'a> {
    ctx: RenderContext,
    view: View,
    join: Join,
    pens: Vec<(Pen, BezPath)>,
    font: &'a Font,
    lean: f64,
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
        let pen = Pen {
            width: width.to_bits(),
            dash: dash.iter().map(|part| part.to_bits()).collect(),
        };
        let slot = match self.pens.iter().position(|(own, _)| *own == pen) {
            Some(slot) => slot,
            None => {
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
            let dash: Vec<f64> = pen.dash.into_iter().map(f64::from_bits).collect();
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

    fn mark(&mut self, mark: &Mark) {
        match mark {
            Mark::Line { steps, width, dash } => self.line(steps, *width, dash),
            Mark::Area(steps) => self.fill(steps, BLACK, Fill::NonZero),
            Mark::EvenOdd(steps) => self.fill(steps, BLACK, Fill::EvenOdd),
            Mark::Text(words, halo) => {
                let line = self.font.line(words, self.lean);
                let steps = self.font.outline(&line);
                if !self.view.sees(&steps, self.view.scale) {
                    return;
                }
                let mask = halo
                    .then(|| self.font.mask_steps(&line, words.height))
                    .flatten();
                self.flush();
                if let Some(quad) = mask {
                    self.ctx.set_paint(WHITE);
                    self.ctx.set_fill_rule(Fill::NonZero);
                    self.ctx.fill_path(&self.view.path(&quad));
                }
                self.ctx.set_paint(BLACK);
                self.ctx.set_fill_rule(Fill::NonZero);
                self.ctx.fill_path(&self.view.path(&steps));
            }
            Mark::Shade { steps, gray } => {
                self.flush();
                let unit_f32 = |c: f32| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
                let color = match self.tints.get(self.shade_idx).copied() {
                    Some([r, g, b]) => {
                        AlphaColor::new([unit_f32(r), unit_f32(g), unit_f32(b), 1.0])
                    }
                    None => {
                        let clamped = if gray.is_finite() {
                            gray.clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let tone = f64_to_f32(clamped);
                        AlphaColor::new([tone, tone, tone, 1.0])
                    }
                };
                self.shade_idx += 1;
                self.fill(steps, color, Fill::EvenOdd);
            }
        }
    }
}

fn side(value: u32) -> Result<u16, String> {
    u16::try_from(value).map_err(|err| format!("the picture is {value} pixels across: {err}\n"))
}

pub(crate) fn has_color(tints: &[[f32; 3]]) -> bool {
    tints
        .iter()
        .any(|[r, g, b]| (r - g).abs() > 1e-4 || (g - b).abs() > 1e-4)
}

pub(crate) fn render_rgba(sheet: &Plot, view: View, tints: &[[f32; 3]]) -> Result<Vec<u8>, String> {
    let [sw, sh] = view.size;
    let [wide, high] = [side(sw)?, side(sh)?];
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
        font,
        lean: sheet.lean,
        tints,
        shade_idx: 0,
    };
    painter.ctx.set_paint(WHITE);
    painter
        .ctx
        .fill_rect(&Rect::new(0.0, 0.0, f64::from(wide), f64::from(high)));
    dedup::each(&sheet.marks, |mark| painter.mark(mark));
    painter.flush();
    painter.ctx.flush();
    let mut map = Pixmap::new(wide, high);
    painter.ctx.render(&mut map, &mut Resources::new());
    Ok(map.data_as_u8_slice().to_vec())
}

#[derive(Clone, Copy)]
enum Mode {
    Gray,
    Rgb,
}

fn encode(sheet: &Plot, view: View, rgba: &[u8], mode: Mode) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let failed = |err: png::EncodingError| format!("the picture cannot be written: {err}\n");
    let [sw, sh] = view.size;
    let mut encoder = png::Encoder::new(&mut out, sw, sh);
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

pub(crate) fn sheet_plot(sheet: &Sheet) -> Plot {
    let faults = sheet.told.iter().filter(|one| one.kind == "fault");
    let faults = faults.filter_map(Told::say);
    let mut plot = Plot::of(sheet);
    plot.about = faults.map(|say| format!("fault {}", plain(say))).collect();
    plot
}

pub(crate) fn png(sheet: &Sheet) -> Result<Vec<u8>, String> {
    let plot = sheet_plot(sheet);
    png_plot_colored(&plot, sheet.look.shade_tints())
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

#[cfg(test)]
mod tests {
    use super::{Plot, View, pixels};

    #[test]
    fn pixels_clamps_non_finite_to_one() {
        assert_eq!(pixels(f64::NAN), 1);
        assert_eq!(pixels(f64::INFINITY), 1);
        assert_eq!(pixels(f64::NEG_INFINITY), 1);
        assert_eq!(pixels(0.0), 1);
        assert_eq!(pixels(99_999.0), 7000);
    }

    #[test]
    fn whole_view_handles_zero_and_nan_dimensions() {
        let zero = View::whole(&Plot::default());
        assert_eq!(zero.size, [1, 1]);
        assert!(zero.scale.is_finite() && zero.scale > 0.0);
        let nan = View::whole(&Plot {
            width: f64::NAN,
            height: 100.0,
            ..Plot::default()
        });
        assert_eq!(nan.size.first().copied(), Some(1));
        assert!(nan.scale.is_finite() && nan.scale > 0.0);
        let nan_h = View::whole(&Plot {
            width: 100.0,
            height: f64::NAN,
            ..Plot::default()
        });
        assert!(nan_h.top.is_finite() && nan_h.scale.is_finite());
        assert_eq!(nan_h.size.get(1).copied(), Some(1));
    }
}
