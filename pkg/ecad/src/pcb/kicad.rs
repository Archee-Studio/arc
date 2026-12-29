use std::collections::BTreeMap;

use crate::pcb::error::PcbError;
use crate::pcb::geom2d::cmp_f64_total;
use crate::pcb::ir::{Board, PadShape};

fn escape_sexp(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn emit_kicad_pcb(board: &Board) -> Result<String, PcbError> {
    if board.outline.vertices.len() < 3 {
        return Err(PcbError::InvalidOutline {
            reason: "board outline requires at least 3 vertices",
        });
    }

    let mut out = String::new();
    out.push_str(&format!(
        "(kicad_pcb (version 20240108) (generator \"arc-pcb\") (generator_version \"{}\")\n",
        escape_sexp(&board.version)
    ));
    out.push_str(&format!(
        "  (general (thickness {:.4}))\n",
        board.stackup.total_thickness_mm()
    ));

    let mut layers = board.stackup.copper_layers.clone();
    layers.sort_by_key(|l| l.index);
    out.push_str("  (layers\n");
    for layer in &layers {
        out.push_str(&format!(
            "    ({} \"{}\" signal)\n",
            layer.index,
            escape_sexp(&layer.name)
        ));
    }
    out.push_str("    (44 \"Edge.Cuts\" user)\n  )\n");

    let mut net_names: Vec<&str> = board.nets.iter().map(|n| n.name.as_str()).collect();
    net_names.sort();
    net_names.dedup();
    let mut net_ids: BTreeMap<&str, usize> = BTreeMap::new();
    out.push_str("  (net 0 \"\")\n");
    for (idx, name) in net_names.iter().enumerate() {
        let id = idx.saturating_add(1);
        net_ids.insert(name, id);
        out.push_str(&format!("  (net {id} \"{}\")\n", escape_sexp(name)));
    }

    let len = board.outline.vertices.len();
    for i in 0..len {
        let next = (i.saturating_add(1)) % len;
        if let (Some(&a), Some(&b)) = (board.outline.vertices.get(i), board.outline.vertices.get(next)) {
            out.push_str(&format!(
                "  (gr_line (start {:.4} {:.4}) (end {:.4} {:.4}) (width 0.1000) (layer \"Edge.Cuts\"))\n",
                a.x_mm, a.y_mm, b.x_mm, b.y_mm
            ));
        }
    }

    let mut comps: Vec<_> = board.components.iter().collect();
    comps.sort_by(|a, b| a.reference.cmp(&b.reference));
    for comp in comps {
        out.push_str(&format!(
            "  (footprint \"{}\" (layer \"{}\") (at {:.4} {:.4} {:.2})\n",
            escape_sexp(&comp.footprint),
            escape_sexp(&comp.layer),
            comp.position.x_mm,
            comp.position.y_mm,
            comp.rotation_deg
        ));
        out.push_str(&format!(
            "    (property \"Reference\" \"{}\")\n",
            escape_sexp(&comp.reference)
        ));
        out.push_str(&format!(
            "    (property \"Value\" \"{}\")\n",
            escape_sexp(&comp.value)
        ));
        let mut pads: Vec<_> = comp.pads.iter().collect();
        pads.sort_by(|a, b| a.number.cmp(&b.number));
        for pad in pads {
            let (shape_str, w, h) = match pad.shape {
                PadShape::Circle { diameter_mm } => ("circle", diameter_mm, diameter_mm),
                PadShape::Rect { width_mm, height_mm } => ("rect", width_mm, height_mm),
                PadShape::RoundRect { width_mm, height_mm, .. } => ("roundrect", width_mm, height_mm),
            };
            let kind = if pad.drill_mm.is_some() {
                if pad.net.is_some() { "thru_hole" } else { "np_thru_hole" }
            } else {
                "smd"
            };
            let mut pad_layers: Vec<&str> = pad.layers.iter().map(String::as_str).collect();
            pad_layers.sort();
            let layers_joined = pad_layers
                .iter()
                .map(|l| format!("\"{}\"", escape_sexp(l)))
                .collect::<Vec<_>>()
                .join(" ");
            let net_clause = match pad.net.as_deref() {
                Some(name) => {
                    let id = net_ids.get(name).copied().unwrap_or(0);
                    format!(" (net {id} \"{}\")", escape_sexp(name))
                }
                None => String::new(),
            };
            let drill_clause = match pad.drill_mm {
                Some(d) => format!(" (drill {d:.4})"),
                None => String::new(),
            };
            out.push_str(&format!(
                "    (pad \"{}\" {kind} {shape_str} (at {:.4} {:.4}) (size {w:.4} {h:.4}){drill_clause} (layers {layers_joined}){net_clause})\n",
                escape_sexp(&pad.number),
                pad.position.x_mm,
                pad.position.y_mm
            ));
        }
        out.push_str("  )\n");
    }

    let mut traces: Vec<_> = board.traces.iter().collect();
    traces.sort_by(|a, b| {
        a.layer
            .cmp(&b.layer)
            .then_with(|| a.net.cmp(&b.net))
            .then_with(|| cmp_f64_total(a.start.x_mm, b.start.x_mm))
            .then_with(|| cmp_f64_total(a.start.y_mm, b.start.y_mm))
            .then_with(|| cmp_f64_total(a.end.x_mm, b.end.x_mm))
            .then_with(|| cmp_f64_total(a.end.y_mm, b.end.y_mm))
            .then_with(|| cmp_f64_total(a.width_mm, b.width_mm))
    });
    for t in traces {
        let id = net_ids.get(t.net.as_str()).copied().unwrap_or(0);
        out.push_str(&format!(
            "  (segment (start {:.4} {:.4}) (end {:.4} {:.4}) (width {:.4}) (layer \"{}\") (net {id}))\n",
            t.start.x_mm,
            t.start.y_mm,
            t.end.x_mm,
            t.end.y_mm,
            t.width_mm,
            escape_sexp(&t.layer)
        ));
    }

    let mut vias: Vec<_> = board.vias.iter().collect();
    vias.sort_by(|a, b| {
        a.net
            .cmp(&b.net)
            .then_with(|| cmp_f64_total(a.position.x_mm, b.position.x_mm))
            .then_with(|| cmp_f64_total(a.position.y_mm, b.position.y_mm))
            .then_with(|| cmp_f64_total(a.pad_diameter_mm, b.pad_diameter_mm))
            .then_with(|| cmp_f64_total(a.drill_mm, b.drill_mm))
            .then_with(|| a.start_layer.cmp(&b.start_layer))
            .then_with(|| a.end_layer.cmp(&b.end_layer))
    });
    for v in vias {
        let id = net_ids.get(v.net.as_str()).copied().unwrap_or(0);
        out.push_str(&format!(
            "  (via (at {:.4} {:.4}) (size {:.4}) (drill {:.4}) (layers \"{}\" \"{}\") (net {id}))\n",
            v.position.x_mm,
            v.position.y_mm,
            v.pad_diameter_mm,
            v.drill_mm,
            escape_sexp(&v.start_layer),
            escape_sexp(&v.end_layer)
        ));
    }

    out.push_str(")\n");
    Ok(out)
}
