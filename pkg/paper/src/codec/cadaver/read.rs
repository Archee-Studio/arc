use std::collections::HashMap;
use std::f64::consts::TAU;

use crate::codec::layers::ink_from_layer_and_line;
use crate::codec::provenance::OWNER_APP_ID;
use crate::error::PaperError;
use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::paper::{Anchor, Item, Sheet, Words};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DxfLayer {
    pub(crate) name: String,
    pub(crate) color: i16,
    pub(crate) line_weight: i16,
    pub(crate) linetype: String,
}

#[derive(Default)]
pub(crate) struct ParsedHeader {
    pub(crate) insunits: i16,
    pub(crate) paper_limits_max: (f64, f64),
}

pub(crate) enum RawKind {
    Line {
        start: [f64; 2],
        end: [f64; 2],
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
    Ellipse {
        center: [f64; 2],
        major: [f64; 2],
        ratio: f64,
        start_param: f64,
        end_param: f64,
    },
    LwPolyline {
        vertices: Vec<([f64; 2], f64)>,
        closed: bool,
    },
    Text {
        insert: [f64; 2],
        align: [f64; 2],
        has_align: bool,
        halign: i16,
        valign: i16,
        height: f64,
        rotation_deg: f64,
        value: String,
    },
    MText {
        insert: [f64; 2],
        attachment: i16,
        height: f64,
        rotation_deg: f64,
        dir: Option<[f64; 2]>,
        value: String,
    },
    Other,
}

pub(crate) struct RawEntity {
    pub(crate) handle: u64,
    pub(crate) owner: u64,
    pub(crate) paper_space: bool,
    pub(crate) layer: String,
    pub(crate) linetype: String,
    pub(crate) invisible: bool,
    pub(crate) owner_tag: Option<String>,
    pub(crate) kind: RawKind,
}

pub(crate) struct RawGroup {
    pub(crate) handle: u64,
    pub(crate) description: String,
    pub(crate) entities: Vec<u64>,
}

pub(crate) struct ParsedDxf {
    pub(crate) header: ParsedHeader,
    pub(crate) layers: Vec<DxfLayer>,
    pub(crate) model_space_handle: Option<u64>,
    pub(crate) entities: Vec<RawEntity>,
    pub(crate) groups: Vec<RawGroup>,
    pub(crate) group_names: HashMap<u64, String>,
}

struct Pairs<'a> {
    lines: std::str::Lines<'a>,
}

impl Iterator for Pairs<'_> {
    type Item = (i32, String);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let code_line = self.lines.next()?;
            let val_line = self.lines.next()?;
            let code = code_line.trim().parse::<i32>().ok()?;
            if code == 999 {
                continue;
            }
            let val = val_line.strip_suffix('\r').unwrap_or(val_line).to_owned();
            return Some((code, val));
        }
    }
}

type Stream<'a> = std::iter::Peekable<Pairs<'a>>;

fn parse_hex(s: &str) -> u64 {
    u64::from_str_radix(s.trim(), 16).unwrap_or(0)
}

