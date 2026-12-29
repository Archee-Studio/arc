use crate::layout::zoom::ZoomRegion;

struct GroupEntry {
    name: String,
    tags: Vec<String>,
    bbox: Option<(f64, f64, f64, f64)>,
}

fn union_opt(
    acc: Option<(f64, f64, f64, f64)>,
    bb: (f64, f64, f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    Some(acc.map_or(bb, |a| (a.0.min(bb.0), a.1.min(bb.1), a.2.max(bb.2), a.3.max(bb.3))))
}

fn is_ignored_container(id: &str) -> bool {
    matches!(id, "sheet-border" | "entities-2d" | "title-block" | "sheet")
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (idx, &b) in s.as_bytes().iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

pub(crate) fn extract_svg_zoom_regions(svg: &str) -> Vec<ZoomRegion> {
    let mut regions = Vec::new();
    let mut groups: Vec<GroupEntry> = Vec::new();
    let mut pos = 0_usize;
    while let Some(rel) = svg.get(pos..).and_then(|s| s.find('<')) {
        let start = pos.saturating_add(rel);
        let Some(after) = svg.get(start.saturating_add(1)..) else {
            break;
        };
        if after.starts_with("!--") {
            let Some(end) = after.find("-->") else { break };
            pos = start.saturating_add(end).saturating_add(4);
            continue;
        }
        if after.starts_with('?') {
            let Some(end) = after.find("?>") else { break };
            pos = start.saturating_add(end).saturating_add(3);
            continue;
        }
        let Some(gt_rel) = find_tag_end(after) else { break };
        let raw_tag = after.get(..gt_rel).unwrap_or("").trim();
        let next_pos = start.saturating_add(gt_rel).saturating_add(2);
        if raw_tag.strip_prefix('/').map(str::trim) == Some("g") {
            if let Some(done) = groups.pop()
                && let Some(bb) = done.bbox
            {
                if !done.name.is_empty() && !is_ignored_container(&done.name) {
                    regions.push(ZoomRegion {
                        name: done.name,
                        tags: done.tags,
                        bbox_mm: bb,
                    });
                }
                if let Some(parent) = groups.last_mut() {
                    parent.bbox = union_opt(parent.bbox, bb);
                }
            }
            pos = next_pos;
            continue;
        }
        if raw_tag.starts_with('/') || raw_tag.starts_with('!') {
            pos = next_pos;
            continue;
        }
        let self_closing = raw_tag.ends_with('/');
        let inner = raw_tag.strip_suffix('/').unwrap_or(raw_tag).trim();
        let (tag_name, attr_str) = match inner.find(char::is_whitespace) {
            Some(idx) => (inner.get(..idx).unwrap_or(""), inner.get(idx..).unwrap_or("")),
            None => (inner, ""),
        };
        let attrs = parse_xml_attrs(attr_str);
        if tag_name == "g" && !self_closing {
            let name = attr_val(&attrs, "data-entity")
                .or_else(|| attr_val(&attrs, "data-label"))
                .or_else(|| attr_val(&attrs, "data-view"))
                .or_else(|| attr_val(&attrs, "id"))
                .unwrap_or("")
                .to_owned();
            let tags = collect_tags(&attrs, &[]);
            groups.push(GroupEntry { name, tags, bbox: None });
            pos = next_pos;
            continue;
        }
        if let Some(bb) = element_bbox(tag_name, &attrs) {
            for grp in &mut groups {
                grp.bbox = union_opt(grp.bbox, bb);
            }
            let entity = attr_val(&attrs, "data-entity")
                .or_else(|| attr_val(&attrs, "data-label"))
                .or_else(|| attr_val(&attrs, "id"));
            if let Some(name) = entity
                && !is_ignored_container(name)
            {
                let tags = collect_tags(&attrs, &groups);
                regions.push(ZoomRegion { name: name.to_owned(), tags, bbox_mm: bb });
            } else if tag_name == "text"
                && !self_closing
                && let Some(text_end) = svg.get(next_pos..).and_then(|s| s.find("</text>"))
            {
                let label = svg
                    .get(next_pos..next_pos.saturating_add(text_end))
                    .unwrap_or("")
                    .trim();
                if !label.is_empty() {
                    regions.push(ZoomRegion {
                        name: label.to_owned(),
                        tags: vec!["text".to_owned()],
                        bbox_mm: bb,
                    });
                }
            }
        }
        pos = next_pos;
    }
    regions
}

fn collect_tags(attrs: &[(&str, &str)], groups: &[GroupEntry]) -> Vec<String> {
    let mut tags = Vec::new();
    for key in ["data-kind", "data-label", "data-view", "data-tags", "id"] {
        if let Some(v) = attr_val(attrs, key) {
            tags.push(v.to_owned());
        }
    }
    for grp in groups {
        tags.extend(grp.tags.iter().cloned());
    }
    tags
}

fn element_bbox(tag: &str, attrs: &[(&str, &str)]) -> Option<(f64, f64, f64, f64)> {
    match tag {
        "circle" => {
            let (cx, cy) = (attr_f64(attrs, "cx")?, attr_f64(attrs, "cy")?);
            let r = attr_f64(attrs, "r")?.abs();
            Some((cx - r, cy - r, cx + r, cy + r))
        }
        "ellipse" => {
            let (cx, cy) = (attr_f64(attrs, "cx")?, attr_f64(attrs, "cy")?);
            let (rx, ry) = (attr_f64(attrs, "rx")?.abs(), attr_f64(attrs, "ry")?.abs());
            Some((cx - rx, cy - ry, cx + rx, cy + ry))
        }
        "line" => {
            let (x1, y1) = (attr_f64(attrs, "x1")?, attr_f64(attrs, "y1")?);
            let (x2, y2) = (attr_f64(attrs, "x2")?, attr_f64(attrs, "y2")?);
            Some((x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)))
        }
        "rect" if attr_val(attrs, "id") != Some("sheet-border") => {
            let (x, y) = (attr_f64(attrs, "x").unwrap_or(0.0), attr_f64(attrs, "y").unwrap_or(0.0));
            let (w, h) = (attr_f64(attrs, "width")?, attr_f64(attrs, "height")?);
            Some((x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)))
        }
        "path" => path_bbox(attr_val(attrs, "d")?),
        "text" => {
            let (x, y) = (attr_f64(attrs, "x")?, attr_f64(attrs, "y")?);
            Some((x, y, x, y))
        }
        _ => None,
    }
}

