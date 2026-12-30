use std::collections::BTreeSet;

use thiserror::Error;

use crate::ink::flat::{Box2, Path2};
use crate::ink::paper::Sheet;

const MIN_VIEWBOX_SPAN_MM: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{0}")]
pub struct ZoomError(pub &'static str);

#[derive(Debug, Clone, PartialEq)]
pub struct ZoomRegion {
    pub name: String,
    pub tags: Vec<String>,
    pub bbox_mm: (f64, f64, f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ZoomBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ZoomRequest {
    pub query: String,
    pub margin_ratio: f64,
    pub min_margin_mm: f64,
    pub output_width_px: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedZoom {
    pub query: String,
    pub matched_names: Vec<String>,
    pub viewbox: (f64, f64, f64, f64),
    pub width_px: u32,
    pub height_px: u32,
}

fn names(path: &str) -> Vec<&str> {
    path.split('.')
        .map(|name| name.split('#').next().unwrap_or(name))
        .collect()
}

pub(crate) fn part_region(sheet: &Sheet, query: &str) -> Option<ZoomRegion> {
    let wanted = names(query.trim());
    let named = |path: &str| {
        let own = names(path);
        own.windows(wanted.len()).any(|run| run == wanted.as_slice())
    };
    let size = |area: &Box2| (area.high.x - area.low.x) * (area.high.y - area.low.y);
    let views = sheet.parts.iter().filter(|part| named(&part.part));
    let areas = views.filter_map(|part| {
        let steps = |path: &Path2| (0..=8_u8).map(|step| path.at(f64::from(step) / 8.0)).collect();
        Box2::around(part.paths.iter().flat_map::<Vec<_>, _>(steps))
    });
    let area = areas.max_by(|a, b| size(a).total_cmp(&size(b)))?;
    Some(ZoomRegion {
        name: query.trim().to_owned(),
        tags: Vec::new(),
        bbox_mm: (
            area.low.x,
            sheet.height - area.high.y,
            area.high.x,
            sheet.height - area.low.y,
        ),
    })
}

fn normalize_token(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.len() > 4
        && (lower.ends_with("shes") || lower.ends_with("ches") || lower.ends_with("xes"))
    {
        return lower.strip_suffix("es").unwrap_or(&lower).to_owned();
    }
    if lower.len() > 3 && lower.ends_with('s') && !lower.ends_with("ss") {
        return lower.strip_suffix('s').unwrap_or(&lower).to_owned();
    }
    lower
}

fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            out.push(normalize_token(&current));
            current.clear();
        }
    }
    if !current.is_empty() {
        out.push(normalize_token(&current));
    }
    out
}

fn region_token_set(region: &ZoomRegion) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for tok in tokenize(&region.name) {
        set.insert(tok);
    }
    for tag in &region.tags {
        for tok in tokenize(tag) {
            set.insert(tok);
        }
    }
    set
}

fn normalize_bbox(raw: (f64, f64, f64, f64)) -> Option<(f64, f64, f64, f64)> {
    let (ax, ay, bx, by) = raw;
    if !ax.is_finite() || !ay.is_finite() || !bx.is_finite() || !by.is_finite() {
        return None;
    }
    Some((ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)))
}

fn build_resolved(
    query: String,
    matched_names: Vec<String>,
    bbox: (f64, f64, f64, f64),
    margin_ratio: f64,
    min_margin_mm: f64,
    output_width_px: u32,
) -> Result<ResolvedZoom, ZoomError> {
    if !margin_ratio.is_finite() || margin_ratio < 0.0 {
        return Err(ZoomError(
            "zoom margin_ratio must be finite and non-negative",
        ));
    }
    if !min_margin_mm.is_finite() || min_margin_mm < 0.0 {
        return Err(ZoomError(
            "zoom min_margin_mm must be finite and non-negative",
        ));
    }
    if output_width_px == 0 {
        return Err(ZoomError("zoom output_width_px must be positive"));
    }
    let raw_w = (bbox.2 - bbox.0).max(0.0);
    let raw_h = (bbox.3 - bbox.1).max(0.0);
    let margin_x = (raw_w * margin_ratio).max(min_margin_mm);
    let margin_y = (raw_h * margin_ratio).max(min_margin_mm);
    let mut vx = bbox.0 - margin_x;
    let mut vy = bbox.1 - margin_y;
    let mut vw = raw_w + 2.0 * margin_x;
    let mut vh = raw_h + 2.0 * margin_y;
    if vw < MIN_VIEWBOX_SPAN_MM {
        let mid_x = vx + 0.5 * vw;
        vx = mid_x - 0.5 * MIN_VIEWBOX_SPAN_MM;
        vw = MIN_VIEWBOX_SPAN_MM;
    }
    if vh < MIN_VIEWBOX_SPAN_MM {
        let mid_y = vy + 0.5 * vh;
        vy = mid_y - 0.5 * MIN_VIEWBOX_SPAN_MM;
        vh = MIN_VIEWBOX_SPAN_MM;
    }
    if !vx.is_finite()
        || !vy.is_finite()
        || !vw.is_finite()
        || !vh.is_finite()
        || vw <= 0.0
        || vh <= 0.0
    {
        return Err(ZoomError(
            "computed zoom viewbox must be finite and positive",
        ));
    }
    let raw_h_px = f64::from(output_width_px) * (vh / vw);
    let clamped_h = raw_h_px.round().clamp(1.0, f64::from(u32::MAX));
    let height_px = format!("{clamped_h:.0}")
        .parse::<u32>()
        .ok()
        .ok_or(ZoomError("computed zoom output height overflows u32"))?
        .max(1);

    Ok(ResolvedZoom {
        query,
        matched_names,
        viewbox: (vx, vy, vw, vh),
        width_px: output_width_px,
        height_px,
    })
}