fn parse_f64(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

fn parse_i16(s: &str) -> i16 {
    s.trim().parse::<i16>().unwrap_or(0)
}

fn parse_i32(s: &str) -> i32 {
    s.trim().parse::<i32>().unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    None,
    Header,
    Tables,
    Entities,
    Objects,
}

fn dxf_err(msg: &str) -> PaperError {
    PaperError::Write(format!("cadaver DXF read: {msg}"))
}

pub(crate) fn is_ascii_dxf(bytes: &[u8]) -> bool {
    if bytes.get(..4) == Some(b"AC10".as_slice()) || bytes.starts_with(b"AutoCAD Binary DXF") {
        return false;
    }
    let head = String::from_utf8_lossy(bytes.get(..256).unwrap_or(bytes));
    let mut lines = head.lines().map(str::trim);
    matches!(
        (lines.next(), lines.next()),
        (Some("0"), Some("SECTION")) | (Some("999"), Some(_))
    )
}

fn skip_to_zero(pairs: &mut Stream<'_>) {
    while pairs.peek().is_some_and(|(c, _)| *c != 0) {
        let _skip = pairs.next();
    }
}

pub(crate) fn parse_dxf(bytes: &[u8]) -> Result<ParsedDxf, PaperError> {
    if bytes.is_empty() {
        return Err(dxf_err("empty DXF input"));
    }
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(dxf_err("expected ASCII DXF"));
    }
    let text = String::from_utf8_lossy(bytes);
    let mut pairs = Pairs {
        lines: text.lines(),
    }
    .peekable();
    let mut out = ParsedDxf {
        header: ParsedHeader::default(),
        layers: Vec::new(),
        model_space_handle: None,
        entities: Vec::new(),
        groups: Vec::new(),
        group_names: HashMap::new(),
    };
    let mut section = Section::None;
    let mut expect_name = false;
    while let Some((code, val)) = pairs.next() {
        if code == 0 && val.trim() == "SECTION" {
            expect_name = true;
            continue;
        }
        if expect_name {
            expect_name = false;
            section = if code == 2 {
                match val.trim() {
                    "HEADER" => Section::Header,
                    "TABLES" => Section::Tables,
                    "ENTITIES" => Section::Entities,
                    "OBJECTS" => Section::Objects,
                    _ => Section::None,
                }
            } else {
                Section::None
            };
            continue;
        }
        if code == 0 && val.trim() == "ENDSEC" {
            section = Section::None;
            continue;
        }
        match section {
            Section::Header if code == 9 => parse_header(&mut out.header, &val, &mut pairs),
            Section::Tables if code == 0 && val.trim() == "TABLE" => {
                parse_table(&mut out, &mut pairs);
            }
            Section::Entities if code == 0 => {
                out.entities.push(parse_entity(val.trim(), &mut pairs));
            }
            Section::Objects if code == 0 => parse_object(val.trim(), &mut out, &mut pairs),
            _ => {}
        }
    }
    Ok(out)
}

fn parse_header(header: &mut ParsedHeader, var: &str, pairs: &mut Stream<'_>) {
    let var = var.trim();
    while pairs.peek().is_some_and(|(c, _)| *c != 0 && *c != 9) {
        let Some((c, v)) = pairs.next() else {
            break;
        };
        match (var, c) {
            ("$INSUNITS", 70) => header.insunits = parse_i16(&v),
            ("$PLIMMAX", 10) => header.paper_limits_max.0 = parse_f64(&v),
            ("$PLIMMAX", 20) => header.paper_limits_max.1 = parse_f64(&v),
            _ => {}
        }
    }
}

fn parse_table(out: &mut ParsedDxf, pairs: &mut Stream<'_>) {
    let mut name = String::new();
    while pairs.peek().is_some_and(|(c, _)| *c != 0) {
        if let Some((2, v)) = pairs.next() {
            name = v.trim().to_owned();
        }
    }
    while let Some((c, v)) = pairs.peek() {
        if *c == 0 && v.trim() == "ENDTAB" {
            let _end = pairs.next();
            break;
        }
        if *c != 0 {
            let _skip = pairs.next();
            continue;
        }
        let Some((_, rec_kind)) = pairs.next() else {
            break;
        };
        match (name.as_str(), rec_kind.trim()) {
            ("LAYER", "LAYER") => {
                let mut layer = DxfLayer {
                    name: String::new(),
                    color: 7,
                    line_weight: -3,
                    linetype: "Continuous".to_owned(),
                };
                while pairs.peek().is_some_and(|(rc, _)| *rc != 0) {
                    let Some((rc, rv)) = pairs.next() else {
                        break;
                    };
                    match rc {
                        2 => layer.name = rv.trim().to_owned(),
                        6 => layer.linetype = rv.trim().to_owned(),
                        62 => layer.color = parse_i16(&rv).abs(),
                        370 => layer.line_weight = parse_i16(&rv),
                        _ => {}
                    }
                }
                if !layer.name.is_empty() {
                    out.layers.push(layer);
                }
            }
            ("BLOCK_RECORD", "BLOCK_RECORD") => {
                let (mut handle, mut bname) = (0_u64, String::new());
                while pairs.peek().is_some_and(|(rc, _)| *rc != 0) {
                    let Some((rc, rv)) = pairs.next() else {
                        break;
                    };
                    match rc {
                        5 => handle = parse_hex(&rv),
                        2 => bname = rv.trim().to_owned(),
                        _ => {}
                    }
                }
                if bname.eq_ignore_ascii_case("*Model_Space") && handle != 0 {
                    out.model_space_handle = Some(handle);
                }
            }
            _ => skip_to_zero(pairs),
        }
    }
}