fn path_bbox(d: &str) -> Option<(f64, f64, f64, f64)> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_digit() || matches!(ch, '.' | '-' | '+' | 'e' | 'E') {
            if matches!(ch, '-' | '+') && !cur.is_empty() && !cur.ends_with(['e', 'E']) {
                if let Ok(v) = cur.parse::<f64>()
                    && v.is_finite()
                {
                    nums.push(v);
                }
                cur.clear();
            }
            cur.push(ch);
        } else if !cur.is_empty() {
            if let Ok(v) = cur.parse::<f64>()
                && v.is_finite()
            {
                nums.push(v);
            }
            cur.clear();
        }
    }
    if !cur.is_empty()
        && let Ok(v) = cur.parse::<f64>()
        && v.is_finite()
    {
        nums.push(v);
    }
    let mut bb = None;
    let mut idx = 0_usize;
    while idx.saturating_add(1) < nums.len() {
        if let (Some(&x), Some(&y)) = (nums.get(idx), nums.get(idx.saturating_add(1))) {
            bb = union_opt(bb, (x, y, x, y));
        }
        idx = idx.saturating_add(2);
    }
    bb
}

fn attr_val<'a>(attrs: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    attrs.iter().find_map(|(k, v)| (*k == key).then_some(*v))
}

fn attr_f64(attrs: &[(&str, &str)], key: &str) -> Option<f64> {
    attr_val(attrs, key)?.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_xml_attrs(attr_str: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let bytes = attr_str.as_bytes();
    let mut i = 0_usize;
    while i < bytes.len() {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i = i.saturating_add(1);
        }
        let k_start = i;
        while bytes
            .get(i)
            .is_some_and(|&b| !b.is_ascii_whitespace() && b != b'=' && b != b'/')
        {
            i = i.saturating_add(1);
        }
        let key = attr_str.get(k_start..i).unwrap_or("");
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i = i.saturating_add(1);
        }
        if bytes.get(i) != Some(&b'=') {
            i = i.saturating_add(1);
            continue;
        }
        i = i.saturating_add(1);
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i = i.saturating_add(1);
        }
        if let Some(&q @ (b'"' | b'\'')) = bytes.get(i) {
            i = i.saturating_add(1);
            let v_start = i;
            while bytes.get(i).is_some_and(|&b| b != q) {
                i = i.saturating_add(1);
            }
            let val = attr_str.get(v_start..i).unwrap_or("");
            i = i.saturating_add(1);
            if !key.is_empty() {
                out.push((key, val));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{extract_svg_zoom_regions, path_bbox};

    #[test]
    fn closing_glyph_does_not_pop_group_and_bboxes_stay_valid() {
        let svg = r#"<svg><g data-entity="bolt"><glyph></glyph><circle cx="10" cy="20" r="-5"/><rect x="30" y="40" width="-10" height="5"/></g></svg>"#;
        let regions = extract_svg_zoom_regions(svg);
        let bolt = regions.iter().find(|r| r.name == "bolt");
        assert!(bolt.is_some(), "regions: {regions:?}");
        if let Some(r) = bolt {
            assert!((r.bbox_mm.0 - 5.0).abs() < 1e-9, "{:?}", r.bbox_mm);
            assert!((r.bbox_mm.1 - 15.0).abs() < 1e-9, "{:?}", r.bbox_mm);
            assert!((r.bbox_mm.2 - 30.0).abs() < 1e-9, "{:?}", r.bbox_mm);
            assert!((r.bbox_mm.3 - 45.0).abs() < 1e-9, "{:?}", r.bbox_mm);
        }
        assert_eq!(path_bbox("M 1e400 0"), None);
        let quoted_gt = r#"<svg><g data-entity="a > b"><circle cx="10" cy="20" r="5"/></g></svg>"#;
        let qregions = extract_svg_zoom_regions(quoted_gt);
        assert!(qregions.iter().any(|r| r.name == "a > b"), "qregions: {qregions:?}");
    }
}
