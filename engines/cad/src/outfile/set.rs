use std::io::Cursor;

use acadrust::entities::{Viewport, ViewportStatusFlags};
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgWriter, DxfWriter, EntityType, Handle, Vector2, Vector3};

use super::setup::{layers, lines, set_layout_props, start};
use super::{Made, Writer, dedup, dwg, dxf, group, order, origin};
use crate::flat::{Box2, P2};
use crate::paper::{Drawing, Item, Sheet, turned};

const fn corner(x: f64, y: f64) -> Vector3 {
    Vector3::new(x, y, 0.0)
}

fn unique_name(raw: &str, used: &mut Vec<String>) -> String {
    let base = if raw.trim().is_empty() {
        "Sheet"
    } else {
        raw.trim()
    };
    let mut candidate = base.to_owned();
    let mut suffix = 2_usize;
    while used.contains(&candidate) {
        candidate = format!("{base}_{suffix}");
        suffix += 1;
    }
    used.push(candidate.clone());
    candidate
}

fn shifted_parts(parts: &[Drawing], by: P2) -> Vec<Drawing> {
    parts
        .iter()
        .map(|part| Drawing {
            part: part.part.clone(),
            paths: part
                .paths
                .iter()
                .map(|path| path.moved(1.0, 0.0, by))
                .collect(),
            axes: part
                .axes
                .iter()
                .map(|path| path.moved(1.0, 0.0, by))
                .collect(),
            faces: part.faces.iter().map(|p| p.shift(by.x, by.y)).collect(),
            layer: part.layer.clone(),
        })
        .collect()
}

enum LayoutSlot {
    First,
    Extra,
}

fn attach_layout(
    doc: &mut CadDocument,
    sheet: &Sheet,
    name: &str,
    offset_x: f64,
    slot: LayoutSlot,
) -> Made<Handle> {
    let (wide, high) = (sheet.width, sheet.height);
    let middle = corner(wide / 2.0, high / 2.0);
    let (look, tall) = (
        corner(offset_x + middle.x / sheet.scale, middle.y / sheet.scale),
        high / sheet.scale,
    );
    let owner = match slot {
        LayoutSlot::First => {
            let mut handle = Handle::NULL;
            for object in doc.objects.values_mut() {
                match object {
                    ObjectType::Dictionary(list) => {
                        for (key, _) in &mut list.entries {
                            if key == "Layout1" {
                                name.clone_into(key);
                            }
                        }
                    }
                    ObjectType::Layout(layout) if layout.name == "Layout1" => {
                        handle = layout.block_record;
                        set_layout_props(layout, name, wide, high);
                    }
                    _ => {}
                }
            }
            let mut whole = Viewport::new();
            whole.id = 1;
            whole.status = ViewportStatusFlags::default_on();
            (whole.center, whole.view_center) = (middle, middle);
            (whole.width, whole.height) = (wide * 1.05, high * 1.05);
            whole.view_height = high * 1.05;
            doc.add_entity_to_layout(EntityType::Viewport(Box::new(whole)), name)
                .map_err(|err| err.to_string())?;
            handle
        }
        LayoutSlot::Extra => {
            let layout_handle = doc.add_layout(name).map_err(|err| err.to_string())?;
            let (mut br_handle, mut vp1_handle) = (Handle::NULL, Handle::NULL);
            if let Some(ObjectType::Layout(layout)) = doc.objects.get_mut(&layout_handle) {
                br_handle = layout.block_record;
                vp1_handle = layout.viewport;
                set_layout_props(layout, name, wide, high);
            }
            if let Some(EntityType::Viewport(vp)) = doc.get_entity_mut(vp1_handle) {
                (vp.center, vp.view_center) = (middle, middle);
                (vp.width, vp.height) = (wide * 1.05, high * 1.05);
                vp.view_height = high * 1.05;
            }
            br_handle
        }
    };
    let mut port = Viewport::new();
    port.id = 2;
    port.status = ViewportStatusFlags {
        locked: true,
        ..ViewportStatusFlags::default_on()
    };
    port.center = middle;
    (port.width, port.height) = (wide, high);
    port.view_center = look;
    port.view_height = tall;
    "Defpoints".clone_into(&mut port.common.layer);
    doc.add_entity_to_layout(EntityType::Viewport(Box::new(port)), name)
        .map_err(|err| err.to_string())?;
    Ok(owner)
}

fn dxf_comment(bytes: &mut Vec<u8>, source: &str) {
    for line in source.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        for part in line.split('\r') {
            bytes.extend_from_slice(b"999\r\n");
            bytes.extend_from_slice(part.as_bytes());
            bytes.extend_from_slice(b"\r\n");
        }
    }
}

