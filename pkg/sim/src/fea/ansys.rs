use std::fmt::Write;

use arc_geom::Vec3;

use super::error::CaeError;
use super::model::{
    CaeElement, CaeMesh, CaeNode, ElementKind, LiftReport, MaterialSpec, fmt_f64,
};

fn fmt_write_err(err: std::fmt::Error) -> CaeError {
    CaeError::Format { detail: err.to_string() }
}

fn ansys_kind_code(kind: ElementKind) -> u64 {
    match kind {
        ElementKind::Bar2 => 188,
        ElementKind::Tri3 => 181,
        ElementKind::Quad4 => 182,
        ElementKind::Tet4 => 185,
        ElementKind::Hex8 => 186,
    }
}

fn kind_from_ansys_code(code: u64, n_nodes: usize) -> Result<ElementKind, CaeError> {
    match code {
        188 => Ok(ElementKind::Bar2),
        181 => Ok(ElementKind::Tri3),
        182 => Ok(ElementKind::Quad4),
        185 => Ok(ElementKind::Tet4),
        186 => Ok(ElementKind::Hex8),
        _ => match n_nodes {
            2 => Ok(ElementKind::Bar2),
            3 => Ok(ElementKind::Tri3),
            8 => Ok(ElementKind::Hex8),
            _ => Err(CaeError::InvalidElementType { format: "ansys", code }),
        },
    }
}

fn parse_u64(tok: &str, line_no: usize) -> Result<u64, CaeError> {
    tok.parse::<u64>().map_err(|err| CaeError::InvalidFormat {
        line: line_no,
        detail: format!("invalid uint '{tok}': {err}"),
    })
}

fn parse_f64(tok: &str, line_no: usize) -> Result<f64, CaeError> {
    let v = tok.parse::<f64>().map_err(|err| CaeError::InvalidFormat {
        line: line_no,
        detail: format!("invalid float '{tok}': {err}"),
    })?;
    if !v.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "ansys float", value: v });
    }
    Ok(v)
}

pub fn emit_ansys_cdb(mesh: &CaeMesh) -> Result<String, CaeError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(CaeError::EmptyMesh);
    }
    let _node_map = mesh.node_index_map()?;
    let nodes = mesh.canonical_nodes();
    let elems = mesh.canonical_elements();

    let mut out = String::new();
    writeln!(&mut out, "/COM,arc-sim 0.1.0").map_err(fmt_write_err)?;
    writeln!(&mut out, "NBLOCK,6,SOLID").map_err(fmt_write_err)?;
    writeln!(&mut out, "(3i9,6e21.13)").map_err(fmt_write_err)?;
    for node in &nodes {
        let sx = fmt_f64(node.pos.x)?;
        let sy = fmt_f64(node.pos.y)?;
        let sz = fmt_f64(node.pos.z)?;
        writeln!(&mut out, "{} 0 0 {sx} {sy} {sz}", node.id).map_err(fmt_write_err)?;
    }
    writeln!(&mut out, "N,R5.3,LOC,       -1,").map_err(fmt_write_err)?;

    writeln!(&mut out, "EBLOCK,19,SOLID").map_err(fmt_write_err)?;
    writeln!(&mut out, "(19i9)").map_err(fmt_write_err)?;
    for elem in &elems {
        if elem.nodes.len() != elem.kind.node_count() {
            return Err(CaeError::ArityMismatch {
                element_id: elem.id,
                expected: elem.kind.node_count(),
                actual: elem.nodes.len(),
            });
        }
        write!(
            &mut out,
            "{} {} 1 1 0 0 0 0 {} 0 {}",
            elem.material_id,
            ansys_kind_code(elem.kind),
            elem.nodes.len(),
            elem.id
        )
        .map_err(fmt_write_err)?;
        for nid in &elem.nodes {
            write!(&mut out, " {nid}").map_err(fmt_write_err)?;
        }
        writeln!(&mut out).map_err(fmt_write_err)?;
    }
    writeln!(&mut out, "-1").map_err(fmt_write_err)?;

    for mat in mesh.material_groups.values() {
        let se = fmt_f64(mat.youngs_modulus)?;
        let snu = fmt_f64(mat.poissons_ratio)?;
        let srho = fmt_f64(mat.density)?;
        writeln!(&mut out, "MP,EX,{},{se}", mat.id).map_err(fmt_write_err)?;
        writeln!(&mut out, "MP,NUXY,{},{snu}", mat.id).map_err(fmt_write_err)?;
        writeln!(&mut out, "MP,DENS,{},{srho}", mat.id).map_err(fmt_write_err)?;
    }

    Ok(out)
}

#[derive(Clone, Copy)]
enum CdbMode {
    Top,
    Nblock,
    Eblock,
}

