use std::collections::BTreeMap;

use pdf_writer::types::{
    CidFontType, FontFlags, LineCapStyle, LineJoinStyle, SystemInfo, TextRenderingMode, UnicodeCmap,
};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str, TextStr};

use crate::codec::print::font::Font;
use crate::codec::print::font::subset::subset;
use crate::codec::print::page::{Mark, Plot, Step, straight_len};
use crate::codec::print::{dedup, f64_to_f32};
pub(crate) use crate::ink::flat::P2;
pub(crate) use crate::ink::paper::{Sheet, fit_dash};

const POINT: f64 = 72.0 / 25.4;
const FACE: Name<'static> = Name(b"ArcLettering");
const CODES: SystemInfo<'static> = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

fn small(value: f64) -> f32 {
    let rounded = f64_to_f32((value * 1e4).round() / 1e4);
    if rounded.is_finite() { rounded } else { 0.0 }
}

fn unit_f32(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn trace(steps: &[Step], out: &mut Content) {
    let (x, y) = (|p: &P2| small(p.x), |p: &P2| small(p.y));
    for step in steps {
        match step {
            Step::Move(p) => out.move_to(x(p), y(p)),
            Step::Line(p) => out.line_to(x(p), y(p)),
            Step::Curve(a, b, p) => out.cubic_to(x(a), y(a), x(b), y(b), x(p), y(p)),
            Step::Close => out.close_path(),
        };
    }
}

fn is_gray([r, g, b]: [f32; 3]) -> bool {
    (r - g).abs() <= 1e-4 && (g - b).abs() <= 1e-4
}

fn drawn(
    sheet: &Plot,
    tints: &[[f32; 3]],
    font: &Font,
    used: &mut BTreeMap<u16, (char, f64)>,
) -> Content {
    let mut out = Content::new();
    let mut shade_idx = 0usize;
    out.transform([small(POINT), 0.0, 0.0, small(POINT), 0.0, 0.0]);
    if sheet.smooth {
        out.set_line_join(LineJoinStyle::RoundJoin);
    }
    dedup::each(&sheet.marks, |mark| match mark {
        Mark::Line { steps, width, dash } => {
            let fitted;
            let (active, offset) = if !dash.is_empty()
                && let Some(len) = straight_len(steps)
            {
                let (next, off) = fit_dash(len, dash);
                fitted = next;
                (fitted.as_slice(), off)
            } else {
                (dash.as_slice(), 0.0)
            };
            let cap = if active.is_empty() && *width > 0.2 {
                LineCapStyle::RoundCap
            } else {
                LineCapStyle::ButtCap
            };
            out.set_line_width(small(*width)).set_line_cap(cap);
            out.set_dash_pattern(active.iter().map(|part| small(*part)), small(offset));
            trace(steps, &mut out);
            out.stroke();
        }
        Mark::Area(steps) => {
            trace(steps, &mut out);
            out.fill_nonzero();
        }
        Mark::EvenOdd(steps) => {
            trace(steps, &mut out);
            out.fill_even_odd();
        }
        Mark::Text(words, halo) => {
            let line = font.line(words, sheet.lean);
            let mut codes = Vec::new();
            for (letter, glyph, _) in &line.glyphs {
                used.insert(glyph.0, (*letter, font.advance(*glyph)));
                codes.extend(glyph.0.to_be_bytes());
            }
            let (way, at) = (line.way, line.start);
            let up = way.left().along(way, line.lean);
            let place = [way.x, way.y, up.x, up.y, at.x, at.y].map(small);
            out.save_state();
            if *halo && let Some(quad) = font.mask_steps(&line, words.height) {
                out.set_fill_gray(1.0);
                trace(&quad, &mut out);
                out.fill_nonzero();
                out.set_fill_gray(0.0);
            }
            out.begin_text();
            out.set_font(Name(b"F"), small(line.size));
            out.set_text_rendering_mode(TextRenderingMode::Fill);
            out.set_text_matrix(place).show(Str(&codes));
            out.end_text();
            out.restore_state();
        }
        Mark::Shade { steps, gray } => {
            match tints.get(shade_idx).copied() {
                Some(rgb) => {
                    let [r, g, b] = rgb.map(unit_f32);
                    if is_gray([r, g, b]) {
                        out.set_fill_gray(r);
                    } else {
                        out.set_fill_rgb(r, g, b);
                    }
                }
                None => {
                    let g = if gray.is_finite() {
                        gray.clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    out.set_fill_gray(small(g));
                }
            }
            shade_idx += 1;
            trace(steps, &mut out);
            out.fill_even_odd();
            out.set_fill_gray(0.0);
        }
    });
    out
}

fn embed(pdf: &mut Pdf, font: &Font, ids: [Ref; 5], used: &BTreeMap<u16, (char, f64)>) {
    let [whole, inner, about, codes, data] = ids;
    pdf.type0_font(whole)
        .base_font(FACE)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(inner)
        .to_unicode(codes);
    let mut cid = pdf.cid_font(inner);
    cid.subtype(CidFontType::Type2)
        .base_font(FACE)
        .system_info(CODES)
        .font_descriptor(about)
        .default_width(0.0)
        .cid_to_gid_map_predefined(Name(b"Identity"));
    let mut widths = cid.widths();
    for (glyph, (_, advance)) in used {
        widths.consecutive(*glyph, [small(advance * 1000.0)]);
    }
    widths.finish();
    cid.finish();
    let scale = 1000.0 / font.units();
    let size = |value: i16| small(f64::from(value) * scale);
    let area = font.face.global_bounding_box();
    pdf.font_descriptor(about)
        .name(FACE)
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(Rect::new(
            size(area.x_min),
            size(area.y_min),
            size(area.x_max),
            size(area.y_max),
        ))
        .italic_angle(0.0)
        .ascent(size(font.face.ascender()))
        .descent(size(font.face.descender()))
        .cap_height(size(font.face.capital_height().unwrap_or(700)))
        .stem_v(80.0)
        .font_file2(data);
    let mut map = UnicodeCmap::<u16>::new(Name(b"Arc"), CODES);
    for (glyph, (letter, _)) in used {
        map.pair(*glyph, *letter);
    }
    pdf.cmap(codes, &map.finish());
    pdf.stream(data, &subset(&used.keys().copied().collect()));
}

pub(crate) fn pdf(sheets: &[&Sheet]) -> Result<Vec<u8>, String> {
    let plots: Vec<(Plot, &[[f32; 3]])> = sheets
        .iter()
        .map(|sheet| (Plot::of(sheet), sheet.look.shade_tints()))
        .collect();
    pdf_plot_colored(&plots)
}

pub(crate) fn pdf_plot_colored(sheets: &[(Plot, &[[f32; 3]])]) -> Result<Vec<u8>, String> {
    let sound = |side: f64| side.is_finite() && side > 0.0;
    if sheets.is_empty()
        || !sheets
            .iter()
            .all(|(sheet, _)| sound(sheet.width) && sound(sheet.height))
    {
        return Err("the sheet size must be finite and positive".to_owned());
    }
    let font = Font::shared()?;
    let mut used = BTreeMap::new();
    let mut pdf = Pdf::new();
    let [root, tree, page, ink, about] = [1, 2, 3, 4, 5].map(Ref::new);
    let fonts = [6, 7, 8, 9, 10].map(Ref::new);
    let [font_root, ..] = fonts;
    let more = (11..).step_by(2).map(|id| (Ref::new(id), Ref::new(id + 1)));
    let pages: Vec<(Ref, Ref)> = std::iter::once((page, ink))
        .chain(more)
        .take(sheets.len())
        .collect();
    let count = i32::try_from(pages.len()).map_err(|err| err.to_string())?;
    pdf.catalog(root).pages(tree);
    pdf.pages(tree)
        .kids(pages.iter().map(|(page, _)| *page))
        .count(count);
    let size = |side: f64| small(side * POINT);
    for ((sheet, tints), (page, ink)) in sheets.iter().zip(pages) {
        let content = drawn(sheet, tints, font, &mut used).finish();
        let mut one = pdf.page(page);
        one.parent(tree)
            .media_box(Rect::new(0.0, 0.0, size(sheet.width), size(sheet.height)))
            .contents(ink);
        one.resources().fonts().pair(Name(b"F"), font_root);
        one.finish();
        pdf.stream(ink, &content);
    }
    let mut info = pdf.document_info(about);
    info.creator(TextStr("Arc 0.1.0"));
    if let Some(source) = sheets.first().and_then(|(sheet, _)| sheet.source.as_ref()) {
        info.keywords(TextStr(source));
    }
    info.finish();
    embed(&mut pdf, font, fonts, &used);
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Font, Mark, P2, Plot, Step, drawn, pdf_plot_colored, small};

    #[test]
    fn small_replaces_non_finite_with_zero() {
        assert_eq!(small(f64::NAN), 0.0);
        assert_eq!(small(f64::INFINITY), 0.0);
        assert_eq!(small(f64::NEG_INFINITY), 0.0);
        assert!((small(12.345_67) - 12.3457).abs() < 1e-4);
    }

    #[test]
    fn non_positive_or_nan_sheet_size_is_rejected() {
        for (width, height) in [
            (0.0, 100.0),
            (100.0, -5.0),
            (f64::NAN, 100.0),
            (f64::INFINITY, 100.0),
        ] {
            let plot = Plot {
                width,
                height,
                ..Plot::default()
            };
            assert!(pdf_plot_colored(&[(plot, &[])]).is_err());
        }
    }

    #[test]
    fn nan_shade_does_not_emit_nan_in_pdf() {
        let plot = Plot {
            width: 100.0,
            height: 100.0,
            marks: vec![
                Mark::Shade {
                    steps: vec![
                        Step::Move(P2::new(0.0, 0.0)),
                        Step::Line(P2::new(10.0, 0.0)),
                        Step::Line(P2::new(10.0, 10.0)),
                        Step::Close,
                    ],
                    gray: f64::NAN,
                },
                Mark::Shade {
                    steps: vec![
                        Step::Move(P2::new(1.0, 1.0)),
                        Step::Line(P2::new(5.0, 1.0)),
                        Step::Line(P2::new(5.0, 5.0)),
                        Step::Close,
                    ],
                    gray: 0.5,
                },
            ],
            ..Plot::default()
        };
        if let Ok(font) = Font::shared() {
            let mut used = BTreeMap::new();
            let content = drawn(
                &plot,
                &[[0.5, 0.5, 0.5], [f32::NAN, 0.2, 0.3]],
                font,
                &mut used,
            )
            .finish();
            assert!(!content.is_empty());
            let text = String::from_utf8_lossy(&content);
            assert!(!text.contains("NaN"));
            assert!(!text.contains("nan"));
        }
    }
}
