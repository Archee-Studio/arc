use vello_cpu::color::palette::css::BLACK;
use vello_cpu::kurbo::{BezPath, Point};
use vello_cpu::peniko::Fill;
use vello_cpu::{Pixmap, RenderContext, Resources};

use super::Zone;
use crate::flat::{Ink, P2};
use crate::paper::{Anchor, Words};
use crate::print::dedup;
use crate::print::font::Font;
use crate::print::page::{Plot, Step};
use crate::print::png::{View, has_color, pixels, render_pixmap, stamp};

const COLS: usize = 3;
const MAX_ZONES: usize = 6;
const TILE_W: u32 = 600;
const TILE_H: u32 = 600;
const HEADER_H: u32 = 30;
const BODY_H: u32 = TILE_H - HEADER_H;
const BORDER: u32 = 2;
pub(super) const SHEET_W: u32 = TILE_W * 3;
pub(super) const SHEET_H: u32 = TILE_H * 2;
const HEADER_BG: [u8; 4] = [240, 242, 246, 255];
const BORDER_BG: [u8; 4] = [48, 54, 61, 255];
const EMPTY_BG: [u8; 4] = [250, 250, 251, 255];

fn usize_from_u32(value: u32) -> usize {
    usize::try_from(value).unwrap_or(0)
}

fn fill_rect_rgba(canvas: &mut [u8], x0: u32, y0: u32, w: u32, h: u32, color: [u8; 4]) {
    let cw = usize_from_u32(SHEET_W);
    let rw = usize_from_u32(w);
    let dx0 = usize_from_u32(x0);
    for dy in 0..h {
        let start = (usize_from_u32(y0 + dy) * cw + dx0) * 4;
        if let Some(row) = canvas.get_mut(start..start + rw * 4) {
            for px in row.as_chunks_mut::<4>().0 {
                *px = color;
            }
        }
    }
}

fn draw_tile_frame(canvas: &mut [u8], tx: u32, ty: u32) {
    fill_rect_rgba(canvas, tx, ty, TILE_W, BORDER, BORDER_BG);
    fill_rect_rgba(
        canvas,
        tx,
        ty + HEADER_H - BORDER,
        TILE_W,
        BORDER,
        BORDER_BG,
    );
    fill_rect_rgba(canvas, tx, ty + TILE_H - BORDER, TILE_W, BORDER, BORDER_BG);
    fill_rect_rgba(canvas, tx, ty, BORDER, TILE_H, BORDER_BG);
    fill_rect_rgba(canvas, tx + TILE_W - BORDER, ty, BORDER, TILE_H, BORDER_BG);
    fill_rect_rgba(
        canvas,
        tx + BORDER,
        ty + BORDER,
        TILE_W - BORDER * 2,
        HEADER_H - BORDER * 2,
        HEADER_BG,
    );
}

fn blit_rgba(canvas: &mut [u8], src: &[u8], [src_w, src_h]: [u32; 2], dst_x: u32, dst_y: u32) {
    let cw = usize_from_u32(SHEET_W);
    let sw = usize_from_u32(src_w);
    let sh = usize_from_u32(src_h);
    let (dx0, dy0) = (usize_from_u32(dst_x), usize_from_u32(dst_y));
    for ry in 0..sh {
        let from_start = ry * sw * 4;
        let to_start = ((dy0 + ry) * cw + dx0) * 4;
        if let (Some(from), Some(to)) = (
            src.get(from_start..from_start + sw * 4),
            canvas.get_mut(to_start..to_start + sw * 4),
        ) {
            to.copy_from_slice(from);
        }
    }
}

fn blend_pixel(dst: &mut [u8], alpha: u8) {
    let a = u16::from(alpha);
    let inv = 255_u16.saturating_sub(a);
    let [fr, fg, fb, _] = BORDER_BG;
    for (out, fg_ch) in dst.iter_mut().take(3).zip([fr, fg, fb]) {
        let mixed = (u16::from(*out) * inv + u16::from(fg_ch) * a) / 255;
        *out = u8::try_from(mixed).unwrap_or(0);
    }
}

fn blend_header_text(
    canvas: &mut [u8],
    font: &Font,
    label: &str,
    [tile_x, tile_y]: [u32; 2],
    header_map: &mut Pixmap,
    resources: &mut Resources,
) -> Result<(), String> {
    let wide = u16::try_from(TILE_W - BORDER * 2).map_err(|err| format!("{err}\n"))?;
    let high = u16::try_from(HEADER_H - BORDER * 2).map_err(|err| format!("{err}\n"))?;
    let words = Words {
        at: P2::new(10.0, f64::from(high) * 0.30),
        text: label.to_owned(),
        height: 10.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    };
    let line = font.line(&words);
    let mut path = BezPath::new();
    let max_y = f64::from(high);
    let flip = |p: P2| Point::new(p.x, max_y - p.y);
    for step in font.outline(&line) {
        match step {
            Step::Move(p) => path.move_to(flip(p)),
            Step::Line(p) => path.line_to(flip(p)),
            Step::Curve(a, b, p) => path.curve_to(flip(a), flip(b), flip(p)),
            Step::Close => path.close_path(),
        }
    }
    let mut ctx = RenderContext::new(wide, high);
    ctx.set_paint(BLACK);
    ctx.set_fill_rule(Fill::NonZero);
    ctx.fill_path(&path);
    ctx.flush();
    header_map.data_as_u8_slice_mut().fill(0);
    ctx.render(&mut *header_map, resources);
    let mask = header_map.data_as_u8_slice();
    let cw = usize_from_u32(SHEET_W);
    let (sw, sh) = (usize::from(wide), usize::from(high));
    let (dx0, dy0) = (
        usize_from_u32(tile_x + BORDER),
        usize_from_u32(tile_y + BORDER),
    );
    for ry in 0..sh {
        let src_start = ry * sw * 4;
        let dst_start = ((dy0 + ry) * cw + dx0) * 4;
        if let (Some(src_row), Some(dst_row)) = (
            mask.get(src_start..src_start + sw * 4),
            canvas.get_mut(dst_start..dst_start + sw * 4),
        ) {
            for (&[_, _, _, alpha], dst_px) in src_row
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
            {
                if alpha != 0 {
                    blend_pixel(dst_px, alpha);
                }
            }
        }
    }
    Ok(())
}

