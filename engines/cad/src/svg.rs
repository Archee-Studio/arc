use std::collections::HashMap;
use std::fmt::Write as _;
use std::hash::{BuildHasherDefault, Hasher};

use crate::flat::{Ink, P2, Path2, line_coord};
use crate::paper::{ARROW, Anchor, Item, Sheet, Words, fit_dash, halo_width};
use crate::section::Loop;
use crate::standard::Look;

type LineKey = (u32, (u64, u64), (u64, u64));

#[derive(Default)]
struct LineHash(u64);

impl Hasher for LineHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<LineHash>>;

fn line_key(shade: u32, path: &Path2) -> Option<LineKey> {
    let Path2::Line(a, b) = path else {
        return None;
    };
    let qa = (line_coord(a.x)?, line_coord(a.y)?);
    let qb = (line_coord(b.x)?, line_coord(b.y)?);
    let (start, end) = if qa <= qb { (qa, qb) } else { (qb, qa) };
    (start != end).then_some((shade, start, end))
}

fn skipped(items: &[&Item]) -> Vec<bool> {
    let mut skip = vec![false; items.len()];
    let mut seen: FastMap<LineKey, (usize, u8)> =
        FastMap::with_capacity_and_hasher(items.len(), BuildHasherDefault::default());
    let mut shade = 0_u32;
    for (idx, item) in items.iter().enumerate() {
        match item {
            Item::Shade { .. } => {
                shade = shade.saturating_add(1);
            }
            Item::Stroke(stroke) => {
                let Some(key) = line_key(shade, &stroke.path) else {
                    continue;
                };
                let item_rank = stroke.ink.rank();
                let Some((prev, best)) = seen.get_mut(&key) else {
                    seen.insert(key, (idx, item_rank));
                    continue;
                };
                if item_rank > *best {
                    if let Some(flag) = skip.get_mut(*prev) {
                        *flag = true;
                    }
                    *prev = idx;
                    *best = item_rank;
                } else if let Some(flag) = skip.get_mut(idx) {
                    *flag = true;
                }
            }
            _ => {}
        }
    }
    skip
}

fn write_path(data: &Path2, high: f64, out: &mut String) {
    match data {
        Path2::Line(a, b) => {
            write!(
                out,
                "M{:.4} {:.4}L{:.4} {:.4}",
                a.x,
                high - a.y,
                b.x,
                high - b.y
            )
            .unwrap_or(());
        }
        Path2::Arc { radius, sweep, .. } => {
            let parts = if sweep.abs() > 3.0 { 2 } else { 1 };
            let start = data.at(0.0);
            write!(out, "M{:.4} {:.4}", start.x, high - start.y).unwrap_or(());
            let side = u8::from(*sweep < 0.0);
            for step in 1..=parts {
                let p = data.at(f64::from(step) / f64::from(parts));
                write!(
                    out,
                    "A{radius:.4} {radius:.4} 0 0 {side} {:.4} {:.4}",
                    p.x,
                    high - p.y
                )
                .unwrap_or(());
            }
        }
        Path2::Ellipse {
            major,
            ratio,
            sweep,
            ..
        } => {
            let parts = if sweep.abs() > 3.0 { 2 } else { 1 };
            let long = major.to(P2::default());
            let (short, turn) = (long * ratio, -major.y.atan2(major.x).to_degrees());
            let side = u8::from(*sweep < 0.0);
            let start = data.at(0.0);
            write!(out, "M{:.4} {:.4}", start.x, high - start.y).unwrap_or(());
            for step in 1..=parts {
                let p = data.at(f64::from(step) / f64::from(parts));
                write!(
                    out,
                    "A{long:.4} {short:.4} {turn:.4} 0 {side} {:.4} {:.4}",
                    p.x,
                    high - p.y
                )
                .unwrap_or(());
            }
        }
        Path2::Bend(points) => write_trail(points.iter().zip(points.iter().skip(1)), high, out),
        Path2::Poly(points) => {
            for (index, p) in points.iter().enumerate() {
                let cmd = if index == 0 { 'M' } else { 'L' };
                write!(out, "{cmd}{:.4} {:.4}", p.x, high - p.y).unwrap_or(());
            }
        }
    }
}

type Corner = (P2, f64);

