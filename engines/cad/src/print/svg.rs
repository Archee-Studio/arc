use std::fmt::Write as _;

use super::dedup;
use super::font::Font;
use super::page::{Mark, Plot, Step, straight_len};
use crate::paper::fit_dash;

fn write_path(steps: &[Step], high: f64, out: &mut String) {
    for step in steps {
        match step {
            Step::Move(p) => {
                write!(out, "M{:.3} {:.3}", p.x, high - p.y).unwrap_or(());
            }
            Step::Line(p) => {
                write!(out, "L{:.3} {:.3}", p.x, high - p.y).unwrap_or(());
            }
            Step::Curve(a, b, p) => {
                write!(
                    out,
                    "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
                    a.x,
                    high - a.y,
                    b.x,
                    high - b.y,
                    p.x,
                    high - p.y
                )
                .unwrap_or(());
            }
            Step::Close => out.push('Z'),
        }
    }
}

fn write_safe(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}

fn layer_of(mark: &Mark) -> Option<&'static str> {
    match mark {
        Mark::Line { dash, .. } if !dash.is_empty() => Some("dashed"),
        Mark::Line { .. } | Mark::Area(_) | Mark::EvenOdd(_) => Some("geometry"),
        Mark::Text(_, _) | Mark::Letters { .. } => Some("annotations"),
        Mark::Shade { .. } => Some("shading"),
        Mark::Clip(_) | Mark::Free => None,
    }
}

fn put(
    mark: &Mark,
    font: &Font,
    high: f64,
    (clips, shade_idx): (&mut usize, &mut usize),
    tints: &[[f32; 3]],
    out: &mut String,
) {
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
            out.push_str("<path d=\"");
            write_path(steps, high, out);
            write!(
                out,
                "\" fill=\"none\" stroke=\"#000\" stroke-width=\"{width:.3}\""
            )
            .unwrap_or(());
            if !active.is_empty() {
                out.push_str(" stroke-dasharray=\"");
                for (idx, part) in active.iter().enumerate() {
                    if idx > 0 {
                        out.push(' ');
                    }
                    write!(out, "{part:.3}").unwrap_or(());
                }
                out.push('"');
                if offset.abs() > 1e-6 {
                    write!(out, " stroke-dashoffset=\"{offset:.3}\"").unwrap_or(());
                }
                out.push_str(
                    " stroke-linecap=\"butt\" stroke-linejoin=\"miter\" stroke-miterlimit=\"4\"",
                );
            }
            out.push_str("/>\n");
        }
        Mark::Area(steps) => {
            out.push_str("<path d=\"");
            write_path(steps, high, out);
            out.push_str("\"/>\n");
        }
        Mark::EvenOdd(steps) => {
            out.push_str("<path d=\"");
            write_path(steps, high, out);
            out.push_str("\" fill-rule=\"evenodd\"/>\n");
        }
        Mark::Shade { steps, gray } => {
            let [r, g, b] = match tints.get(*shade_idx).copied() {
                Some(rgb) => rgb.map(|c| f64::from(c.clamp(0.0, 1.0)) * 100.0),
                None => [gray.clamp(0.0, 1.0) * 100.0; 3],
            };
            *shade_idx += 1;
            out.push_str("<path d=\"");
            write_path(steps, high, out);
            writeln!(
                out,
                "\" fill=\"rgb({r:.2}%,{g:.2}%,{b:.2}%)\" fill-rule=\"evenodd\"/>"
            )
            .unwrap_or(());
        }
        Mark::Text(words, halo) => {
            let line = font.line(words);
            let steps = font.outline(&line);
            if *halo && let Some(quad) = font.mask_steps(&line, words.height) {
                out.push_str("<path d=\"");
                write_path(&quad, high, out);
                out.push_str("\" fill=\"#fff\" stroke=\"none\"/>\n");
            }
            out.push_str("<path d=\"");
            write_path(&steps, high, out);
            out.push_str("\"/>\n");
        }
        Mark::Letters { text, place } => {
            let [a, b, c, d, e, f] = place;
            let long = font.long(text) * 10.0;
            write!(
                out,
                "<text transform=\"matrix({:.5} {:.5} {:.5} {:.5} {e:.3} {:.3})\" font-size=\"10\" textLength=\"{long:.2}\" lengthAdjust=\"spacingAndGlyphs\">",
                a / 10.0,
                -b / 10.0,
                -c / 10.0,
                d / 10.0,
                high - f
            ).unwrap_or(());
            write_safe(text, out);
            out.push_str("</text>\n");
        }
        Mark::Clip(steps) => {
            *clips += 1;
            write!(
                out,
                "<clipPath id=\"c{clips}\"><path clip-rule=\"evenodd\" d=\""
            )
            .unwrap_or(());
            write_path(steps, high, out);
            writeln!(out, "\"/></clipPath><g clip-path=\"url(#c{clips})\">").unwrap_or(());
        }
        Mark::Free => out.push_str("</g>\n"),
    }
}

pub fn svg_plot(plot: &Plot) -> Result<String, String> {
    svg_plot_colored(plot, &[])
}

pub fn svg_plot_colored(plot: &Plot, tints: &[[f32; 3]]) -> Result<String, String> {
    let font = Font::new()?;
    let (wide, high) = (plot.width, plot.height);
    let title = plot
        .source
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("Arc Engineering Drawing");
    let mut out = String::with_capacity(plot.marks.len().saturating_mul(96).saturating_add(512));
    write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" role=\"img\" width=\"{wide:.2}mm\" height=\"{high:.2}mm\" viewBox=\"0 0 {wide:.2} {high:.2}\" font-family=\"Arial,Helvetica,sans-serif\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n<title>"
    ).unwrap_or(());
    write_safe(title, &mut out);
    write!(out, "</title>\n<desc>{wide:.2} x {high:.2} mm").unwrap_or(());
    if plot.about.is_empty() {
        out.push_str(" vector engineering drawing");
    } else {
        out.push_str(" | ");
        for (idx, part) in plot.about.iter().enumerate() {
            if idx > 0 {
                out.push_str(" | ");
            }
            write_safe(part, &mut out);
        }
    }
    out.push_str("</desc>\n<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n");
    let (mut clips, mut shade_idx) = (0, 0);
    let mut active_layer: Option<&'static str> = None;
    dedup::each(&plot.marks, |mark| {
        let next_layer = layer_of(mark);
        if next_layer != active_layer {
            if active_layer.is_some() {
                out.push_str("</g>\n");
            }
            if let Some(layer) = next_layer {
                writeln!(out, "<g data-layer=\"{layer}\">").unwrap_or(());
            }
            active_layer = next_layer;
        }
        put(
            mark,
            &font,
            high,
            (&mut clips, &mut shade_idx),
            tints,
            &mut out,
        );
    });
    if active_layer.is_some() {
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    Ok(out)
}

#[cfg(test)]
#[path = "svg.test.rs"]
mod tests;