fn tile_view(zone: &Zone) -> View {
    let inner_w = TILE_W - BORDER * 2;
    let inner_h = BODY_H - BORDER;
    let zw = (zone.high.x - zone.low.x).max(1.0);
    let zh = (zone.high.y - zone.low.y).max(1.0);
    let pad = zw.max(zh) * 0.04;
    let low = P2::new(zone.low.x - pad, zone.low.y - pad);
    let high = P2::new(zone.high.x + pad, zone.high.y + pad);
    let (w, h) = (high.x - low.x, high.y - low.y);
    let scale = (f64::from(inner_w) / w).min(f64::from(inner_h) / h);
    let size = [
        pixels(w * scale).min(inner_w),
        pixels(h * scale).min(inner_h),
    ];
    View {
        left: low.x,
        top: high.y,
        scale,
        size,
    }
}

fn encode_sheet(plot: &Plot, canvas: &[u8], tints: &[[f32; 3]]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let failed = |err: png::EncodingError| format!("the zoom sheet cannot be written: {err}\n");
    let color = has_color(tints);
    let mut encoder = png::Encoder::new(&mut out, SHEET_W, SHEET_H);
    encoder.set_color(if color {
        png::ColorType::Rgb
    } else {
        png::ColorType::Grayscale
    });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .add_itxt_chunk("arc".to_owned(), stamp(plot))
        .map_err(failed)?;
    let mut writer = encoder.write_header().map_err(failed)?;
    let dots = canvas.as_chunks::<4>().0;
    let data: Vec<u8> = if color {
        let mut buf = Vec::with_capacity(dots.len() * 3);
        for &[r, g, b, _] in dots {
            buf.extend_from_slice(&[r, g, b]);
        }
        buf
    } else {
        let mut buf = Vec::with_capacity(dots.len());
        for &[r, ..] in dots {
            buf.push(r);
        }
        buf
    };
    writer.write_image_data(&data).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

pub(super) fn render_contact_sheet(
    plot: &Plot,
    zones: &[Zone],
    tints: &[[f32; 3]],
) -> Result<Vec<u8>, String> {
    let font = Font::shared()?;
    let planned = dedup::plan(&plot.marks);
    let mut resources = Resources::new();
    let header_w = u16::try_from(TILE_W - BORDER * 2).map_err(|err| format!("{err}\n"))?;
    let header_h = u16::try_from(HEADER_H - BORDER * 2).map_err(|err| format!("{err}\n"))?;
    let mut header_map = Pixmap::new(header_w, header_h);
    let mut canvas = vec![255_u8; usize_from_u32(SHEET_W) * usize_from_u32(SHEET_H) * 4];
    for slot in 0..MAX_ZONES {
        let col = u32::try_from(slot % COLS).map_err(|err| format!("{err}\n"))?;
        let row = u32::try_from(slot / COLS).map_err(|err| format!("{err}\n"))?;
        let (tx, ty) = (col * TILE_W, row * TILE_H);
        draw_tile_frame(&mut canvas, tx, ty);
        let (body_x, body_y) = (tx + BORDER, ty + HEADER_H);
        let (body_w, body_h) = (TILE_W - BORDER * 2, BODY_H - BORDER);
        if let Some(zone) = zones.get(slot) {
            let view = tile_view(zone);
            let tile_map = render_pixmap(plot, view, tints, &planned, &mut resources)?;
            let [vw, vh] = view.size;
            let off_x = body_x + body_w.saturating_sub(vw) / 2;
            let off_y = body_y + body_h.saturating_sub(vh) / 2;
            blit_rgba(
                &mut canvas,
                tile_map.data_as_u8_slice(),
                view.size,
                off_x,
                off_y,
            );
            blend_header_text(
                &mut canvas,
                font,
                &zone.label,
                [tx, ty],
                &mut header_map,
                &mut resources,
            )?;
        } else {
            fill_rect_rgba(&mut canvas, body_x, body_y, body_w, body_h, EMPTY_BG);
            let empty = if slot == 0 && zones.is_empty() {
                "Z1 empty".to_owned()
            } else {
                format!("Z{}", slot + 1)
            };
            blend_header_text(
                &mut canvas,
                font,
                &empty,
                [tx, ty],
                &mut header_map,
                &mut resources,
            )?;
        }
    }
    encode_sheet(plot, &canvas, tints)
}