fn build_set(sheets: &[Sheet]) -> Made<CadDocument> {
    let Some(first) = sheets.first() else {
        return Err("cannot export an empty sheet set".to_owned());
    };
    if sheets.len() == 1 {
        return super::build(first);
    }
    let mut doc = start(first)?;
    for sheet in sheets.iter().skip(1) {
        lines(&mut doc, &sheet.look)?;
        layers(&mut doc, sheet)?;
    }
    let mut writer = Writer {
        doc,
        grid: super::Grid::default(),
        blocks: 0,
        tables: 0,
        kept: Vec::new(),
        size: 1.0 / first.scale,
        look: first.look.clone(),
        held: group::Held::default(),
        steer: super::Steer::default(),
    };
    let mut used = Vec::new();
    let mut offset_x = 0.0_f64;
    let mut overall: Option<Box2> = None;
    let mut source: Option<String> = None;
    for (idx, sheet) in sheets.iter().enumerate() {
        let size = 1.0 / sheet.scale;
        let model_w = sheet.width * size;
        let model_h = sheet.height * size;
        let by = P2::new(offset_x * sheet.scale, 0.0);
        let shifted: Vec<Item> = sheet
            .items
            .iter()
            .map(|item| turned(item, 0.0, by))
            .collect();
        writer.size = size;
        writer.look = sheet.look.clone();
        writer.held = group::Held::default();
        writer.grid = super::Grid::default();
        let steps = dedup::plan(&shifted, size);
        let skip_parens = order::skip_redundant_parens(&shifted);
        let last = |item: &Item| matches!(item, Item::Dim(_) | Item::Hatch(_));
        for ((item, (skip, role)), drop_paren) in shifted.iter().zip(&steps).zip(&skip_parens) {
            if !last(item) && !skip && !drop_paren {
                match item {
                    Item::Stroke(stroke) => writer.stroke(stroke, None, *role)?,
                    _ => writer.item(item, None)?,
                }
            }
        }
        for item in shifted.iter().filter(|item| last(item)) {
            writer.item(item, None)?;
        }
        let parts = shifted_parts(&sheet.parts, by);
        group::groups(&mut writer.doc, &parts, &writer.held);
        let name = unique_name(&sheet.name, &mut used);
        let slot = if idx == 0 {
            LayoutSlot::First
        } else {
            LayoutSlot::Extra
        };
        let owner = attach_layout(&mut writer.doc, sheet, &name, offset_x, slot)?;
        writer.size = 1.0;
        let skip_frame = order::skip_redundant_parens(&sheet.frame);
        for (item, drop_paren) in sheet.frame.iter().zip(&skip_frame) {
            if !drop_paren {
                writer.item(item, Some(owner))?;
            }
        }
        let span = Box2 {
            low: P2::new(offset_x, 0.0),
            high: P2::new(offset_x + model_w, model_h),
        };
        overall = Some(overall.map_or(span, |acc| acc.joined(span)));
        if source.is_none() {
            source.clone_from(&sheet.source);
        }
        offset_x += model_w + 100.0_f64.max(model_w * 0.1);
    }
    if let Some(area) = overall {
        writer.doc.header.model_space_extents_min = corner(area.low.x, area.low.y);
        writer.doc.header.model_space_extents_max = corner(area.high.x, area.high.y);
        writer.doc.header.model_space_limits_max = Vector2::new(area.high.x, area.high.y);
        if let Some(port) = writer.doc.vports.get_mut("*Active") {
            port.view_center = Vector2::new(
                f64::midpoint(area.low.x, area.high.x),
                f64::midpoint(area.low.y, area.high.y),
            );
            port.view_height = (area.high.y - area.low.y) * 1.05;
            port.grid_on = false;
        }
    }
    writer.doc.header.paper_space_extents_min = Vector3::ZERO;
    writer.doc.header.paper_space_extents_max = corner(first.width, first.height);
    writer.doc.header.paper_space_limits_max = Vector2::new(first.width, first.height);
    order::apply_draw_order(&mut writer.doc);
    origin::keep(&mut writer.doc, source.as_deref());
    Ok(writer.doc)
}

pub fn dxf_set(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    if let [single] = sheets {
        return dxf(single);
    }
    let doc = build_set(sheets)?;
    let body = DxfWriter::new(&doc)
        .write_to_vec()
        .map_err(|err| err.to_string())?;
    let Some(source) = sheets.iter().find_map(|s| s.source.as_deref()) else {
        return Ok(body);
    };
    let mut out = Vec::with_capacity(source.len() + 16 + body.len());
    dxf_comment(&mut out, source);
    out.extend(body);
    Ok(out)
}

pub fn dwg_set(sheets: &[Sheet]) -> Result<Vec<u8>, String> {
    if let [single] = sheets {
        return dwg(single);
    }
    let mut doc = build_set(sheets)?;
    if let Some(source) = sheets.iter().find_map(|s| s.source.as_deref()) {
        source.clone_into(&mut doc.summary_info.keywords);
    }
    let mut out = Cursor::new(Vec::new());
    DwgWriter::write_to_writer(&mut out, &doc).map_err(|err| err.to_string())?;
    Ok(out.into_inner())
}
