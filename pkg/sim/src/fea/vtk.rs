use std::collections::BTreeMap;
use std::fmt::Write;

use arc_kernel::geom::Vec3;

use super::error::{CaeError, fmt_write_err};
use super::model::{CaeElement, CaeMesh, CaeNode, ElementKind, LiftReport, fmt_f64};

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
        return Err(CaeError::NonFiniteValue { field: "vtk float", value: v });
    }
    Ok(v)
}

pub fn emit_vtk_legacy(mesh: &CaeMesh, title: &str) -> Result<String, CaeError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(CaeError::EmptyMesh);
    }
    let node_map = mesh.node_index_map()?;
    let nodes = mesh.canonical_nodes();
    let elems = mesh.canonical_elements();

    let mut id_to_zero: BTreeMap<u64, usize> = BTreeMap::new();
    for (zi, node) in nodes.iter().enumerate() {
        let _prev = id_to_zero.insert(node.id, zi);
    }

    let mut total_cell_ints = 0_usize;
    for elem in &elems {
        if elem.nodes.len() != elem.kind.node_count() {
            return Err(CaeError::ArityMismatch {
                element_id: elem.id,
                expected: elem.kind.node_count(),
                actual: elem.nodes.len(),
            });
        }
        total_cell_ints = total_cell_ints
            .checked_add(1 + elem.nodes.len())
            .ok_or(CaeError::Overflow { field: "vtk cells size" })?;
    }

    let clean_title = title.replace(['\r', '\n'], " ");
    let mut out = String::new();
    writeln!(&mut out, "# vtk DataFile Version 3.0").map_err(fmt_write_err)?;
    writeln!(&mut out, "{clean_title}").map_err(fmt_write_err)?;
    writeln!(&mut out, "ASCII").map_err(fmt_write_err)?;
    writeln!(&mut out, "DATASET UNSTRUCTURED_GRID").map_err(fmt_write_err)?;
    writeln!(&mut out, "POINTS {} double", nodes.len()).map_err(fmt_write_err)?;
    for node in &nodes {
        let sx = fmt_f64(node.pos.x)?;
        let sy = fmt_f64(node.pos.y)?;
        let sz = fmt_f64(node.pos.z)?;
        writeln!(&mut out, "{sx} {sy} {sz}").map_err(fmt_write_err)?;
    }

    writeln!(&mut out, "CELLS {} {total_cell_ints}", elems.len()).map_err(fmt_write_err)?;
    for elem in &elems {
        write!(&mut out, "{}", elem.nodes.len()).map_err(fmt_write_err)?;
        for nid in &elem.nodes {
            let zi = id_to_zero.get(nid).copied().ok_or(CaeError::UnknownNodeRef {
                element_id: elem.id,
                node_id: *nid,
            })?;
            write!(&mut out, " {zi}").map_err(fmt_write_err)?;
        }
        writeln!(&mut out).map_err(fmt_write_err)?;
    }

    writeln!(&mut out, "CELL_TYPES {}", elems.len()).map_err(fmt_write_err)?;
    for elem in &elems {
        writeln!(&mut out, "{}", elem.kind.vtk_code()).map_err(fmt_write_err)?;
    }

    if !mesh.node_scalars.is_empty() {
        writeln!(&mut out, "POINT_DATA {}", nodes.len()).map_err(fmt_write_err)?;
        for (name, values) in &mesh.node_scalars {
            if values.len() != mesh.nodes.len() {
                return Err(CaeError::ScalarLengthMismatch {
                    name: name.clone(),
                    expected: mesh.nodes.len(),
                    actual: values.len(),
                });
            }
            writeln!(&mut out, "SCALARS {name} double 1").map_err(fmt_write_err)?;
            writeln!(&mut out, "LOOKUP_TABLE default").map_err(fmt_write_err)?;
            for node in &nodes {
                let idx = node_map.get(&node.id).copied().ok_or(CaeError::UnknownNodeRef {
                    element_id: 0,
                    node_id: node.id,
                })?;
                let val = values.get(idx).copied().ok_or_else(|| {
                    CaeError::ScalarLengthMismatch {
                        name: name.clone(),
                        expected: mesh.nodes.len(),
                        actual: values.len(),
                    }
                })?;
                let sv = fmt_f64(val)?;
                writeln!(&mut out, "{sv}").map_err(fmt_write_err)?;
            }
        }
    }

    Ok(out)
}

