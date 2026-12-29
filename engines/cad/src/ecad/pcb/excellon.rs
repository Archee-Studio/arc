use std::collections::BTreeMap;

use crate::ecad::pcb::error::PcbError;
use crate::ecad::pcb::geom2d::round_scaled_i64;
use crate::ecad::pcb::ir::Board;

const TOOL_SCALE: f64 = 10_000.0;
const HIT_SCALE: f64 = 1_000.0;

fn fmt_tool_diameter(scaled: i64) -> String {
    let mag = scaled.unsigned_abs();
    let whole = mag / 10_000;
    let frac = mag % 10_000;
    format!("{whole}.{frac:04}")
}

pub fn emit_excellon(board: &Board) -> Result<String, PcbError> {
    let mut drills: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();

    for via in &board.vias {
        if via.drill_mm <= 0.0 {
            return Err(PcbError::InvalidDrill {
                reason: format!("via on net '{}' has non-positive drill", via.net),
            });
        }
        let dia_key = round_scaled_i64(via.drill_mm, TOOL_SCALE)?;
        let x = round_scaled_i64(via.position.x_mm, HIT_SCALE)?;
        let y = round_scaled_i64(via.position.y_mm, HIT_SCALE)?;
        drills.entry(dia_key).or_default().push((x, y));
    }

    for comp in &board.components {
        for pad in &comp.pads {
            if let Some(drill_mm) = pad.drill_mm {
                if drill_mm <= 0.0 {
                    return Err(PcbError::InvalidDrill {
                        reason: format!(
                            "pad '{}' in '{}' has non-positive drill",
                            pad.number, comp.reference
                        ),
                    });
                }
                let dia_key = round_scaled_i64(drill_mm, TOOL_SCALE)?;
                let x = round_scaled_i64(pad.position.x_mm, HIT_SCALE)?;
                let y = round_scaled_i64(pad.position.y_mm, HIT_SCALE)?;
                drills.entry(dia_key).or_default().push((x, y));
            }
        }
    }

    let mut out = String::new();
    out.push_str("M48\nMETRIC,TZ\n");

    for (idx, (&dia_key, _hits)) in drills.iter().enumerate() {
        let tool_num = idx.saturating_add(1);
        out.push_str(&format!("T{tool_num:02}C{}\n", fmt_tool_diameter(dia_key)));
    }

    out.push_str("%\nG90\nG05\n");

    for (idx, hits) in drills.values_mut().enumerate() {
        hits.sort();
        let tool_num = idx.saturating_add(1);
        out.push_str(&format!("T{tool_num:02}\n"));
        for &(x, y) in hits.iter() {
            out.push_str(&format!("X{x}Y{y}\n"));
        }
    }

    out.push_str("M30\n");
    Ok(out)
}