fn parse_entity(kind_name: &str, pairs: &mut Stream<'_>) -> RawEntity {
    let mut handle = 0_u64;
    let mut owner = 0_u64;
    let mut paper_space = false;
    let mut layer = "0".to_owned();
    let mut linetype = "ByLayer".to_owned();
    let mut invisible = false;
    let mut in_brace = false;
    let mut xdata_app = String::new();
    let mut owner_tag: Option<String> = None;
    let (mut p10, mut p11, mut has_11) = ((0.0_f64, 0.0_f64), (0.0_f64, 0.0_f64), false);
    let (mut f40, mut f41, mut f42) = (0.0_f64, 0.0_f64, 0.0_f64);
    let (mut f50, mut f51, mut has_50) = (0.0_f64, 0.0_f64, false);
    let (mut i70, mut i71, mut i72, mut i73) = (0_i32, 1_i16, 0_i16, 0_i16);
    let (mut text_val, mut mtext_prefix) = (String::new(), String::new());
    let mut verts: Vec<([f64; 2], f64)> = Vec::new();
    let mut cur_vert: Option<([f64; 2], f64)> = None;
    let is_lw = kind_name == "LWPOLYLINE";

    while pairs.peek().is_some_and(|(c, _)| *c != 0) {
        let Some((c, v)) = pairs.next() else {
            break;
        };
        if c == 1001 {
            xdata_app = v.trim().to_owned();
            continue;
        }
        if c >= 1000 {
            if c == 1000 && xdata_app == OWNER_APP_ID && owner_tag.is_none() && !v.is_empty() {
                owner_tag = Some(v);
            }
            continue;
        }
        if c == 102 {
            let t = v.trim();
            if t.starts_with('{') {
                in_brace = true;
            } else if t == "}" {
                in_brace = false;
            }
            continue;
        }
        if in_brace {
            continue;
        }
        match c {
            5 => handle = parse_hex(&v),
            330 => owner = parse_hex(&v),
            67 => paper_space = parse_i32(&v) == 1,
            8 => layer = v.trim().to_owned(),
            6 => linetype = v.trim().to_owned(),
            60 => invisible = parse_i32(&v) != 0,
            10 if is_lw => {
                if let Some(prev) = cur_vert.replace(([parse_f64(&v), 0.0], 0.0)) {
                    verts.push(prev);
                }
            }
            10 => p10.0 = parse_f64(&v),
            20 if is_lw => {
                if let Some(([_, vy], _)) = cur_vert.as_mut() {
                    *vy = parse_f64(&v);
                }
            }
            20 => p10.1 = parse_f64(&v),
            11 => {
                has_11 = true;
                p11.0 = parse_f64(&v);
            }
            21 => p11.1 = parse_f64(&v),
            40 => f40 = parse_f64(&v),
            41 => f41 = parse_f64(&v),
            42 if is_lw => {
                if let Some((_, bulge)) = cur_vert.as_mut() {
                    *bulge = parse_f64(&v);
                }
            }
            42 => f42 = parse_f64(&v),
            50 => {
                has_50 = true;
                f50 = parse_f64(&v);
            }
            51 => f51 = parse_f64(&v),
            70 => i70 = parse_i32(&v),
            71 => i71 = parse_i16(&v),
            72 => i72 = parse_i16(&v),
            73 => i73 = parse_i16(&v),
            1 => text_val = v,
            3 => mtext_prefix.push_str(&v),
            _ => {}
        }
    }
    if let Some(last) = cur_vert {
        verts.push(last);
    }
    let (p10, p11) = ([p10.0, p10.1], [p11.0, p11.1]);
    let kind = match kind_name {
        "LINE" => RawKind::Line {
            start: p10,
            end: p11,
        },
        "CIRCLE" => RawKind::Circle {
            center: p10,
            radius: f40,
        },
        "ARC" => RawKind::Arc {
            center: p10,
            radius: f40,
            start_deg: f50,
            end_deg: f51,
        },
        "ELLIPSE" => RawKind::Ellipse {
            center: p10,
            major: p11,
            ratio: f40,
            start_param: f41,
            end_param: f42,
        },
        "LWPOLYLINE" => RawKind::LwPolyline {
            vertices: verts,
            closed: (i70 & 1) != 0,
        },
        "TEXT" => RawKind::Text {
            insert: p10,
            align: p11,
            has_align: has_11,
            halign: i72,
            valign: i73,
            height: f40,
            rotation_deg: f50,
            value: text_val,
        },
        "MTEXT" => {
            mtext_prefix.push_str(&text_val);
            RawKind::MText {
                insert: p10,
                attachment: i71,
                height: f40,
                rotation_deg: f50,
                dir: if has_11 && !has_50 { Some(p11) } else { None },
                value: mtext_prefix,
            }
        }
        _ => RawKind::Other,
    };
    RawEntity {
        handle,
        owner,
        paper_space,
        layer,
        linetype,
        invisible,
        owner_tag,
        kind,
    }
}