pub fn lift_vtk_legacy(text: &str) -> Result<(CaeMesh, LiftReport), CaeError> {
    if text.trim().is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 4 {
        return Err(CaeError::MissingSection { section: "VTK header" });
    }
    let first = lines.first().copied().unwrap_or("").trim();
    if !first.starts_with("# vtk DataFile Version 3.") {
        return Err(CaeError::InvalidFormat {
            line: 1,
            detail: format!("unexpected vtk header '{first}'"),
        });
    }
    let encoding = lines.get(2).copied().unwrap_or("").trim();
    if encoding != "ASCII" {
        return Err(CaeError::InvalidFormat {
            line: 3,
            detail: format!("expected ASCII encoding, got '{encoding}'"),
        });
    }
    let dataset = lines.get(3).copied().unwrap_or("").trim();
    if dataset != "DATASET UNSTRUCTURED_GRID" {
        return Err(CaeError::InvalidFormat {
            line: 4,
            detail: format!("expected UNSTRUCTURED_GRID, got '{dataset}'"),
        });
    }

    let mut mesh = CaeMesh::new();
    let mut raw_cells: Vec<Vec<u64>> = Vec::new();
    let mut cell_types: Vec<u64> = Vec::new();
    let mut skipped_sections = Vec::new();
    let mut idx = 4_usize;
    let mut seen_points = false;
    let mut seen_cells = false;
    let mut seen_types = false;

    while let Some(&raw) = lines.get(idx) {
        let line_no = idx + 1;
        idx += 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        let kw = parts.first().copied().unwrap_or("");
        match kw {
            "POINTS" => {
                let n = usize::try_from(parse_u64(
                    parts.get(1).copied().unwrap_or(""),
                    line_no,
                )?)
                .map_err(|_err| CaeError::Overflow { field: "vtk points" })?;
                for pi in 0..n {
                    let prow = lines
                        .get(idx)
                        .copied()
                        .ok_or(CaeError::MissingSection { section: "POINTS row" })?;
                    let pno = idx + 1;
                    idx += 1;
                    let xyz: Vec<&str> = prow.split_whitespace().collect();
                    if xyz.len() < 3 {
                        return Err(CaeError::InvalidFormat {
                            line: pno,
                            detail: "POINTS row needs 3 coords".to_owned(),
                        });
                    }
                    let id = u64::try_from(pi)
                        .map_err(|_err| CaeError::Overflow { field: "vtk node id" })?
                        .checked_add(1)
                        .ok_or(CaeError::Overflow { field: "vtk node id" })?;
                    mesh.nodes.push(CaeNode {
                        id,
                        pos: Vec3::new(
                            parse_f64(xyz.first().copied().unwrap_or(""), pno)?,
                            parse_f64(xyz.get(1).copied().unwrap_or(""), pno)?,
                            parse_f64(xyz.get(2).copied().unwrap_or(""), pno)?,
                        ),
                    });
                }
                seen_points = true;
            }
            "CELLS" => {
                let n_cells = usize::try_from(parse_u64(
                    parts.get(1).copied().unwrap_or(""),
                    line_no,
                )?)
                .map_err(|_err| CaeError::Overflow { field: "vtk cells" })?;
                for _ in 0..n_cells {
                    let crow = lines
                        .get(idx)
                        .copied()
                        .ok_or(CaeError::MissingSection { section: "CELLS row" })?;
                    let cno = idx + 1;
                    idx += 1;
                    let toks: Vec<&str> = crow.split_whitespace().collect();
                    let k = usize::try_from(parse_u64(
                        toks.first().copied().unwrap_or(""),
                        cno,
                    )?)
                    .map_err(|_err| CaeError::Overflow { field: "vtk cell arity" })?;
                    if toks.len() != k + 1 {
                        return Err(CaeError::ArityMismatch {
                            element_id: 0,
                            expected: k,
                            actual: toks.len().saturating_sub(1),
                        });
                    }
                    let mut nids = Vec::with_capacity(k);
                    for j in 0..k {
                        let zero_based =
                            parse_u64(toks.get(j + 1).copied().unwrap_or(""), cno)?;
                        let one_based = zero_based
                            .checked_add(1)
                            .ok_or(CaeError::Overflow { field: "vtk node id" })?;
                        nids.push(one_based);
                    }
                    raw_cells.push(nids);
                }
                seen_cells = true;
            }
            "CELL_TYPES" => {
                let n_types = usize::try_from(parse_u64(
                    parts.get(1).copied().unwrap_or(""),
                    line_no,
                )?)
                .map_err(|_err| CaeError::Overflow { field: "vtk cell types" })?;
                for _ in 0..n_types {
                    let trow = lines
                        .get(idx)
                        .copied()
                        .ok_or(CaeError::MissingSection { section: "CELL_TYPES row" })?;
                    let tno = idx + 1;
                    idx += 1;
                    cell_types.push(parse_u64(trow.trim(), tno)?);
                }
                seen_types = true;
            }
            "POINT_DATA" => {
                let _count = parse_u64(parts.get(1).copied().unwrap_or(""), line_no)?;
            }
            "SCALARS" => {
                let name = parts.get(1).copied().ok_or_else(|| CaeError::InvalidFormat {
                    line: line_no,
                    detail: "missing scalar field name".to_owned(),
                })?;
                if let Some(&maybe_lut) = lines.get(idx)
                    && maybe_lut.trim().starts_with("LOOKUP_TABLE")
                {
                    idx += 1;
                }
                let mut vals = Vec::with_capacity(mesh.nodes.len());
                for _ in 0..mesh.nodes.len() {
                    let vrow = lines
                        .get(idx)
                        .copied()
                        .ok_or(CaeError::MissingSection { section: "SCALARS value" })?;
                    let vno = idx + 1;
                    idx += 1;
                    vals.push(parse_f64(vrow.trim(), vno)?);
                }
                let _prev = mesh.node_scalars.insert(name.to_owned(), vals);
            }
            other => {
                skipped_sections.push(other.to_owned());
            }
        }
    }

    if !seen_points {
        return Err(CaeError::MissingSection { section: "POINTS" });
    }
    if !seen_cells {
        return Err(CaeError::MissingSection { section: "CELLS" });
    }
    if !seen_types {
        return Err(CaeError::MissingSection { section: "CELL_TYPES" });
    }
    if raw_cells.len() != cell_types.len() {
        return Err(CaeError::InvalidFormat {
            line: 0,
            detail: format!(
                "CELLS count {} does not match CELL_TYPES count {}",
                raw_cells.len(),
                cell_types.len()
            ),
        });
    }

    for (ci, (nodes, &code)) in raw_cells.into_iter().zip(cell_types.iter()).enumerate() {
        let kind = ElementKind::from_vtk_code(code)?;
        let eid = u64::try_from(ci)
            .map_err(|_err| CaeError::Overflow { field: "vtk elem id" })?
            .checked_add(1)
            .ok_or(CaeError::Overflow { field: "vtk elem id" })?;
        if nodes.len() != kind.node_count() {
            return Err(CaeError::ArityMismatch {
                element_id: eid,
                expected: kind.node_count(),
                actual: nodes.len(),
            });
        }
        mesh.elements.push(CaeElement { id: eid, kind, material_id: 1, nodes });
    }

    let report = LiftReport {
        lifted_nodes: mesh.nodes.len(),
        lifted_elements: mesh.elements.len(),
        skipped_sections,
    };
    Ok((mesh, report))
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn emit_vtk_vtu(
    mesh: &CaeMesh,
    node_vectors: &BTreeMap<String, Vec<[f64; 3]>>,
) -> Result<String, CaeError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(CaeError::EmptyMesh);
    }
    let node_map = mesh.node_index_map()?;
    let nodes = mesh.canonical_nodes();
    let elems = mesh.canonical_elements();

    let mut id_to_zero: BTreeMap<u64, usize> = BTreeMap::new();
    for (zi, node) in nodes.iter().enumerate() {
        let _prev = id_to_zero.insert(node.id, zi);
    }

    let mut out = String::new();
    writeln!(&mut out, "<?xml version=\"1.0\"?>").map_err(fmt_write_err)?;
    writeln!(
        &mut out,
        "<VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\">"
    )
    .map_err(fmt_write_err)?;
    writeln!(&mut out, "  <UnstructuredGrid>").map_err(fmt_write_err)?;
    writeln!(
        &mut out,
        "    <Piece NumberOfPoints=\"{}\" NumberOfCells=\"{}\">",
        nodes.len(),
        elems.len()
    )
    .map_err(fmt_write_err)?;

    writeln!(&mut out, "      <Points>").map_err(fmt_write_err)?;
    writeln!(
        &mut out,
        "        <DataArray type=\"Float64\" NumberOfComponents=\"3\" format=\"ascii\">"
    )
    .map_err(fmt_write_err)?;
    for node in &nodes {
        let sx = fmt_f64(node.pos.x)?;
        let sy = fmt_f64(node.pos.y)?;
        let sz = fmt_f64(node.pos.z)?;
        writeln!(&mut out, "          {sx} {sy} {sz}").map_err(fmt_write_err)?;
    }
    writeln!(&mut out, "        </DataArray>").map_err(fmt_write_err)?;
    writeln!(&mut out, "      </Points>").map_err(fmt_write_err)?;

    writeln!(&mut out, "      <Cells>").map_err(fmt_write_err)?;
    writeln!(
        &mut out,
        "        <DataArray type=\"Int64\" Name=\"connectivity\" format=\"ascii\">"
    )
    .map_err(fmt_write_err)?;
    let mut offsets = Vec::with_capacity(elems.len());
    let mut running = 0_usize;
    for elem in &elems {
        if elem.nodes.len() != elem.kind.node_count() {
            return Err(CaeError::ArityMismatch {
                element_id: elem.id,
                expected: elem.kind.node_count(),
                actual: elem.nodes.len(),
            });
        }
        write!(&mut out, "         ").map_err(fmt_write_err)?;
        for nid in &elem.nodes {
            let zi = id_to_zero.get(nid).copied().ok_or(CaeError::UnknownNodeRef {
                element_id: elem.id,
                node_id: *nid,
            })?;
            write!(&mut out, " {zi}").map_err(fmt_write_err)?;
        }
        writeln!(&mut out).map_err(fmt_write_err)?;
        running = running
            .checked_add(elem.nodes.len())
            .ok_or(CaeError::Overflow { field: "vtu cell offset" })?;
        offsets.push(running);
    }
    writeln!(&mut out, "        </DataArray>").map_err(fmt_write_err)?;

    writeln!(
        &mut out,
        "        <DataArray type=\"Int64\" Name=\"offsets\" format=\"ascii\">"
    )
    .map_err(fmt_write_err)?;
    write!(&mut out, "         ").map_err(fmt_write_err)?;
    for off in &offsets {
        write!(&mut out, " {off}").map_err(fmt_write_err)?;
    }
    writeln!(&mut out).map_err(fmt_write_err)?;
    writeln!(&mut out, "        </DataArray>").map_err(fmt_write_err)?;

    writeln!(
        &mut out,
        "        <DataArray type=\"UInt8\" Name=\"types\" format=\"ascii\">"
    )
    .map_err(fmt_write_err)?;
    write!(&mut out, "         ").map_err(fmt_write_err)?;
    for elem in &elems {
        write!(&mut out, " {}", elem.kind.vtk_code()).map_err(fmt_write_err)?;
    }
    writeln!(&mut out).map_err(fmt_write_err)?;
    writeln!(&mut out, "        </DataArray>").map_err(fmt_write_err)?;
    writeln!(&mut out, "      </Cells>").map_err(fmt_write_err)?;

    if !mesh.node_scalars.is_empty() || !node_vectors.is_empty() {
        writeln!(&mut out, "      <PointData>").map_err(fmt_write_err)?;
        for (name, values) in &mesh.node_scalars {
            if values.len() != mesh.nodes.len() {
                return Err(CaeError::ScalarLengthMismatch {
                    name: name.clone(),
                    expected: mesh.nodes.len(),
                    actual: values.len(),
                });
            }
            let esc = xml_escape(name);
            writeln!(
                &mut out,
                "        <DataArray type=\"Float64\" Name=\"{esc}\" NumberOfComponents=\"1\" format=\"ascii\">"
            )
            .map_err(fmt_write_err)?;
            for node in &nodes {
                let idx = node_map.get(&node.id).copied().ok_or(CaeError::UnknownNodeRef {
                    element_id: 0,
                    node_id: node.id,
                })?;
                let val = values.get(idx).copied().ok_or_else(|| CaeError::ScalarLengthMismatch {
                    name: name.clone(),
                    expected: mesh.nodes.len(),
                    actual: values.len(),
                })?;
                writeln!(&mut out, "          {}", fmt_f64(val)?).map_err(fmt_write_err)?;
            }
            writeln!(&mut out, "        </DataArray>").map_err(fmt_write_err)?;
        }
        for (name, vecs) in node_vectors {
            if vecs.len() != mesh.nodes.len() {
                return Err(CaeError::ScalarLengthMismatch {
                    name: name.clone(),
                    expected: mesh.nodes.len(),
                    actual: vecs.len(),
                });
            }
            let esc = xml_escape(name);
            writeln!(
                &mut out,
                "        <DataArray type=\"Float64\" Name=\"{esc}\" NumberOfComponents=\"3\" format=\"ascii\">"
            )
            .map_err(fmt_write_err)?;
            for node in &nodes {
                let idx = node_map.get(&node.id).copied().ok_or(CaeError::UnknownNodeRef {
                    element_id: 0,
                    node_id: node.id,
                })?;
                let v = vecs.get(idx).copied().ok_or_else(|| CaeError::ScalarLengthMismatch {
                    name: name.clone(),
                    expected: mesh.nodes.len(),
                    actual: vecs.len(),
                })?;
                writeln!(
                    &mut out,
                    "          {} {} {}",
                    fmt_f64(v[0])?,
                    fmt_f64(v[1])?,
                    fmt_f64(v[2])?
                )
                .map_err(fmt_write_err)?;
            }
            writeln!(&mut out, "        </DataArray>").map_err(fmt_write_err)?;
        }
        writeln!(&mut out, "      </PointData>").map_err(fmt_write_err)?;
    }

    writeln!(&mut out, "    </Piece>").map_err(fmt_write_err)?;
    writeln!(&mut out, "  </UnstructuredGrid>").map_err(fmt_write_err)?;
    writeln!(&mut out, "</VTKFile>").map_err(fmt_write_err)?;
    Ok(out)
}