pub fn lift_ansys_cdb(text: &str) -> Result<(CaeMesh, LiftReport), CaeError> {
    if text.trim().is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let mut mesh = CaeMesh::new();
    let mut mode = CdbMode::Top;
    let mut seen_nblock = false;
    let mut seen_eblock = false;
    let mut skipped_sections = Vec::new();

    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("/COM") || line.starts_with('!') {
            continue;
        }
        match mode {
            CdbMode::Top => {
                if line.starts_with("NBLOCK") {
                    if seen_nblock {
                        return Err(CaeError::DuplicateSection { section: "NBLOCK" });
                    }
                    seen_nblock = true;
                    mode = CdbMode::Nblock;
                } else if line.starts_with("EBLOCK") {
                    if seen_eblock {
                        return Err(CaeError::DuplicateSection { section: "EBLOCK" });
                    }
                    seen_eblock = true;
                    mode = CdbMode::Eblock;
                } else if line.starts_with("MP,") {
                    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
                    let prop = parts.get(1).copied().unwrap_or("");
                    let mat_s = parts.get(2).copied().ok_or_else(|| CaeError::InvalidFormat {
                        line: line_no,
                        detail: "missing material id in MP".to_owned(),
                    })?;
                    let val_s = parts.get(3).copied().ok_or_else(|| CaeError::InvalidFormat {
                        line: line_no,
                        detail: "missing property value in MP".to_owned(),
                    })?;
                    let mat_id = parse_u64(mat_s, line_no)?;
                    let val = parse_f64(val_s, line_no)?;
                    let entry = mesh.material_groups.entry(mat_id).or_insert(MaterialSpec {
                        id: mat_id,
                        youngs_modulus: 0.0,
                        poissons_ratio: 0.0,
                        density: 0.0,
                    });
                    match prop {
                        "EX" => entry.youngs_modulus = val,
                        "NUXY" => entry.poissons_ratio = val,
                        "DENS" => entry.density = val,
                        other => skipped_sections.push(format!("MP,{other}")),
                    }
                } else {
                    skipped_sections.push(line.to_owned());
                }
            }
            CdbMode::Nblock => {
                if line.starts_with('(') {
                    continue;
                }
                if line.starts_with("N,R5.3") || line == "-1" {
                    mode = CdbMode::Top;
                    continue;
                }
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() < 6 {
                    return Err(CaeError::InvalidFormat {
                        line: line_no,
                        detail: "NBLOCK row requires 6 columns".to_owned(),
                    });
                }
                let id_s = cols.first().copied().ok_or_else(|| CaeError::InvalidFormat {
                    line: line_no,
                    detail: "missing node id".to_owned(),
                })?;
                let xs = cols.get(3).copied().ok_or_else(|| CaeError::InvalidFormat {
                    line: line_no,
                    detail: "missing x".to_owned(),
                })?;
                let ys = cols.get(4).copied().ok_or_else(|| CaeError::InvalidFormat {
                    line: line_no,
                    detail: "missing y".to_owned(),
                })?;
                let zs = cols.get(5).copied().ok_or_else(|| CaeError::InvalidFormat {
                    line: line_no,
                    detail: "missing z".to_owned(),
                })?;
                mesh.nodes.push(CaeNode {
                    id: parse_u64(id_s, line_no)?,
                    pos: Vec3::new(
                        parse_f64(xs, line_no)?,
                        parse_f64(ys, line_no)?,
                        parse_f64(zs, line_no)?,
                    ),
                });
            }
            CdbMode::Eblock => {
                if line.starts_with('(') {
                    continue;
                }
                if line == "-1" {
                    mode = CdbMode::Top;
                    continue;
                }
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() < 12 {
                    return Err(CaeError::InvalidFormat {
                        line: line_no,
                        detail: "EBLOCK row too short".to_owned(),
                    });
                }
                let mat_id = parse_u64(cols.first().copied().unwrap_or(""), line_no)?;
                let type_code = parse_u64(cols.get(1).copied().unwrap_or(""), line_no)?;
                let n_nodes_u64 = parse_u64(cols.get(8).copied().unwrap_or(""), line_no)?;
                let eid = parse_u64(cols.get(10).copied().unwrap_or(""), line_no)?;
                let n_nodes = usize::try_from(n_nodes_u64)
                    .map_err(|_err| CaeError::Overflow { field: "ansys element nodes" })?;
                let kind = kind_from_ansys_code(type_code, n_nodes)?;
                if cols.len() < 11 + n_nodes || n_nodes != kind.node_count() {
                    return Err(CaeError::ArityMismatch {
                        element_id: eid,
                        expected: kind.node_count(),
                        actual: cols.len().saturating_sub(11),
                    });
                }
                let mut node_ids = Vec::with_capacity(n_nodes);
                for k in 0..n_nodes {
                    let tok = cols.get(11 + k).copied().ok_or(CaeError::ArityMismatch {
                        element_id: eid,
                        expected: n_nodes,
                        actual: k,
                    })?;
                    node_ids.push(parse_u64(tok, line_no)?);
                }
                mesh.elements.push(CaeElement {
                    id: eid,
                    kind,
                    material_id: mat_id,
                    nodes: node_ids,
                });
            }
        }
    }

    if !seen_nblock {
        return Err(CaeError::MissingSection { section: "NBLOCK" });
    }
    if !seen_eblock {
        return Err(CaeError::MissingSection { section: "EBLOCK" });
    }
    let report = LiftReport {
        lifted_nodes: mesh.nodes.len(),
        lifted_elements: mesh.elements.len(),
        skipped_sections,
    };
    Ok((mesh, report))
}