fn parse_object(kind_name: &str, out: &mut ParsedDxf, pairs: &mut Stream<'_>) {
    match kind_name {
        "GROUP" => {
            let (mut handle, mut description, mut entities) = (0_u64, String::new(), Vec::new());
            while pairs.peek().is_some_and(|(c, _)| *c != 0) {
                let Some((c, v)) = pairs.next() else {
                    break;
                };
                match c {
                    5 => handle = parse_hex(&v),
                    300 => description = v,
                    340 => {
                        let h = parse_hex(&v);
                        if h != 0 {
                            entities.push(h);
                        }
                    }
                    _ => {}
                }
            }
            if handle != 0 {
                out.groups.push(RawGroup {
                    handle,
                    description,
                    entities,
                });
            }
        }
        "DICTIONARY" => {
            let mut pending: Option<String> = None;
            while pairs.peek().is_some_and(|(c, _)| *c != 0) {
                let Some((c, v)) = pairs.next() else {
                    break;
                };
                match c {
                    3 => pending = Some(v),
                    350 | 360 => {
                        if let Some(name) = pending.take() {
                            let h = parse_hex(&v);
                            if h != 0 {
                                let _prev = out.group_names.insert(h, name);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => skip_to_zero(pairs),
    }
}

pub(crate) fn is_model_space(entity: &RawEntity, model_handle: Option<u64>) -> bool {
    if entity.paper_space {
        return false;
    }
    match model_handle {
        Some(ms) if entity.owner != 0 => entity.owner == ms,
        _ => true,
    }
}

pub(crate) fn ink_for(layer: &str, linetype: &str) -> Ink {
    ink_from_layer_and_line(layer, linetype).unwrap_or(Ink::Outline)
}

fn convert_item(entity: &RawEntity) -> Option<Item> {
    let ink = ink_for(&entity.layer, &entity.linetype);
    let p2 = |[x, y]: [f64; 2]| P2::new(x, y);
    match &entity.kind {
        RawKind::Line { start, end } => Some(Item::Stroke(Stroke {
            ink,
            path: Path2::Line(p2(*start), p2(*end)),
        })),
        RawKind::Circle { center, radius } => Some(Item::Stroke(Stroke {
            ink,
            path: Path2::Arc {
                center: p2(*center),
                radius: *radius,
                from: 0.0,
                sweep: TAU,
            },
        })),
        RawKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => Some(Item::Stroke(Stroke {
            ink,
            path: Path2::Arc {
                center: p2(*center),
                radius: *radius,
                from: start_deg.to_radians(),
                sweep: (end_deg - start_deg).to_radians().rem_euclid(TAU),
            },
        })),
        RawKind::LwPolyline { vertices, closed } if !vertices.is_empty() => {
            let path = if vertices.iter().any(|(_, b)| b.abs() >= 1e-12) {
                let mut pts: Vec<(P2, f64)> = vertices.iter().map(|(p, b)| (p2(*p), *b)).collect();
                if *closed
                    && let Some(&first) = pts.first()
                {
                    pts.push((first.0, 0.0));
                }
                Path2::Bend(pts)
            } else {
                let mut pts: Vec<P2> = vertices.iter().map(|(p, _)| p2(*p)).collect();
                if *closed
                    && let Some(&first) = pts.first()
                {
                    pts.push(first);
                }
                Path2::Poly(pts)
            };
            Some(Item::Stroke(Stroke { ink, path }))
        }
        RawKind::Text {
            insert,
            align,
            has_align,
            halign,
            height,
            rotation_deg,
            value,
            ..
        } => {
            let anchor = match halign {
                1 | 4 => Anchor::Middle,
                2 => Anchor::Right,
                _ => Anchor::Left,
            };
            let pos = if *has_align && anchor != Anchor::Left {
                *align
            } else {
                *insert
            };
            Some(Item::Words(Words {
                at: p2(pos),
                text: value.clone(),
                height: *height,
                turn: rotation_deg.to_radians(),
                anchor,
                ink: if ink == Ink::Outline { Ink::Text } else { ink },
            }))
        }
        RawKind::MText {
            insert,
            attachment,
            height,
            rotation_deg,
            dir,
            value,
        } => {
            let turn = dir.map_or_else(|| rotation_deg.to_radians(), |[dx, dy]| dy.atan2(dx));
            let anchor = match attachment {
                2 | 5 | 8 => Anchor::Middle,
                3 | 6 | 9 => Anchor::Right,
                _ => Anchor::Left,
            };
            Some(Item::Words(Words {
                at: p2(*insert),
                text: value.clone(),
                height: *height,
                turn,
                anchor,
                ink: if ink == Ink::Outline { Ink::Text } else { ink },
            }))
        }
        _ => None,
    }
}

pub(crate) fn decode_dxf_sheet(bytes: &[u8]) -> Result<Sheet, PaperError> {
    let parsed = parse_dxf(bytes)?;
    let mut sheet = Sheet::blank(1.0);
    let (lim_x, lim_y) = parsed.header.paper_limits_max;
    if lim_x.is_finite() && lim_x > 0.0 && lim_y.is_finite() && lim_y > 0.0 {
        sheet.width = lim_x;
        sheet.height = lim_y;
    }
    for entity in &parsed.entities {
        if is_model_space(entity, parsed.model_space_handle)
            && let Some(item) = convert_item(entity)
        {
            sheet.items.push(item);
        }
    }
    Ok(sheet)
}

#[cfg(test)]
pub(crate) fn read_dxf_layers(bytes: &[u8]) -> Result<Vec<DxfLayer>, PaperError> {
    Ok(parse_dxf(bytes)?.layers)
}