pub fn resolve_zoom_box(
    label: &str,
    zbox: ZoomBox,
    margin_ratio: f64,
    min_margin_mm: f64,
    output_width_px: u32,
) -> Result<ResolvedZoom, ZoomError> {
    let bbox = normalize_bbox((zbox.min_x, zbox.min_y, zbox.max_x, zbox.max_y))
        .ok_or(ZoomError("zoom box coordinates must be finite"))?;
    build_resolved(
        label.trim().to_owned(),
        vec![label.trim().to_owned()],
        bbox,
        margin_ratio,
        min_margin_mm,
        output_width_px,
    )
}

pub fn resolve_zoom_region(
    index: &[ZoomRegion],
    req: &ZoomRequest,
) -> Result<ResolvedZoom, ZoomError> {
    let query_trimmed = req.query.trim();
    if query_trimmed.is_empty() {
        return Err(ZoomError("zoom query must not be empty"));
    }
    let query_tokens: BTreeSet<String> = tokenize(query_trimmed).into_iter().collect();
    if query_tokens.is_empty() {
        return Err(ZoomError("zoom query contains no searchable tokens"));
    }

    let mut exact_matches: Vec<&ZoomRegion> = Vec::new();
    let mut scored: Vec<(usize, &ZoomRegion)> = Vec::new();
    let mut max_score = 0usize;

    for region in index {
        if normalize_bbox(region.bbox_mm).is_none() {
            continue;
        }
        if region.name.trim().eq_ignore_ascii_case(query_trimmed) {
            exact_matches.push(region);
            continue;
        }
        let tokens = region_token_set(region);
        let overlap = query_tokens
            .iter()
            .filter(|qt| tokens.contains(*qt))
            .count();
        if overlap > 0 {
            if overlap > max_score {
                max_score = overlap;
            }
            scored.push((overlap, region));
        }
    }

    let selected: Vec<&ZoomRegion> = if !exact_matches.is_empty() {
        exact_matches
    } else if max_score > 0 {
        scored
            .into_iter()
            .filter_map(|(score, r)| (score == max_score).then_some(r))
            .collect()
    } else {
        Vec::new()
    };

    if selected.is_empty() {
        return Err(ZoomError("no zoom region matches query"));
    }

    let mut merged: Option<(f64, f64, f64, f64)> = None;
    let mut matched_names: Vec<String> = Vec::new();
    for region in selected {
        if let Some(bb) = normalize_bbox(region.bbox_mm) {
            merged = Some(merged.map_or(bb, |acc| {
                (
                    acc.0.min(bb.0),
                    acc.1.min(bb.1),
                    acc.2.max(bb.2),
                    acc.3.max(bb.3),
                )
            }));
            if !matched_names.iter().any(|n| n == &region.name) {
                matched_names.push(region.name.clone());
            }
        }
    }
    let bbox = merged.ok_or(ZoomError("matched zoom region has invalid bounding box"))?;

    build_resolved(
        query_trimmed.to_owned(),
        matched_names,
        bbox,
        req.margin_ratio,
        req.min_margin_mm,
        req.output_width_px,
    )
}

fn fmt_num(v: f64) -> String {
    let clean = if v == 0.0 || v.abs() < 5e-5 { 0.0 } else { v };
    format!("{clean:.4}")
}