fn write_trail<'a>(
    pairs: impl Iterator<Item = (&'a Corner, &'a Corner)>,
    high: f64,
    out: &mut String,
) {
    for (index, ((a, bulge), (b, _))) in pairs.enumerate() {
        if index == 0 {
            write!(out, "M{:.4} {:.4}", a.x, high - a.y).unwrap_or(());
        }
        if bulge.abs() < 1e-9 {
            write!(out, "L{:.4} {:.4}", b.x, high - b.y).unwrap_or(());
        } else {
            let r = a.to(*b) * bulge.mul_add(*bulge, 1.0) / (4.0 * bulge.abs());
            let large = u8::from(bulge.abs() > 1.0);
            let side = u8::from(*bulge < 0.0);
            write!(
                out,
                "A{r:.4} {r:.4} 0 {large} {side} {:.4} {:.4}",
                b.x,
                high - b.y
            )
            .unwrap_or(());
        }
    }
}

fn write_ring(points: &Loop, high: f64, out: &mut String) {
    write_trail(points.iter().zip(points.iter().cycle().skip(1)), high, out);
    out.push('Z');
}

fn write_points_ring(points: &[P2], high: f64, out: &mut String) {
    for (index, p) in points.iter().enumerate() {
        let cmd = if index == 0 { 'M' } else { 'L' };
        write!(out, "{cmd}{:.4} {:.4}", p.x, high - p.y).unwrap_or(());
    }
    out.push('Z');
}

const fn class(ink: Ink) -> &'static str {
    match ink {
        Ink::Outline => "o",
        Ink::Hidden => "h",
        Ink::Center => "c",
        Ink::Dim | Ink::Hatch | Ink::Text | Ink::Thin | Ink::Cut | Ink::Phantom => "t",
        Ink::Frame => "f",
    }
}

fn write_escaped(text: &str, out: &mut String) {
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

fn write_words(words: &Words, high: f64, out: &mut String) {
    for one in words.split() {
        write_word(&one, high, out);
    }
}

fn write_word(words: &Words, high: f64, out: &mut String) {
    let anchor = match words.anchor {
        Anchor::Left => "start",
        Anchor::Middle => "middle",
        Anchor::Right => "end",
    };
    let (x, y) = (words.at.x, high - words.at.y);
    let size = words.height * 1.35;
    let halo = halo_width(words.height);
    let turn = -words.turn.to_degrees();
    write!(
        out,
        "<text x=\"{x:.3}\" y=\"{y:.3}\" font-size=\"{size:.3}\" stroke-width=\"{halo:.3}\" text-anchor=\"{anchor}\" transform=\"rotate({turn:.2} {x:.3} {y:.3})\">"
    ).unwrap_or(());
    write_escaped(&words.text, out);
    out.push_str("</text>\n");
}

fn write_arrow(tip: P2, from: P2, size: f64, high: f64, out: &mut String) {
    let way = tip.way(from);
    let base = tip.along(way, size);
    let (a, b) = (
        base.along(way.left(), size / 6.0),
        base.along(way.left(), -size / 6.0),
    );
    writeln!(
        out,
        "<path class=\"a\" d=\"M{:.3} {:.3}L{:.3} {:.3}L{:.3} {:.3}Z\"/>",
        tip.x,
        high - tip.y,
        a.x,
        high - a.y,
        b.x,
        high - b.y
    )
    .unwrap_or(());
}

fn write_dash(dash: &[f64], out: &mut String) {
    for (idx, part) in dash.iter().enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        write!(out, "{part}").unwrap_or(());
    }
}

