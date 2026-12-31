use std::collections::BTreeSet;

use crate::render::json_escape;

const HALF_CROP_MM: f64 = 30.0;
const CROP_SIZE_MM: f64 = 60.0;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FixIt {
    pub rule: &'static str,
    pub severity: &'static str,
    pub part: Option<String>,
    pub view: Option<String>,
    pub sheet_mm: Option<[f64; 2]>,
    pub crop_box_mm: Option<[f64; 4]>,
    pub message: String,
    pub suggested_fix: String,
}

impl FixIt {
    pub(crate) fn to_json(&self) -> String {
        let part = opt_str(self.part.as_deref());
        let view = opt_str(self.view.as_deref());
        let sheet_mm = self
            .sheet_mm
            .map_or_else(|| "null".to_owned(), |[x, y]| format!("[{},{}]", fmt_num(x), fmt_num(y)));
        let crop_box_mm = self.crop_box_mm.map_or_else(
            || "null".to_owned(),
            |[x0, y0, x1, y1]| {
                format!(
                    "[{},{},{},{}]",
                    fmt_num(x0),
                    fmt_num(y0),
                    fmt_num(x1),
                    fmt_num(y1)
                )
            },
        );
        format!(
            "{{\"rule\":{},\"severity\":{},\"part\":{part},\"view\":{view},\"sheet_mm\":{sheet_mm},\"crop_box_mm\":{crop_box_mm},\"message\":{},\"suggested_fix\":{}}}",
            json_escape(self.rule),
            json_escape(self.severity),
            json_escape(&self.message),
            json_escape(&self.suggested_fix)
        )
    }
}

pub(crate) fn build_fixits(warnings: &[String], notes: &[String]) -> Vec<FixIt> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for msg in warnings {
        if seen.insert(msg.as_str()) {
            out.push(parse_fixit("warning", msg));
        }
    }
    for msg in notes {
        if seen.insert(msg.as_str()) {
            out.push(parse_fixit("note", msg));
        }
    }
    out
}

pub(crate) fn error_fixits(reasons: &[String]) -> Vec<FixIt> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for msg in reasons {
        if seen.insert(msg.as_str()) {
            out.push(parse_fixit("error", msg));
        }
    }
    out
}

pub(crate) fn fixits_json(items: &[FixIt]) -> String {
    items.iter().map(FixIt::to_json).collect::<Vec<_>>().join(",")
}

pub(crate) fn parse_fixit(severity: &'static str, message: &str) -> FixIt {
    let (part, view) = extract_part_view(message);
    let sheet_mm = extract_sheet_mm(message);
    let crop_box_mm = sheet_mm.map(crop_box);
    let (rule, fallback_fix) = classify(message);
    let suggested_fix = extract_advice(message)
        .filter(|text| !text.is_empty())
        .unwrap_or(fallback_fix)
        .to_owned();
    FixIt {
        rule,
        severity,
        part,
        view,
        sheet_mm,
        crop_box_mm,
        message: message.to_owned(),
        suggested_fix,
    }
}

pub(crate) fn lint_suggested_fix(code: &str) -> &'static str {
    if code.starts_with("ARCL-NORM") || code.starts_with("NORM") {
        "Pin the normative standard edition with `arc check --fix --body <BODY> --code <CODE> --edition <EDITION>`."
    } else if code.starts_with("ARCL-FMT") || code.starts_with("FMT") {
        "Run `arc check --fix` to format the source file."
    } else {
        "Inspect the reported line and column and update the declaration to satisfy the rule."
    }
}

fn opt_str(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_owned(), json_escape)
}

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    let raw = format!("{value:.2}");
    let trimmed = raw
        .trim_end_matches('0')
        .trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn crop_box(at: [f64; 2]) -> [f64; 4] {
    let [x, y] = at;
    let x0 = (x - HALF_CROP_MM).max(0.0);
    let y0 = (y - HALF_CROP_MM).max(0.0);
    [x0, y0, x0 + CROP_SIZE_MM, y0 + CROP_SIZE_MM]
}

