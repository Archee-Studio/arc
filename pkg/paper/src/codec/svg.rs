use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Arguments;

use crate::codec::print::{Font, TALL, subset};
use crate::codec::print::page::pen_width;
pub(crate) use crate::ink::flat::{Ink, P2, Path2, line_coord};
pub(crate) use crate::ink::paper::{
    ARROW, Anchor, Item, Look, Loop, Sheet, Words, fit_dash, halo_width,
};

trait Lines {
    fn add(&mut self, args: Arguments<'_>);

    fn line(&mut self, args: Arguments<'_>) {
        self.add(args);
        self.push_nl();
    }

    fn push_nl(&mut self);
}

impl Lines for String {
    fn add(&mut self, args: Arguments<'_>) {
        let _ignored = std::fmt::Write::write_fmt(self, args);
    }

    fn push_nl(&mut self) {
        self.push('\n');
    }
}

type LineKey = (u32, (u64, u64), (u64, u64));

fn line_key(shade: u32, path: &Path2) -> Option<LineKey> {
    let Path2::Line(a, b) = path else {
        return None;
    };
    let qa = (line_coord(a.x)?, line_coord(a.y)?);
    let qb = (line_coord(b.x)?, line_coord(b.y)?);
    let (start, end) = if qa <= qb { (qa, qb) } else { (qb, qa) };
    (start != end).then_some((shade, start, end))
}

type PolyKey = (u32, u8, Vec<(u64, u64)>);

fn poly_key(shade: u32, ink: Ink, path: &Path2) -> Option<PolyKey> {
    let Path2::Poly(points) = path else {
        return None;
    };
    if points.len() < 2 {
        return None;
    }
    let mut fwd = Vec::with_capacity(points.len());
    for p in points {
        fwd.push((line_coord(p.x)?, line_coord(p.y)?));
    }
    let rev: Vec<(u64, u64)> = fwd.iter().copied().rev().collect();
    let canonical = if fwd <= rev { fwd } else { rev };
    Some((shade, ink.rank(), canonical))
}

fn skipped(items: &[&Item]) -> Vec<bool> {
    let mut skip = vec![false; items.len()];
    let mut seen: BTreeMap<LineKey, (usize, u8)> = BTreeMap::new();
    let mut seen_poly: BTreeSet<PolyKey> = BTreeSet::new();
    let mut shade = 0_u32;
    for (idx, item) in items.iter().enumerate() {
        match item {
            Item::Shade { .. } => {
                shade = shade.saturating_add(1);
            }
            Item::Stroke(stroke) => {
                if let Some(pkey) = poly_key(shade, stroke.ink, &stroke.path) {
                    if !seen_poly.insert(pkey)
                        && let Some(flag) = skip.get_mut(idx)
                    {
                        *flag = true;
                    }
                    continue;
                }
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

fn path(data: &Path2, high: f64) -> String {
    let at = |p: P2| format!("{:.4} {:.4}", p.x, high - p.y);
    match data {
        Path2::Line(a, b) => format!("M{}L{}", at(*a), at(*b)),
        Path2::Arc { radius, sweep, .. } => {
            let parts = if sweep.abs() > 3.0 { 2 } else { 1 };
            let mut out = format!("M{}", at(data.at(0.0)));
            for step in 1..=parts {
                let p = data.at(f64::from(step) / f64::from(parts));
                let side = u8::from(*sweep < 0.0);
                out.add(format_args!(
                    "A{radius:.4} {radius:.4} 0 0 {side} {}",
                    at(p)
                ));
            }
            out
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
            let mut out = format!("M{}", at(data.at(0.0)));
            for step in 1..=parts {
                let p = data.at(f64::from(step) / f64::from(parts));
                out.add(format_args!(
                    "A{long:.4} {short:.4} {turn:.4} 0 {side} {}",
                    at(p)
                ));
            }
            out
        }
        Path2::Bend(points) => trail(points.iter().zip(points.iter().skip(1)), high),
        Path2::Poly(points) => points
            .iter()
            .enumerate()
            .map(|(index, p)| format!("{}{}", if index == 0 { "M" } else { "L" }, at(*p)))
            .collect(),
    }
}

type Corner = (P2, f64);

fn trail<'a>(pairs: impl Iterator<Item = (&'a Corner, &'a Corner)>, high: f64) -> String {
    let at = |p: P2| format!("{:.4} {:.4}", p.x, high - p.y);
    let mut out = String::new();
    for (index, ((a, bulge), (b, _))) in pairs.enumerate() {
        if index == 0 {
            out.add(format_args!("M{}", at(*a)));
        }
        if bulge.abs() < 1e-9 {
            out.add(format_args!("L{}", at(*b)));
        } else {
            let r = a.to(*b) * bulge.mul_add(*bulge, 1.0) / (4.0 * bulge.abs());
            let large = u8::from(bulge.abs() > 1.0);
            let side = u8::from(*bulge < 0.0);
            out.add(format_args!("A{r:.4} {r:.4} 0 {large} {side} {}", at(*b)));
        }
    }
    out
}

fn ring(points: &Loop, high: f64) -> String {
    let mut out = trail(points.iter().zip(points.iter().cycle().skip(1)), high);
    out.push('Z');
    out
}

const fn class(ink: Ink) -> &'static str {
    match ink {
        Ink::Outline => "o",
        Ink::Hidden => "h",
        Ink::Center => "c",
        Ink::Dim | Ink::Hatch | Ink::Text | Ink::Thin => "t",
        Ink::Frame => "f",
    }
}

fn words(words: &Words, lean: f64, high: f64) -> String {
    words.split().iter().map(|one| word(one, lean, high)).collect()
}

fn finite_p2(p: P2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn finite_path(data: &Path2) -> bool {
    match data {
        Path2::Line(a, b) => finite_p2(*a) && finite_p2(*b),
        Path2::Arc {
            center,
            radius,
            from,
            sweep,
        } => finite_p2(*center) && radius.is_finite() && from.is_finite() && sweep.is_finite(),
        Path2::Ellipse {
            center,
            major,
            ratio,
            from,
            sweep,
        } => {
            finite_p2(*center)
                && finite_p2(*major)
                && ratio.is_finite()
                && from.is_finite()
                && sweep.is_finite()
        }
        Path2::Bend(points) => points.iter().all(|(p, b)| finite_p2(*p) && b.is_finite()),
        Path2::Poly(points) => points.iter().copied().all(finite_p2),
    }
}

fn word(words: &Words, lean: f64, high: f64) -> String {
    if !finite_p2(words.at) || !words.height.is_finite() || !words.turn.is_finite() {
        return String::new();
    }
    let anchor = match words.anchor {
        Anchor::Left => "start",
        Anchor::Middle => "middle",
        Anchor::Right => "end",
    };
    let text: String = words
        .text
        .chars()
        .filter(|c| !matches!(c, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f'))
        .collect();
    let text = arc_sys::io::xml::escape_xml(&text);
    let (x, y) = (words.at.x, high - words.at.y);
    let size = words.height * TALL;
    let halo = halo_width(words.height);
    let turn = -words.turn.to_degrees();
    let lean = if lean.abs() > 1e-9 {
        format!(" translate({:.3} 0) skewX({:.2})", y * lean.tan(), -lean.to_degrees())
    } else {
        String::new()
    };
    format!(
        "<text x=\"{x:.3}\" y=\"{y:.3}\" font-size=\"{size:.3}\" stroke-width=\"{halo:.3}\" text-anchor=\"{anchor}\" transform=\"rotate({turn:.2} {x:.3} {y:.3}){lean}\">{text}</text>\n"
    )
}

fn arrow(tip: P2, from: P2, size: f64, high: f64) -> String {
    if !finite_p2(tip) || !finite_p2(from) || !size.is_finite() {
        return String::new();
    }
    let way = tip.way(from);
    let base = tip.along(way, size);
    let (a, b) = (
        base.along(way.left(), size / 6.0),
        base.along(way.left(), -size / 6.0),
    );
    format!(
        "<path class=\"a\" d=\"M{:.3} {:.3}L{:.3} {:.3}L{:.3} {:.3}Z\"/>\n",
        tip.x,
        high - tip.y,
        a.x,
        high - a.y,
        b.x,
        high - b.y
    )
}

fn put(
    item: &Item,
    look: &Look,
    high: f64,
    (patterns, shade_idx): (&mut usize, &mut usize),
    out: &mut String,
) {
    match item {
        Item::Stroke(stroke) => {
            if !finite_path(&stroke.path) {
                return;
            }
            let (class, data) = (class(stroke.ink), path(&stroke.path, high));
            let dash = &look.pen(stroke.ink).dash;
            if !dash.is_empty()
                && let Path2::Line(a, b) = stroke.path
            {
                let (fitted, offset) = fit_dash(a.to(b), dash);
                if fitted.is_empty() {
                    out.line(format_args!(
                        "<path class=\"{class}\" stroke-dasharray=\"none\" d=\"{data}\"/>"
                    ));
                } else {
                    let parts: Vec<String> =
                        fitted.iter().map(|part| format!("{part:.3}")).collect();
                    let offset_attr = if offset.abs() > 1e-6 {
                        format!(" stroke-dashoffset=\"{offset:.3}\"")
                    } else {
                        String::new()
                    };
                    out.line(format_args!(
                        "<path class=\"{class}\" stroke-dasharray=\"{}\"{offset_attr} d=\"{data}\"/>",
                        parts.join(" ")
                    ));
                }
            } else {
                out.line(format_args!("<path class=\"{class}\" d=\"{data}\"/>"));
            }
        }
        Item::Words(text) => out.push_str(&words(text, look.lean, high)),
        Item::Dim(dim) => {
            for (a, b) in dim.lines() {
                if finite_p2(a) && finite_p2(b) {
                    let data = path(&Path2::Line(a, b), high);
                    out.line(format_args!("<path class=\"t\" d=\"{data}\"/>"));
                }
            }
            for (tip, from) in dim.arrows() {
                out.push_str(&arrow(tip, from, dim.head(), high));
            }
            out.push_str(&words(&dim.words(), look.lean, high));
        }
        Item::Lead(lead) => {
            for pair in lead.points.windows(2) {
                if let [a, b] = *pair
                    && finite_p2(a)
                    && finite_p2(b)
                {
                    let data = path(&Path2::Line(a, b), high);
                    out.line(format_args!("<path class=\"t\" d=\"{data}\"/>"));
                }
            }
            match *lead.points.as_slice() {
                [tip, ..] if lead.dot && finite_p2(tip) => out.line(format_args!(
                    "<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\".5\"/>",
                    tip.x,
                    high - tip.y
                )),
                [tip, from, ..] => out.push_str(&arrow(tip, from, lead.arrow, high)),
                _ => {}
            }
        }
        Item::Fill(points) => {
            if points.is_empty() || !points.iter().copied().all(finite_p2) {
                return;
            }
            let data: Vec<(P2, f64)> = points.iter().map(|p| (*p, 0.0)).collect();
            out.line(format_args!(
                "<path class=\"a\" d=\"{}\"/>",
                ring(&data, high)
            ));
        }
        Item::Shade { points, gray } => {
            let idx = *shade_idx;
            *shade_idx += 1;
            if points.is_empty() || !points.iter().copied().all(finite_p2) {
                return;
            }
            let data: Vec<(P2, f64)> = points.iter().map(|p| (*p, 0.0)).collect();
            let unit_f32 = |c: f32| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
            let unit_f64 = |c: f64| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
            let [r, g, b] = match look.shade_tint(idx) {
                Some(rgb) => rgb.map(|c| f64::from(unit_f32(c)) * 100.0),
                None => [unit_f64(*gray) * 100.0; 3],
            };
            out.line(format_args!(
                "<path d=\"{}\" style=\"fill:rgb({r:.0}%,{g:.0}%,{b:.0}%);stroke:none\"/>",
                ring(&data, high)
            ));
        }
        Item::Sign(sign) => {
            for part in sign.placed() {
                put(&part, look, high, (patterns, shade_idx), out);
            }
        }
        Item::Angle(angle) => {
            for part in angle.parts() {
                put(&part, look, high, (patterns, shade_idx), out);
            }
        }
        Item::Radius(radius) => {
            for part in radius.parts() {
                put(&part, look, high, (patterns, shade_idx), out);
            }
        }
        Item::Arrow { tip, from } => out.push_str(&arrow(*tip, *from, ARROW, high)),
        Item::Hatch(hatch) => {
            let ok_pts = |l: &Loop| l.iter().all(|(p, b)| finite_p2(*p) && b.is_finite());
            if !hatch.loops.iter().all(ok_pts) {
                return;
            }
            if !hatch.gap.is_finite()
                || hatch.gap <= 0.0
                || !hatch.turn.is_finite()
                || !finite_p2(hatch.origin)
            {
                let data: String = hatch
                    .loops
                    .iter()
                    .map(|points| ring(points, high))
                    .collect();
                out.line(format_args!(
                    "<path d=\"{data}\" style=\"fill:#000;fill-rule:evenodd;stroke:none\"/>"
                ));
                return;
            }
            *patterns += 1;
            let gap = hatch.gap;
            let turn = -hatch.turn.to_degrees();
            let data: String = hatch
                .loops
                .iter()
                .map(|points| ring(points, high))
                .collect();
            let hatch_width = pen_width(look, Ink::Hatch);
            let cross = if hatch.cross {
                format!("M0 0V{gap}")
            } else {
                String::new()
            };
            let shift_y =
                (high * hatch.turn.cos() - hatch.shift_along(hatch.turn, gap)).rem_euclid(gap);
            let shift_x = if hatch.cross {
                (-high * hatch.turn.sin()
                    - hatch.shift_along(hatch.turn + std::f64::consts::FRAC_PI_2, gap))
                .rem_euclid(gap)
            } else {
                0.0
            };
            let transform = if shift_x.abs() > 1e-6 || shift_y.abs() > 1e-6 {
                format!("rotate({turn}) translate({shift_x:.4} {shift_y:.4})")
            } else {
                format!("rotate({turn})")
            };
            out.line(format_args!("<defs><pattern id=\"p{patterns}\" width=\"{gap}\" height=\"{gap}\" patternUnits=\"userSpaceOnUse\" patternTransform=\"{transform}\"><path d=\"M0 0H{gap}{cross}\" style=\"stroke-width:{hatch_width};stroke-linecap:butt\"/></pattern></defs><path d=\"{data}\" style=\"fill:url(#p{patterns});fill-rule:evenodd;stroke:none\"/>"
                ));
        }
    }
}

fn letters(items: &[Item], out: &mut BTreeSet<char>) {
    for item in items {
        match item {
            Item::Words(words) => out.extend(words.text.chars()),
            Item::Dim(dim) => out.extend(dim.label.chars()),
            Item::Angle(angle) => letters(&angle.parts(), out),
            Item::Radius(radius) => letters(&radius.parts(), out),
            Item::Sign(sign) => letters(&sign.placed(), out),
            _ => {}
        }
    }
}

fn coded(data: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for part in data.chunks(3) {
        let mut bytes = part.iter().copied().chain([0, 0]);
        let word = (0..3).fold(0_u32, |word, _| (word << 8) | u32::from(bytes.next().unwrap_or(0)));
        for step in 0..4_usize {
            let index = usize::try_from((word >> (18 - 6 * step)) & 63).unwrap_or(0);
            let sign = SIGNS.get(index).filter(|_| step <= part.len());
            out.push(sign.map_or('=', |sign| char::from(*sign)));
        }
    }
    out
}

fn face(sheet: &Sheet) -> String {
    let mut used = BTreeSet::new();
    letters(&sheet.frame, &mut used);
    letters(&sheet.items, &mut used);
    let Some(font) = Font::shared().ok().filter(|_| !used.is_empty()) else {
        return String::new();
    };
    let glyphs = used.into_iter().map(|letter| font.glyph(letter).0).collect();
    format!(
        "@font-face{{font-family:'Arc Lettering';src:url(data:font/ttf;base64,{})}}",
        coded(&subset(&glyphs))
    )
}

#[must_use]
pub(crate) fn svg(sheet: &Sheet) -> String {
    let wide = if sheet.width.is_finite() && sheet.width > 0.0 {
        sheet.width
    } else {
        1.0
    };
    let high = if sheet.height.is_finite() && sheet.height > 0.0 {
        sheet.height
    } else {
        1.0
    };
    let look = &sheet.look;
    let width = |ink: Ink| pen_width(look, ink);
    let dash = |ink: Ink| {
        let parts = look.pen(ink).dash.iter().map(f64::to_string);
        parts.collect::<Vec<_>>().join(" ")
    };
    let (outline, frame) = (width(Ink::Outline), width(Ink::Frame));
    let (thin, hidden, center) = (width(Ink::Thin), dash(Ink::Hidden), dash(Ink::Center));
    let halo = halo_width(sheet.text);
    let face = face(sheet);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide:.2}mm\" height=\"{high:.2}mm\" viewBox=\"0 0 {wide:.2} {high:.2}\">\n<style>{face}path{{fill:none;stroke:#000;stroke-width:{thin};stroke-linecap:round}}.o{{stroke-width:{outline}}}.f{{stroke-width:{frame}}}.h{{stroke-dasharray:{hidden};stroke-linecap:butt;stroke-linejoin:miter}}.c{{stroke-dasharray:{center};stroke-linecap:butt;stroke-linejoin:miter}}.a{{fill:#000;stroke:none}}text{{font-family:'Arc Lettering',ISOCPEUR,Arial,sans-serif;paint-order:stroke;stroke:#fff;stroke-width:{halo:.3};stroke-linejoin:round}}</style>\n<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n"
    );
    let items: Vec<&Item> = sheet.frame.iter().chain(&sheet.items).collect();
    let skip = skipped(&items);
    let (mut patterns, mut shade_idx) = (0, 0);
    for (item, drop_it) in items.into_iter().zip(skip) {
        if !drop_it {
            put(item, look, high, (&mut patterns, &mut shade_idx), &mut out);
        }
    }
    out.push_str("</svg>\n");
    out
}