fn find_root_svg_span(svg: &str) -> Option<(usize, usize, bool)> {
    let mut pos = 0usize;
    while let Some(rel) = svg.get(pos..)?.find('<') {
        let start = pos + rel;
        let after = svg.get((start + 1)..)?;
        if after.starts_with("!--") {
            let end_rel = after.find("-->")?;
            pos = start + 1 + end_rel + 3;
            continue;
        }
        if after.starts_with('?') {
            let end_rel = after.find("?>")?;
            pos = start + 1 + end_rel + 2;
            continue;
        }
        if after.starts_with('!') {
            let end_rel = after.find('>')?;
            pos = start + 1 + end_rel + 1;
            continue;
        }
        if let Some(rest) = after.strip_prefix("svg") {
            let boundary = rest
                .chars()
                .next()
                .is_none_or(|c| c.is_ascii_whitespace() || c == '>' || c == '/');
            if boundary {
                let mut quote: Option<char> = None;
                let mut offset = start + 4;
                let tail = svg.get(offset..)?;
                let mut prev_ch = '\0';
                for ch in tail.chars() {
                    let ch_len = ch.len_utf8();
                    if let Some(q) = quote {
                        if ch == q {
                            quote = None;
                        }
                    } else if ch == '"' || ch == '\'' {
                        quote = Some(ch);
                    } else if ch == '>' {
                        let end = offset + ch_len;
                        let self_closing = prev_ch == '/';
                        return Some((start, end, self_closing));
                    }
                    prev_ch = ch;
                    offset += ch_len;
                }
                return None;
            }
        }
        pos = start + 1;
    }
    None
}

fn parse_preserved_attrs(attr_str: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = attr_str.as_bytes();
    let mut i = 0usize;
    let len = bytes.len();

    while i < len {
        while i < len && bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        if i >= len {
            break;
        }
        let name_start = i;
        while i < len
            && bytes
                .get(i)
                .is_some_and(|&b| !b.is_ascii_whitespace() && b != b'=' && b != b'/')
        {
            i += 1;
        }
        let name = attr_str.get(name_start..i).unwrap_or("").trim();
        if name.is_empty() {
            i += 1;
            continue;
        }
        while i < len && bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        let raw_val = if bytes.get(i) == Some(&b'=') {
            i += 1;
            while i < len && bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                i += 1;
            }
            if let Some(&q @ (b'"' | b'\'')) = bytes.get(i) {
                i += 1;
                let v_start = i;
                while i < len && bytes.get(i) != Some(&q) {
                    i += 1;
                }
                let val = attr_str.get(v_start..i).unwrap_or("");
                if i < len {
                    i += 1;
                }
                let quote_ch = if q == b'"' { '"' } else { '\'' };
                format!("{quote_ch}{val}{quote_ch}")
            } else {
                let v_start = i;
                while i < len && bytes.get(i).is_some_and(|b| !b.is_ascii_whitespace()) {
                    i += 1;
                }
                let val = attr_str.get(v_start..i).unwrap_or("");
                format!("\"{val}\"")
            }
        } else {
            "\"\"".to_owned()
        };

        if name != "viewBox" && name != "width" && name != "height" {
            attrs.push((name.to_owned(), raw_val));
        }
    }
    attrs
}

pub fn crop_svg_to_zoom(svg: &str, zoom: &ResolvedZoom) -> Result<String, ZoomError> {
    let (vx, vy, vw, vh) = zoom.viewbox;
    if !vx.is_finite()
        || !vy.is_finite()
        || !vw.is_finite()
        || !vh.is_finite()
        || vw <= 0.0
        || vh <= 0.0
    {
        return Err(ZoomError("zoom viewbox must be finite and positive"));
    }
    if zoom.width_px == 0 || zoom.height_px == 0 {
        return Err(ZoomError("zoom output dimensions must be positive"));
    }

    let (start, end, self_closing) = find_root_svg_span(svg).ok_or(ZoomError(
        "input does not contain a valid root <svg> element",
    ))?;
    let prefix = svg.get(..start).unwrap_or("");
    let suffix = svg.get(end..).unwrap_or("");
    let tag_end_inner = if self_closing { end - 2 } else { end - 1 };
    let attr_str = svg.get((start + 4)..tag_end_inner).unwrap_or("");
    let preserved = parse_preserved_attrs(attr_str);

    let mut new_tag = String::from("<svg");
    for (name, quoted_val) in preserved {
        new_tag.push(' ');
        new_tag.push_str(&name);
        new_tag.push('=');
        new_tag.push_str(&quoted_val);
    }
    new_tag.push_str(&format!(
        " width=\"{}\" height=\"{}\" viewBox=\"{} {} {} {}\"",
        zoom.width_px,
        zoom.height_px,
        fmt_num(vx),
        fmt_num(vy),
        fmt_num(vw),
        fmt_num(vh),
    ));
    if self_closing {
        new_tag.push_str("/>");
    } else {
        new_tag.push('>');
    }

    let mut out = String::with_capacity(prefix.len() + new_tag.len() + suffix.len());
    out.push_str(prefix);
    out.push_str(&new_tag);
    out.push_str(suffix);
    Ok(out)
}