fn put(
    item: &Item,
    look: &Look,
    high: f64,
    (patterns, shade_idx): (&mut usize, &mut usize),
    defs: &mut String,
    out: &mut String,
) {
    match item {
        Item::Stroke(stroke) => {
            let cls = class(stroke.ink);
            let dash = &look.pen(stroke.ink).dash;
            if !dash.is_empty()
                && let Path2::Line(a, b) = stroke.path
            {
                let (fitted, offset) = fit_dash(a.to(b), dash);
                if fitted.is_empty() {
                    write!(out, "<path class=\"{cls}\" stroke-dasharray=\"none\" d=\"")
                        .unwrap_or(());
                } else {
                    write!(out, "<path class=\"{cls}\" stroke-dasharray=\"").unwrap_or(());
                    for (idx, part) in fitted.iter().enumerate() {
                        if idx > 0 {
                            out.push(' ');
                        }
                        write!(out, "{part:.3}").unwrap_or(());
                    }
                    out.push('"');
                    if offset.abs() > 1e-6 {
                        write!(out, " stroke-dashoffset=\"{offset:.3}\"").unwrap_or(());
                    }
                    out.push_str(" d=\"");
                }
            } else {
                write!(out, "<path class=\"{cls}\" d=\"").unwrap_or(());
            }
            write_path(&stroke.path, high, out);
            out.push_str("\"/>\n");
        }
        Item::Words(text) => write_words(text, high, out),
        Item::Dim(dim) => {
            for (a, b) in dim.lines() {
                writeln!(
                    out,
                    "<path class=\"t\" d=\"M{:.4} {:.4}L{:.4} {:.4}\"/>",
                    a.x,
                    high - a.y,
                    b.x,
                    high - b.y
                )
                .unwrap_or(());
            }
            for (tip, from) in dim.arrows() {
                write_arrow(tip, from, dim.head(), high, out);
            }
            write_words(&dim.words(), high, out);
        }
        Item::Lead(lead) => {
            for pair in lead.points.windows(2) {
                if let [a, b] = *pair {
                    writeln!(
                        out,
                        "<path class=\"t\" d=\"M{:.4} {:.4}L{:.4} {:.4}\"/>",
                        a.x,
                        high - a.y,
                        b.x,
                        high - b.y
                    )
                    .unwrap_or(());
                }
            }
            match *lead.points.as_slice() {
                [tip, ..] if lead.dot => {
                    writeln!(
                        out,
                        "<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\".5\"/>",
                        tip.x,
                        high - tip.y
                    )
                    .unwrap_or(());
                }
                [tip, from, ..] => write_arrow(tip, from, lead.arrow, high, out),
                _ => {}
            }
        }
        Item::Fill(points) => {
            out.push_str("<path class=\"a\" d=\"");
            write_points_ring(points, high, out);
            out.push_str("\"/>\n");
        }
        Item::Shade { points, gray } => {
            let unit = |v: f64| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            };
            let [r, g, b] = match look.shade_tint(*shade_idx) {
                Some(rgb) => rgb.map(|c| unit(f64::from(c)) * 100.0),
                None => [unit(*gray) * 100.0; 3],
            };
            *shade_idx += 1;
            out.push_str("<path d=\"");
            write_points_ring(points, high, out);
            writeln!(
                out,
                "\" style=\"fill:rgb({r:.2}%,{g:.2}%,{b:.2}%);stroke:none\"/>"
            )
            .unwrap_or(());
        }
        Item::Sign(sign) => {
            for part in sign.placed() {
                put(&part, look, high, (patterns, shade_idx), defs, out);
            }
        }
        Item::Angle(angle) => {
            for part in angle.parts() {
                put(&part, look, high, (patterns, shade_idx), defs, out);
            }
        }
        Item::Radius(radius) => {
            for part in radius.parts() {
                put(&part, look, high, (patterns, shade_idx), defs, out);
            }
        }
        Item::Arrow { tip, from } => write_arrow(*tip, *from, ARROW, high, out),
        Item::Hatch(hatch) => {
            if !hatch.gap.is_finite() || hatch.gap <= 0.0 {
                out.push_str("<path d=\"");
                for points in &hatch.loops {
                    write_ring(points, high, out);
                }
                out.push_str("\" style=\"fill:#000;fill-rule:evenodd;stroke:none\"/>\n");
                return;
            }
            *patterns += 1;
            let gap = hatch.gap;
            let turn = -hatch.turn.to_degrees();
            let hatch_width = look.pen(Ink::Hatch).width;
            let shift_y =
                (high * hatch.turn.cos() - hatch.shift_along(hatch.turn, gap)).rem_euclid(gap);
            let shift_x = if hatch.cross {
                (-high * hatch.turn.sin()
                    - hatch.shift_along(hatch.turn + std::f64::consts::FRAC_PI_2, gap))
                .rem_euclid(gap)
            } else {
                0.0
            };
            write!(
                defs,
                "<pattern id=\"p{patterns}\" width=\"{gap}\" height=\"{gap}\" patternUnits=\"userSpaceOnUse\" patternTransform=\"rotate({turn})"
            ).unwrap_or(());
            if shift_x.abs() > 1e-6 || shift_y.abs() > 1e-6 {
                write!(defs, " translate({shift_x:.4} {shift_y:.4})").unwrap_or(());
            }
            write!(defs, "\"><path d=\"M0 0H{gap}").unwrap_or(());
            if hatch.cross {
                write!(defs, "M0 0V{gap}").unwrap_or(());
            }
            writeln!(defs, "\" style=\"stroke-width:{hatch_width}\"/></pattern>").unwrap_or(());
            out.push_str("<path d=\"");
            for points in &hatch.loops {
                write_ring(points, high, out);
            }
            writeln!(
                out,
                "\" style=\"fill:url(#p{patterns});fill-rule:evenodd;stroke:none\"/>"
            )
            .unwrap_or(());
        }
    }
}

