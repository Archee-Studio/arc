use std::collections::BTreeSet;

use arc_provenance::parse_norm_ref;

use crate::error::EcadError;
use crate::ipc2581::Ipc2581Summary;

fn xml_unescape(input: &str) -> String {
    input
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn extract_attr(line: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let mut offset = 0usize;
    while let Some(rel) = line.get(offset..)?.find(&needle) {
        let match_pos = offset.checked_add(rel)?;
        let boundary_ok = match match_pos.checked_sub(1) {
            None => true,
            Some(prev_idx) => line
                .as_bytes()
                .get(prev_idx)
                .is_some_and(u8::is_ascii_whitespace),
        };
        if boundary_ok {
            let start = match_pos.checked_add(needle.len())?;
            let rest = line.get(start..)?;
            let end = rest.find('"')?;
            let raw = rest.get(..end)?;
            return Some(xml_unescape(raw));
        }
        offset = match_pos.checked_add(1)?;
    }
    None
}

fn require_attr(line: &str, attr: &str, tag: &str) -> Result<String, EcadError> {
    extract_attr(line, attr).ok_or_else(|| EcadError::Ipc2581Validation {
        reason: format!("missing attribute '{attr}' on <{tag}>"),
    })
}

fn extract_ecad_slice(xml: &str) -> Result<&str, EcadError> {
    let start = xml.find("  <Ecad ").ok_or_else(|| EcadError::Ipc2581Validation {
        reason: "missing <Ecad> section".to_owned(),
    })?;
    let end_tag = "  </Ecad>\n";
    let end_pos = xml.find(end_tag).ok_or_else(|| EcadError::Ipc2581Validation {
        reason: "missing </Ecad> closing tag".to_owned(),
    })?;
    let end = end_pos
        .checked_add(end_tag.len())
        .ok_or_else(|| EcadError::Ipc2581Validation {
            reason: "ecad slice boundary overflow".to_owned(),
        })?;
    xml.get(start..end).ok_or_else(|| EcadError::Ipc2581Validation {
        reason: "invalid <Ecad> slice boundaries".to_owned(),
    })
}

pub fn looks_ipc2581(xml: &str) -> Result<Ipc2581Summary, EcadError> {
    if !xml.starts_with("<?xml ") {
        return Err(EcadError::Ipc2581Validation {
            reason: "missing XML declaration header".to_owned(),
        });
    }
    if !xml.contains("</IPC-2581>") {
        return Err(EcadError::Ipc2581Validation {
            reason: "missing </IPC-2581> closing tag".to_owned(),
        });
    }
    let mut revision = String::new();
    let mut units = String::new();
    let mut step_name = String::new();
    let mut norm_ref = String::new();
    let mut digest_hex = String::new();
    let mut content_open = false;
    let mut content_closed = false;
    let mut cad_data_open = false;
    let mut cad_data_closed = false;
    let mut bom_open = false;
    let mut bom_closed = false;
    let mut layer_names: Vec<String> = Vec::new();
    let mut layer_set: BTreeSet<String> = BTreeSet::new();
    let mut content_layer_refs: Vec<String> = Vec::new();
    let mut bom_layers_referenced: BTreeSet<String> = BTreeSet::new();
    let mut ref_des_set: BTreeSet<String> = BTreeSet::new();
    let mut bom_count = 0usize;
    let mut total_part_qty = 0u64;
    for raw_line in xml.lines() {
        let line = raw_line.trim();
        if line.starts_with("<IPC-2581 ") {
            revision = require_attr(line, "revision", "IPC-2581")?;
        } else if line.starts_with("<Content ") {
            content_open = true;
        } else if line == "</Content>" {
            content_closed = true;
        } else if line.starts_with("<Provenance ") {
            norm_ref = require_attr(line, "standard", "Provenance")?;
            digest_hex = require_attr(line, "digest", "Provenance")?;
        } else if line.starts_with("<LayerRef ") {
            content_layer_refs.push(require_attr(line, "name", "LayerRef")?);
        } else if line.starts_with("<CadHeader ") {
            units = require_attr(line, "units", "CadHeader")?;
        } else if line == "<CadData>" {
            cad_data_open = true;
        } else if line == "</CadData>" {
            cad_data_closed = true;
        } else if line.starts_with("<Layer ") {
            let name = require_attr(line, "name", "Layer")?;
            let _fn = require_attr(line, "layerFunction", "Layer")?;
            let _side = require_attr(line, "side", "Layer")?;
            let _pol = require_attr(line, "polarity", "Layer")?;
            if name.trim().is_empty() || !layer_set.insert(name.clone()) {
                return Err(EcadError::Ipc2581Validation {
                    reason: format!("invalid or duplicate <Layer name=\"{name}\">"),
                });
            }
            layer_names.push(name);
        } else if line.starts_with("<Step ") {
            step_name = require_attr(line, "name", "Step")?;
        } else if line.starts_with("<Bom ") {
            bom_open = true;
        } else if line == "</Bom>" {
            bom_closed = true;
        } else if line.starts_with("<BomItem ") {
            let qty_str = require_attr(line, "quantity", "BomItem")?;
            let qty = qty_str.parse::<u64>().map_err(|err| EcadError::Ipc2581Validation {
                reason: format!("invalid BomItem quantity '{qty_str}': {err}"),
            })?;
            if qty == 0 {
                return Err(EcadError::Ipc2581Validation {
                    reason: "BomItem quantity must be > 0".to_owned(),
                });
            }
            let layer_ref = require_attr(line, "layerRef", "BomItem")?;
            let _inserted = bom_layers_referenced.insert(layer_ref);
            bom_count = bom_count.saturating_add(1);
            total_part_qty = total_part_qty.saturating_add(qty);
        } else if line.starts_with("<RefDes ") {
            let name = require_attr(line, "name", "RefDes")?;
            let layer_ref = require_attr(line, "layerRef", "RefDes")?;
            if name.trim().is_empty() || !ref_des_set.insert(name.clone()) {
                return Err(EcadError::Ipc2581Validation {
                    reason: format!("invalid or duplicate <RefDes name=\"{name}\">"),
                });
            }
            let _inserted = bom_layers_referenced.insert(layer_ref);
        }
    }
    if revision != "C" {
        return Err(EcadError::Ipc2581Validation {
            reason: format!("expected IPC-2581 revision \"C\", got \"{revision}\""),
        });
    }
    if !content_open || !content_closed || !cad_data_open || !cad_data_closed || !bom_open || !bom_closed {
        return Err(EcadError::Ipc2581Validation {
            reason: "missing required opening/closing IPC-2581 section tags".to_owned(),
        });
    }
    if units != "MILLIMETER" {
        return Err(EcadError::Ipc2581Validation {
            reason: format!("expected CadHeader units \"MILLIMETER\", got \"{units}\""),
        });
    }
    if step_name.trim().is_empty() {
        return Err(EcadError::Ipc2581Validation {
            reason: "missing <Step name=\"...\">".to_owned(),
        });
    }
    let parsed_norm = parse_norm_ref(&norm_ref)?;
    let _canonical = parsed_norm.canonical_id();
    if layer_names.is_empty() {
        return Err(EcadError::Ipc2581Validation {
            reason: "IPC-2581 container declares zero layers".to_owned(),
        });
    }
    for lref in &content_layer_refs {
        if !layer_set.contains(lref) {
            return Err(EcadError::Ipc2581Validation {
                reason: format!("<LayerRef name=\"{lref}\"> does not match any declared <Layer>"),
            });
        }
    }
    for lref in &bom_layers_referenced {
        if !layer_set.contains(lref) {
            return Err(EcadError::Ipc2581Validation {
                reason: format!("BOM references unknown layer \"{lref}\""),
            });
        }
    }
    if bom_count > 0 && ref_des_set.len() != bom_count {
        return Err(EcadError::Ipc2581Validation {
            reason: format!(
                "BOM consistency mismatch: {bom_count} BomItem entries vs {} RefDes entries",
                ref_des_set.len()
            ),
        });
    }
    let ecad_slice = extract_ecad_slice(xml)?;
    let computed_digest = blake3::hash(ecad_slice.as_bytes()).to_hex().to_string();
    if digest_hex != computed_digest {
        return Err(EcadError::Ipc2581Validation {
            reason: format!("digest mismatch: expected {computed_digest}, found {digest_hex}"),
        });
    }
    Ok(Ipc2581Summary {
        revision,
        units,
        step_name,
        norm_ref,
        source_digest_hex: digest_hex,
        layer_count: layer_names.len(),
        layer_names,
        bom_count,
        bom_layers_referenced: bom_layers_referenced.into_iter().collect(),
        total_part_qty,
    })
}