fn extract_part_view(message: &str) -> (Option<String>, Option<String>) {
    if let Some((before, after)) = message.split_once(" in view ") {
        let part_raw = before.rsplit_once(": ").map_or(before, |(_, tail)| tail).trim();
        let view_raw = after.split_once(':').map_or(after, |(head, _)| head).trim();
        return (non_empty(part_raw), non_empty(view_raw));
    }
    if let Some((prefix, _)) = message.split_once(": ") {
        let trimmed = prefix.trim();
        if !is_lint_code(trimmed) && is_identifier_like(trimmed) {
            return (Some(trimmed.to_owned()), None);
        }
        return (None, None);
    }
    if message.contains("take the same space")
        && let Some((first, _)) = message.split_once(" and ")
    {
        let trimmed = first.trim();
        if is_identifier_like(trimmed) {
            return (Some(trimmed.to_owned()), None);
        }
    }
    (None, None)
}

fn non_empty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn is_identifier_like(text: &str) -> bool {
    !text.is_empty()
        && !text.chars().all(|ch| ch.is_ascii_digit())
        && text
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
}

fn is_lint_code(text: &str) -> bool {
    if let Some((head, tail)) = text.split_once('-') {
        !head.is_empty()
            && !tail.is_empty()
            && head.chars().all(|ch| ch.is_ascii_uppercase())
            && tail.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    } else {
        let mut chars = text.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        let rest: String = chars.collect();
        first.is_ascii_uppercase()
            && !rest.is_empty()
            && rest.chars().all(|ch| ch.is_ascii_digit())
    }
}

fn extract_sheet_mm(message: &str) -> Option<[f64; 2]> {
    let mut rest = message;
    while let Some(pos) = rest.find("near ") {
        let after = rest.get(pos + "near ".len()..)?;
        if let Some((coords, tail)) = parse_pair(after)
            && tail_mentions_sheet_mm(tail)
        {
            return Some(coords);
        }
        rest = after;
    }
    None
}

fn tail_mentions_sheet_mm(mut tail: &str) -> bool {
    loop {
        if tail.starts_with(" mm") {
            return true;
        }
        let Some(rest) = tail.strip_prefix(';') else {
            return false;
        };
        let Some((_, next)) = parse_pair(rest) else {
            return false;
        };
        tail = next;
    }
}

fn parse_pair(input: &str) -> Option<([f64; 2], &str)> {
    let (x, after_x) = parse_number(input.trim_start())?;
    let after_comma = after_x.trim_start().strip_prefix(',')?;
    let (y, tail) = parse_number(after_comma.trim_start())?;
    Some(([x, y], tail))
}

fn parse_number(input: &str) -> Option<(f64, &str)> {
    let bytes = input.as_bytes();
    let mut idx = 0_usize;
    if bytes.get(idx) == Some(&b'-') {
        idx += 1;
    }
    let digits_start = idx;
    while bytes.get(idx).is_some_and(u8::is_ascii_digit) {
        idx += 1;
    }
    if idx == digits_start {
        return None;
    }
    if bytes.get(idx) == Some(&b'.') {
        let dot = idx;
        idx += 1;
        let frac_start = idx;
        while bytes.get(idx).is_some_and(u8::is_ascii_digit) {
            idx += 1;
        }
        if idx == frac_start {
            idx = dot;
        }
    }
    let token = input.get(..idx)?;
    let value = token.parse::<f64>().ok()?;
    let tail = input.get(idx..)?;
    Some((value, tail))
}

fn extract_advice(message: &str) -> Option<&str> {
    if let Some((_, after)) = message.split_once(" mm on the sheet; ") {
        return Some(after.trim());
    }
    if let Some((_, after)) = message.split_once(" — ") {
        return Some(after.trim());
    }
    if let Some((_, after)) = message.rsplit_once("; ") {
        let trimmed = after.trim();
        if parse_pair(trimmed).is_none() {
            return Some(trimmed);
        }
    }
    None
}

