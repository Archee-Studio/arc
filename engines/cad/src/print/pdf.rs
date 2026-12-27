use std::collections::BTreeMap;

use pdf_writer::types::{
    CidFontType, FontFlags, LineCapStyle, LineJoinStyle, SystemInfo, TextRenderingMode, UnicodeCmap,
};
use pdf_writer::{Content, Finish as _, Name, Pdf, Rect, Ref, Str, TextStr};

use super::dedup;
use super::font::{DATA, Font};
use super::page::{Mark, Plot, Step, straight_len};
use crate::flat::P2;
use crate::paper::{Sheet, fit_dash};

const POINT: f64 = 72.0 / 25.4;
const FACE: Name<'static> = Name(b"ArcLettering");
const LAYERS: [(Name<'static>, &str); 4] = [
    (Name(b"L0"), "Geometry"),
    (Name(b"L1"), "Hidden and Center"),
    (Name(b"L2"), "Annotations"),
    (Name(b"L3"), "Shading"),
];
const CODES: SystemInfo<'static> = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

fn switch_layer(out: &mut Content, active: &mut Option<usize>, next: Option<usize>) {
    if next != *active {
        if active.is_some() {
            out.end_marked_content();
        }
        if let Some((name, _)) = next.and_then(|idx| LAYERS.get(idx)) {
            out.begin_marked_content_with_properties(Name(b"OC"))
                .properties_named(*name);
        }
        *active = next;
    }
}

fn write_catalog(pdf: &mut Pdf, root: Ref, tree: Ref, ocgs: [Ref; 4]) {
    let mut catalog = pdf.catalog(root);
    catalog.pages(tree).lang(TextStr("en"));
    catalog
        .viewer_preferences()
        .display_doc_title(true)
        .pair(Name(b"PrintScaling"), Name(b"None"));
    let mut oc_props = catalog.insert(Name(b"OCProperties")).dict();
    let mut list = oc_props.insert(Name(b"OCGs")).array();
    for ocg_ref in ocgs {
        list.item(ocg_ref);
    }
    list.finish();
    let mut default_cfg = oc_props.insert(Name(b"D")).dict();
    default_cfg.pair(Name(b"BaseState"), Name(b"ON"));
    let mut order = default_cfg.insert(Name(b"Order")).array();
    for ocg_ref in ocgs {
        order.item(ocg_ref);
    }
    order.finish();
    default_cfg.finish();
    oc_props.finish();
    catalog.finish();
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "a PDF stores short numbers"
)]
fn small(value: f64) -> f32 {
    ((value * 1e4).round() / 1e4) as f32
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

fn layer_of(mark: &Mark) -> Option<usize> {
    match mark {
        Mark::Line { dash, .. } if !dash.is_empty() => Some(1),
        Mark::Line { .. } | Mark::Area(_) | Mark::EvenOdd(_) => Some(0),
        Mark::Text(_, _) | Mark::Letters { .. } => Some(2),
        Mark::Shade { .. } => Some(3),
        Mark::Clip(_) | Mark::Free => None,
    }
}

fn drawn(
    sheet: &Plot,
    tints: &[[f32; 3]],
    font: &Font,
    used: &mut BTreeMap<u16, (char, f64)>,
) -> Content {
    let mut out = Content::new();
    let mut codes = Vec::new();
    let mut shade_idx = 0usize;
    let mut active_layer: Option<usize> = None;
    let base_join = if sheet.smooth {
        LineJoinStyle::RoundJoin
    } else {
        LineJoinStyle::MiterJoin
    };
    out.transform([small(POINT), 0.0, 0.0, small(POINT), 0.0, 0.0]);
    if sheet.smooth {
        out.set_line_join(LineJoinStyle::RoundJoin);
    } else {
        out.set_line_join(LineJoinStyle::MiterJoin)
            .set_miter_limit(4.0);
    }
    dedup::each(&sheet.marks, |mark| {
        switch_layer(&mut out, &mut active_layer, layer_of(mark));
        match mark {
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
                let (cap, join) = if active.is_empty() {
                    (LineCapStyle::RoundCap, base_join)
                } else {
                    (LineCapStyle::ButtCap, LineJoinStyle::MiterJoin)
                };
                out.set_line_width(small(*width))
                    .set_line_cap(cap)
                    .set_line_join(join);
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
                let line = font.line(words);
                codes.clear();
                codes.reserve(line.glyphs.len().saturating_mul(2));
                for (letter, glyph, _) in &line.glyphs {
                    used.entry(glyph.0)
                        .or_insert((*letter, font.advance(*glyph)));
                    codes.extend(glyph.0.to_be_bytes());
                }
                let (way, at) = (line.way, line.start);
                let place = [way.x, way.y, -way.y, way.x, at.x, at.y].map(small);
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
            Mark::Letters { text, place } => {
                codes.clear();
                codes.reserve(text.len().saturating_mul(2));
                for letter in text.chars() {
                    let glyph = font.glyph(letter);
                    used.entry(glyph.0).or_insert((letter, font.advance(glyph)));
                    codes.extend(glyph.0.to_be_bytes());
                }
                out.begin_text();
                out.set_font(Name(b"F"), 1.0);
                out.set_text_rendering_mode(TextRenderingMode::Fill);
                out.set_text_matrix(place.map(small)).show(Str(&codes));
                out.end_text();
            }
            Mark::Shade { steps, gray } => {
                match tints.get(shade_idx).copied() {
                    Some(rgb) if !is_gray(rgb) => {
                        out.set_fill_rgb(
                            rgb[0].clamp(0.0, 1.0),
                            rgb[1].clamp(0.0, 1.0),
                            rgb[2].clamp(0.0, 1.0),
                        );
                    }
                    Some([r, _, _]) => {
                        out.set_fill_gray(r.clamp(0.0, 1.0));
                    }
                    None => {
                        out.set_fill_gray(small(*gray));
                    }
                }
                shade_idx += 1;
                trace(steps, &mut out);
                out.fill_even_odd();
                out.set_fill_gray(0.0);
            }
            Mark::Clip(steps) => {
                out.save_state();
                trace(steps, &mut out);
                out.clip_even_odd().end_path();
            }
            Mark::Free => {
                out.restore_state();
            }
        }
    });
    if active_layer.is_some() {
        out.end_marked_content();
    }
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
        .cap_height(size(font.face.capital_height().unwrap_or(730)))
        .stem_v(80.0)
        .font_file2(data);
    let mut map = UnicodeCmap::<u16>::new(Name(b"Arc"), CODES);
    for (glyph, (letter, _)) in used {
        map.pair(*glyph, *letter);
    }
    pdf.cmap(codes, &map.finish());
    pdf.stream(data, DATA);
}

pub fn pdf(sheet: &Sheet) -> Result<Vec<u8>, String> {
    pdf_plot_colored(&Plot::of(sheet), sheet.look.shade_tints())
}

pub fn pdf_plot(sheet: &Plot) -> Result<Vec<u8>, String> {
    pdf_plot_colored(sheet, &[])
}

pub fn pdf_plots(sheets: &[&Plot]) -> Result<Vec<u8>, String> {
    let bare: Vec<Page<'_>> = sheets.iter().map(|sheet| (*sheet, [].as_slice())).collect();
    paged(&bare)
}

pub fn pdf_set(sheets: &[&Sheet]) -> Result<Vec<u8>, String> {
    let plots: Vec<Plot> = sheets.iter().map(|sheet| Plot::of(sheet)).collect();
    let tints = sheets.iter().map(|sheet| sheet.look.shade_tints());
    let pages: Vec<Page<'_>> = plots.iter().zip(tints).collect();
    paged(&pages)
}

pub(crate) fn pdf_plot_colored(sheet: &Plot, tints: &[[f32; 3]]) -> Result<Vec<u8>, String> {
    paged(&[(sheet, tints)])
}

type Page<'p> = (&'p Plot, &'p [[f32; 3]]);

fn page_refs(count: usize) -> Vec<[Ref; 2]> {
    let first = [Ref::new(3), Ref::new(4)];
    let mut more = Ref::new(15);
    let rest = (1..count).map(|_| [more.bump(), more.bump()]);
    std::iter::once(first).chain(rest).collect()
}

fn leaf(
    pdf: &mut Pdf,
    sheet: &Plot,
    tree: Ref,
    [page, ink]: [Ref; 2],
    (font, ocgs): (Ref, [Ref; 4]),
) {
    let size = |side: f64| small(side * POINT);
    let bounds = Rect::new(0.0, 0.0, size(sheet.width), size(sheet.height));
    let mut one = pdf.page(page);
    one.parent(tree)
        .media_box(bounds)
        .crop_box(bounds)
        .trim_box(bounds)
        .contents(ink);
    {
        let mut resources = one.resources();
        resources.fonts().pair(Name(b"F"), font);
        let mut props = resources.insert(Name(b"Properties")).dict();
        for (ocg_ref, (name, _)) in ocgs.iter().zip(LAYERS) {
            props.pair(name, *ocg_ref);
        }
        props.finish();
        resources.finish();
    }
    one.finish();
}

fn paged(pages: &[Page<'_>]) -> Result<Vec<u8>, String> {
    let Some((sheet, _)) = pages.first() else {
        return Err("a PDF needs a sheet\n".to_owned());
    };
    let font = Font::shared()?;
    let mut used = BTreeMap::new();
    let contents: Vec<_> = pages
        .iter()
        .map(|(sheet, tints)| drawn(sheet, tints, font, &mut used).finish())
        .collect();
    let mut pdf = Pdf::new();
    let [root, tree, about] = [1, 2, 5].map(Ref::new);
    let fonts = [6, 7, 8, 9, 10].map(Ref::new);
    let ocgs = [11, 12, 13, 14].map(Ref::new);
    let refs = page_refs(pages.len());
    write_catalog(&mut pdf, root, tree, ocgs);
    let count = i32::try_from(pages.len()).map_err(|err| format!("{err}\n"))?;
    pdf.pages(tree)
        .kids(refs.iter().map(|[page, _]| *page))
        .count(count);
    for ((sheet, _), refs) in pages.iter().zip(&refs) {
        leaf(&mut pdf, sheet, tree, *refs, (fonts[0], ocgs));
    }
    for (ocg_ref, (_, label)) in ocgs.iter().zip(LAYERS) {
        let mut dict = pdf.indirect(*ocg_ref).dict();
        dict.pair(Name(b"Type"), Name(b"OCG"));
        dict.pair(Name(b"Name"), TextStr(label));
        dict.finish();
    }
    for (content, [_, ink]) in contents.iter().zip(&refs) {
        pdf.stream(*ink, content);
    }
    let title = sheet
        .source
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("Arc Engineering Drawing");
    let subject_buf;
    let subject = match sheet.about.as_slice() {
        [] => "Technical Drawing",
        [only] => only.as_str(),
        parts => {
            subject_buf = parts.join(" | ");
            subject_buf.as_str()
        }
    };
    let mut info = pdf.document_info(about);
    info.title(TextStr(title))
        .subject(TextStr(subject))
        .creator(TextStr(concat!("Arc ", env!("CARGO_PKG_VERSION"))))
        .producer(TextStr("Arc PDF Writer (ISO 32000-2)"));
    if let Some(source) = &sheet.source {
        info.keywords(TextStr(source));
    }
    info.finish();
    embed(&mut pdf, font, fonts, &used);
    Ok(pdf.finish())
}

#[cfg(test)]
#[path = "pdf.test.rs"]
mod tests;