#[must_use]
pub fn svg(sheet: &Sheet) -> String {
    let (wide, high) = (sheet.width, sheet.height);
    let look = &sheet.look;
    let width = |ink: Ink| look.pen(ink).width;
    let (outline, frame, thin) = (width(Ink::Outline), width(Ink::Frame), width(Ink::Thin));
    let halo = halo_width(sheet.text);
    let title = sheet
        .source
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("Arc Engineering Drawing");
    let mut defs = String::new();
    let mut body = String::with_capacity(
        sheet
            .items
            .len()
            .saturating_mul(96)
            .saturating_add(sheet.frame.len().saturating_mul(64)),
    );
    let frame_len = sheet.frame.len();
    let items: Vec<&Item> = sheet.frame.iter().chain(&sheet.items).collect();
    let skip = skipped(&items);
    let (mut patterns, mut shade_idx) = (0, 0);
    if frame_len > 0 {
        body.push_str("<g id=\"layer-frame\" data-layer=\"frame\">\n");
    }
    for (idx, (item, drop_it)) in items.into_iter().zip(skip).enumerate() {
        if frame_len > 0 && idx == frame_len {
            body.push_str("</g>\n<g id=\"layer-drawing\" data-layer=\"drawing\">\n");
        } else if frame_len == 0 && idx == 0 {
            body.push_str("<g id=\"layer-drawing\" data-layer=\"drawing\">\n");
        }
        if !drop_it {
            put(
                item,
                look,
                high,
                (&mut patterns, &mut shade_idx),
                &mut defs,
                &mut body,
            );
        }
    }
    if !sheet.frame.is_empty() || !sheet.items.is_empty() {
        body.push_str("</g>\n");
    }
    let mut out = String::with_capacity(body.len() + defs.len() + 640);
    write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" role=\"img\" width=\"{wide:.2}mm\" height=\"{high:.2}mm\" viewBox=\"0 0 {wide:.2} {high:.2}\">\n<title>"
    ).unwrap_or(());
    write_escaped(title, &mut out);
    write!(
        out,
        "</title>\n<desc>{wide:.2} x {high:.2} mm engineering drawing</desc>\n<style>path{{fill:none;stroke:#000;stroke-width:{thin};stroke-linecap:round;stroke-linejoin:round}}.o{{stroke-width:{outline}}}.f{{stroke-width:{frame}}}.h{{stroke-dasharray:"
    )
    .unwrap_or(());
    write_dash(&look.pen(Ink::Hidden).dash, &mut out);
    out.push_str(";stroke-linecap:butt;stroke-linejoin:miter}.c{stroke-dasharray:");
    write_dash(&look.pen(Ink::Center).dash, &mut out);
    writeln!(
        out,
        ";stroke-linecap:butt;stroke-linejoin:miter}}.a{{fill:#000;stroke:none}}text{{font-family:Arial,Helvetica,sans-serif;paint-order:stroke;stroke:#fff;stroke-width:{halo:.3}}}</style>"
    )
    .unwrap_or(());
    if !defs.is_empty() {
        out.push_str("<defs>\n");
        out.push_str(&defs);
        out.push_str("</defs>\n");
    }
    out.push_str("<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n");
    out.push_str(&body);
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
#[path = "svg.test.rs"]
mod tests;