fn classify(message: &str) -> (&'static str, &'static str) {
    if message.contains("outline stroke ends in the open")
        || message.contains("outline strokes end in the open")
    {
        return (
            "open_outline",
            "Close the open outline stroke onto its meeting edge or remove the stray stroke.",
        );
    }
    if message.contains("outline strokes run beside each other closer than") {
        return (
            "double_outline",
            "Merge or suppress the duplicate nearby outline stroke so only one stroke is drawn.",
        );
    }
    if message.contains("a hatched face has no outline or break line along its border")
        || message.contains("stretches of a hatched border have no outline or break line")
    {
        return (
            "unbordered_hatch",
            "Draw the outline or break line along the border of the hatched cut face.",
        );
    }
    if message.contains("the leaders of ") && message.contains(" cross near ") {
        return (
            "leader_crossing",
            "Give one of the crossing leaders a different `toward` angle or side.",
        );
    }
    if message.contains("line runs through the text") {
        return (
            "text_line_overlap",
            "Give the dimension or label a `shift`, or use a larger `sheet` or another view.",
        );
    }
    if message.contains("text \"") && message.contains(" overlaps ") {
        return (
            "text_overlap",
            "Shift one of the overlapping labels so the text boxes stay clear of each other.",
        );
    }
    if message.contains("balloon \"") && message.contains(" overlaps ") {
        return (
            "balloon_overlap",
            "Move the conflicting part balloon to a clear side or angle.",
        );
    }
    if message.contains("overflows the printable frame")
        || message.contains("intrudes into a title block or table")
    {
        return (
            "frame_overflow",
            "Use a larger sheet size, smaller scale, or shift the view or label inside the printable frame.",
        );
    }
    if message.contains("the rows of \"") && message.contains(" mm apart") {
        return (
            "dim_row_spacing",
            "Increase the spacing between dimension rows or move one dimension to another row.",
        );
    }
    if message.contains("the arrow of \"") && message.contains("does not touch its curve") {
        return (
            "radius_arrow_gap",
            "Ensure the radius dimension targets a visible arc or circle edge on this view.",
        );
    }
    if message.contains("does not point at the centre") {
        return (
            "radius_alignment",
            "Drop the along-shift on the radius dimension so its leader points at the center.",
        );
    }
    if message.contains("share the BOM name") {
        return (
            "duplicate_bom_name",
            "Give each distinct part a unique name so BOM entries stay unambiguous.",
        );
    }
    if message.contains("take the same space") {
        return (
            "part_overlap",
            "Separate the overlapping solids or correct their join/offset dimensions.",
        );
    }
    if message.contains("is left out:") {
        return (
            "mark_ignored",
            "Reference named features with `side`, `row`, `toward`, and `shift` instead of raw points.",
        );
    }
    if message.contains("was ignored;") {
        return (
            "cad_hint_ignored",
            "Remove or rename the ignored `cad` hint to match a supported key.",
        );
    }
    if message.contains("the section is cut seen from")
        || message.contains("the steps of cad.section_path")
    {
        return (
            "sheet_section_hint",
            "Adjust the section view direction or add the referenced view in `cad.views`.",
        );
    }
    if message.contains("nothing is laid open around") {
        return (
            "unopened_spot",
            "Mark the holding part `whole = true` or include the named view in `cad.views`.",
        );
    }
    if message.contains("leaves part of a named solid outside its border") {
        return (
            "window_clipped",
            "Expand the detail window or name all solids that carry the cut feature.",
        );
    }
    if message.contains("the parts list stands in ") {
        return (
            "parts_list_columns",
            "No geometry edit required; enlarge the sheet if a single-column parts list is preferred.",
        );
    }
    if message.contains("leaves room on the ") && message.contains("fits it too:") {
        return (
            "scale_room_hint",
            "Increase `cad.scale` or leave `scale` unset to use the larger standard scale.",
        );
    }
    if message.contains("sizes fit no chosen view") {
        return (
            "unshown_size",
            "Add a view that shows the listed feature dimensions.",
        );
    }
    if message.contains("does not carry ")
        || message.contains("is not in this file;")
        || message.contains("cannot show only")
    {
        return (
            "format_limitation",
            "Emit `dxf` or `dwg` when editable CAD layers are needed, or emit the missing artifact separately.",
        );
    }
    if let Some((prefix, _)) = message.split_once(": ")
        && is_lint_code(prefix.trim())
    {
        return ("lint_error", lint_suggested_fix(prefix.trim()));
    }
    (
        "sheet_note",
        "Inspect the reported message and adjust the part, view, or `cad` layout hints as needed.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_double_outline_note_with_crop_box() {
        let msg = "stick in view front: 2 pairs of outline strokes run beside each other closer than 0.7 mm, near 112, 529 mm on the sheet; draw one stroke";
        let got = parse_fixit("note", msg);
        assert_eq!(got.rule, "double_outline");
        assert_eq!(got.severity, "note");
        assert_eq!(got.part.as_deref(), Some("stick"));
        assert_eq!(got.view.as_deref(), Some("front"));
        assert_eq!(got.sheet_mm, Some([112.0, 529.0]));
        assert_eq!(got.crop_box_mm, Some([82.0, 499.0, 142.0, 559.0]));
        assert_eq!(got.suggested_fix, "draw one stroke");
    }

    #[test]
    fn parses_open_outline_with_multiple_coords_and_space_view() {
        let msg = "base in view section A: 3 outline strokes end in the open, near 588, 238; 588, 239; 587, 124 mm on the sheet; close it on the outline it should meet or remove it";
        let got = parse_fixit("warning", msg);
        assert_eq!(got.rule, "open_outline");
        assert_eq!(got.severity, "warning");
        assert_eq!(got.part.as_deref(), Some("base"));
        assert_eq!(got.view.as_deref(), Some("section A"));
        assert_eq!(got.sheet_mm, Some([588.0, 238.0]));
        assert_eq!(got.crop_box_mm, Some([558.0, 208.0, 618.0, 268.0]));
        assert_eq!(
            got.suggested_fix,
            "close it on the outline it should meet or remove it"
        );
    }

    #[test]
    fn clamps_crop_box_origin_at_zero() {
        let msg = "pin in view front: an outline stroke ends in the open, near 10, 15 mm on the sheet; close it on the outline it should meet or remove it";
        let got = parse_fixit("note", msg);
        assert_eq!(got.crop_box_mm, Some([0.0, 0.0, 60.0, 60.0]));
    }

    #[test]
    fn parses_page_prefixed_leader_crossing() {
        let msg = "shaft_ii-w2: the leaders of an item and an item cross near 176, 258 mm on the sheet; give one another `toward`";
        let got = parse_fixit("note", msg);
        assert_eq!(got.rule, "leader_crossing");
        assert_eq!(got.part.as_deref(), Some("shaft_ii-w2"));
        assert_eq!(got.view, None);
        assert_eq!(got.sheet_mm, Some([176.0, 258.0]));
        assert_eq!(got.suggested_fix, "give one another `toward`");
    }

    #[test]
    fn parses_text_line_overlap_and_duplicate_bom() {
        let text_msg = "a outline line runs through the text \"⌀45 H7/p6\" near 307, 308 mm on the sheet; give the size a `shift`, or make room with a larger `sheet` or one more view";
        let text_fix = parse_fixit("note", text_msg);
        assert_eq!(text_fix.rule, "text_line_overlap");
        assert_eq!(text_fix.part, None);
        assert_eq!(text_fix.sheet_mm, Some([307.0, 308.0]));

        let bom_msg = "two distinct parts share the BOM name \"Shim pack, shaft I\" — give each distinct part a unique name";
        let bom_fix = parse_fixit("note", bom_msg);
        assert_eq!(bom_fix.rule, "duplicate_bom_name");
        assert_eq!(bom_fix.sheet_mm, None);
        assert_eq!(bom_fix.crop_box_mm, None);
        assert_eq!(bom_fix.suggested_fix, "give each distinct part a unique name");
    }

    #[test]
    fn deduplicates_warning_over_note() {
        let msg = "base in view front: an outline stroke ends in the open, near 100, 100 mm on the sheet; close it".to_owned();
        let items = build_fixits(std::slice::from_ref(&msg), std::slice::from_ref(&msg));
        assert_eq!(items.len(), 1);
        assert_eq!(items.first().map(|item| item.severity), Some("warning"));
    }
}
