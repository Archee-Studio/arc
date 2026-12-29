use std::collections::BTreeMap;

use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::geom2d::round_scaled_i64;
use crate::ecad::pcb::ir::{Board, PadShape, Point2D};

const GERBER_SCALE: f64 = 1_000_000.0;
const OUTLINE_WIDTH_MM: f64 = 0.10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ApertureKey {
    Circle { d_nm: i64 },
    Rect { w_nm: i64, h_nm: i64 },
}

fn aperture_key_for_pad(shape: PadShape) -> Result<ApertureKey, PcbError> {
    match shape {
        PadShape::Circle { diameter_mm } => Ok(ApertureKey::Circle {
            d_nm: round_scaled_i64(diameter_mm, GERBER_SCALE)?,
        }),
        PadShape::Rect { width_mm, height_mm }
        | PadShape::RoundRect { width_mm, height_mm, .. } => Ok(ApertureKey::Rect {
            w_nm: round_scaled_i64(width_mm, GERBER_SCALE)?,
            h_nm: round_scaled_i64(height_mm, GERBER_SCALE)?,
        }),
    }
}

fn fmt_nm_mm(nm: i64) -> String {
    let sign = if nm < 0 { "-" } else { "" };
    let mag = nm.unsigned_abs();
    let whole = mag / 1_000_000;
    let frac = mag % 1_000_000;
    format!("{sign}{whole}.{frac:06}")
}

fn write_header(out: &mut String, apertures: &BTreeMap<ApertureKey, u32>) {
    out.push_str("%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\n");
    for (key, dcode) in apertures {
        match *key {
            ApertureKey::Circle { d_nm } => {
                out.push_str(&format!("%ADD{dcode}C,{}*%\n", fmt_nm_mm(d_nm)));
            }
            ApertureKey::Rect { w_nm, h_nm } => {
                out.push_str(&format!(
                    "%ADD{dcode}R,{}X{}*%\n",
                    fmt_nm_mm(w_nm),
                    fmt_nm_mm(h_nm)
                ));
            }
        }
    }
}

fn assign_dcode(map: &mut BTreeMap<ApertureKey, u32>, key: ApertureKey) {
    if !map.contains_key(&key) {
        let next = u32::try_from(map.len()).unwrap_or(0).saturating_add(10);
        map.insert(key, next);
    }
}

fn format_xy(pt: Point2D) -> Result<(i64, i64), PcbError> {
    Ok((
        round_scaled_i64(pt.x_mm, GERBER_SCALE)?,
        round_scaled_i64(pt.y_mm, GERBER_SCALE)?,
    ))
}

pub fn emit_copper_gerber(board: &Board, layer_name: &str) -> Result<String, PcbError> {
    if board.stackup.layer_by_name(layer_name).is_none() {
        return Err(PcbError::UnknownLayer {
            layer: layer_name.to_owned(),
        });
    }

    let mut keys: Vec<ApertureKey> = Vec::new();
    let mut trace_items: Vec<(ApertureKey, i64, i64, i64, i64)> = Vec::new();
    let mut flash_items: Vec<(ApertureKey, i64, i64)> = Vec::new();

    for trace in &board.traces {
        if trace.layer != layer_name {
            continue;
        }
        let key = ApertureKey::Circle {
            d_nm: round_scaled_i64(trace.width_mm, GERBER_SCALE)?,
        };
        let (x0, y0) = format_xy(trace.start)?;
        let (x1, y1) = format_xy(trace.end)?;
        keys.push(key);
        trace_items.push((key, x0, y0, x1, y1));
    }

    for via in &board.vias {
        if !board
            .stackup
            .layer_in_span(layer_name, &via.start_layer, &via.end_layer)
        {
            continue;
        }
        let key = ApertureKey::Circle {
            d_nm: round_scaled_i64(via.pad_diameter_mm, GERBER_SCALE)?,
        };
        let (x, y) = format_xy(via.position)?;
        keys.push(key);
        flash_items.push((key, x, y));
    }

    for comp in &board.components {
        for pad in &comp.pads {
            if !pad.layers.iter().any(|l| l == layer_name) {
                continue;
            }
            let key = aperture_key_for_pad(pad.shape)?;
            let (x, y) = format_xy(pad.position)?;
            keys.push(key);
            flash_items.push((key, x, y));
        }
    }

    keys.sort();
    keys.dedup();
    trace_items.sort();
    flash_items.sort();

    let mut apertures = BTreeMap::new();
    for key in keys {
        assign_dcode(&mut apertures, key);
    }

    let mut out = String::new();
    write_header(&mut out, &apertures);

    let mut active_dcode: Option<u32> = None;
    for (key, x0, y0, x1, y1) in trace_items {
        if let Some(&dcode) = apertures.get(&key) {
            if active_dcode != Some(dcode) {
                out.push_str(&format!("D{dcode}*\n"));
                active_dcode = Some(dcode);
            }
            out.push_str(&format!("X{x0}Y{y0}D02*\nX{x1}Y{y1}D01*\n"));
        }
    }

    for (key, x, y) in flash_items {
        if let Some(&dcode) = apertures.get(&key) {
            if active_dcode != Some(dcode) {
                out.push_str(&format!("D{dcode}*\n"));
                active_dcode = Some(dcode);
            }
            out.push_str(&format!("X{x}Y{y}D03*\n"));
        }
    }

    out.push_str("M02*\n");
    Ok(out)
}

pub fn emit_outline_gerber(board: &Board) -> Result<String, PcbError> {
    if board.outline.vertices.len() < 3 {
        return Err(PcbError::InvalidOutline {
            reason: "board outline requires at least 3 vertices",
        });
    }
    let key = ApertureKey::Circle {
        d_nm: round_scaled_i64(OUTLINE_WIDTH_MM, GERBER_SCALE)?,
    };
    let mut apertures = BTreeMap::new();
    assign_dcode(&mut apertures, key);

    let mut out = String::new();
    write_header(&mut out, &apertures);
    out.push_str("D10*\n");

    if let Some(&first) = board.outline.vertices.first() {
        let (fx, fy) = format_xy(first)?;
        out.push_str(&format!("X{fx}Y{fy}D02*\n"));
        for &vertex in board.outline.vertices.iter().skip(1) {
            let (vx, vy) = format_xy(vertex)?;
            out.push_str(&format!("X{vx}Y{vy}D01*\n"));
        }
        out.push_str(&format!("X{fx}Y{fy}D01*\n"));
    }

    out.push_str("M02*\n");
    Ok(out)
}
