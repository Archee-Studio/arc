use arc_kernel::geom::Vec3;

use super::error::CaeError;
use super::model::{CaeElement, CaeMesh, CaeNode, ElementKind, LiftReport};

fn inv_fmt(line: usize, detail: String) -> CaeError {
    CaeError::InvalidFormat { line, detail }
}

fn parse_u64_field(tok: &str, line_no: usize) -> Result<u64, CaeError> {
    tok.parse::<u64>()
        .map_err(|err| inv_fmt(line_no, format!("invalid unsigned int '{tok}': {err}")))
}

fn parse_f64_field(tok: &str, line_no: usize) -> Result<f64, CaeError> {
    let v = tok
        .parse::<f64>()
        .map_err(|err| inv_fmt(line_no, format!("invalid float '{tok}': {err}")))?;
    if !v.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "gmsh float", value: v });
    }
    Ok(v)
}

fn to_usize(v: u64, field: &'static str) -> Result<usize, CaeError> {
    usize::try_from(v).map_err(|_err| CaeError::Overflow { field })
}

fn parse_four_u64(line: &str, line_no: usize) -> Result<(u64, u64, u64, u64), CaeError> {
    let mut parts = line.split_whitespace();
    let mut next_u = || -> Result<u64, CaeError> {
        let tok = parts.next().ok_or_else(|| inv_fmt(line_no, "expected 4 integers".to_owned()))?;
        parse_u64_field(tok, line_no)
    };
    Ok((next_u()?, next_u()?, next_u()?, next_u()?))
}

fn next_non_empty<'a>(lines: &'a [&'a str], cursor: &mut usize) -> Option<(usize, &'a str)> {
    while let Some(&raw) = lines.get(*cursor) {
        let line_no = *cursor + 1;
        *cursor += 1;
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some((line_no, trimmed));
        }
    }
    None
}

fn expect_end(lines: &[&str], cursor: &mut usize, marker: &'static str) -> Result<(), CaeError> {
    let (end_no, end_line) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: marker })?;
    if end_line != marker {
        return Err(inv_fmt(end_no, format!("expected '{marker}', got '{end_line}'")));
    }
    Ok(())
}

fn parse_format_section(lines: &[&str], cursor: &mut usize) -> Result<(), CaeError> {
    let (line_no, spec) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: "$MeshFormat body" })?;
    let mut parts = spec.split_whitespace();
    if parts.next() != Some("4.1") || parts.next() != Some("0") || parts.next() != Some("8") {
        return Err(inv_fmt(line_no, format!("unsupported mesh format '{spec}', expected '4.1 0 8'")));
    }
    expect_end(lines, cursor, "$EndMeshFormat")
}

fn parse_nodes_section(lines: &[&str], cursor: &mut usize) -> Result<Vec<CaeNode>, CaeError> {
    let (hdr_no, hdr) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: "$Nodes header" })?;
    let (num_blocks, declared_nodes, _, _) = parse_four_u64(hdr, hdr_no)?;
    let mut nodes = Vec::with_capacity(to_usize(declared_nodes, "gmsh node count")?);
    let mut counted = 0_u64;

    for _ in 0..num_blocks {
        let (bno, bline) = next_non_empty(lines, cursor)
            .ok_or(CaeError::MissingSection { section: "$Nodes block header" })?;
        let (_, _, parametric, n_in_block) = parse_four_u64(bline, bno)?;
        if parametric != 0 {
            return Err(inv_fmt(bno, "parametric Gmsh nodes are not supported".to_owned()));
        }
        let remaining = declared_nodes.checked_sub(counted).ok_or(CaeError::Overflow {
            field: "gmsh node count",
        })?;
        if n_in_block > remaining {
            return Err(inv_fmt(bno, "node block exceeds declared node count".to_owned()));
        }
        let n_usize = to_usize(n_in_block, "gmsh node block")?;
        let mut tags = Vec::with_capacity(n_usize);
        for _ in 0..n_usize {
            let (tno, tline) = next_non_empty(lines, cursor)
                .ok_or(CaeError::MissingSection { section: "$Nodes tag" })?;
            tags.push(parse_u64_field(tline, tno)?);
        }
        for tag in tags {
            let (cno, cline) = next_non_empty(lines, cursor)
                .ok_or(CaeError::MissingSection { section: "$Nodes coordinate" })?;
            let mut xyz = cline.split_whitespace();
            let xs = xyz.next().ok_or_else(|| inv_fmt(cno, "missing x coordinate".to_owned()))?;
            let ys = xyz.next().ok_or_else(|| inv_fmt(cno, "missing y coordinate".to_owned()))?;
            let zs = xyz.next().ok_or_else(|| inv_fmt(cno, "missing z coordinate".to_owned()))?;
            let pos = Vec3::new(
                parse_f64_field(xs, cno)?,
                parse_f64_field(ys, cno)?,
                parse_f64_field(zs, cno)?,
            );
            nodes.push(CaeNode { id: tag, pos });
        }
        counted = counted.checked_add(n_in_block).ok_or(CaeError::Overflow {
            field: "gmsh node count",
        })?;
    }
    if counted != declared_nodes {
        return Err(inv_fmt(hdr_no, format!("declared {declared_nodes} nodes, read {counted}")));
    }
    expect_end(lines, cursor, "$EndNodes")?;
    Ok(nodes)
}

fn parse_elements_section(lines: &[&str], cursor: &mut usize) -> Result<Vec<CaeElement>, CaeError> {
    let (hdr_no, hdr) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: "$Elements header" })?;
    let (num_blocks, declared_elems, _, _) = parse_four_u64(hdr, hdr_no)?;
    let mut elements = Vec::with_capacity(to_usize(declared_elems, "gmsh element count")?);
    let mut counted = 0_u64;

    for _ in 0..num_blocks {
        let (bno, bline) = next_non_empty(lines, cursor)
            .ok_or(CaeError::MissingSection { section: "$Elements block header" })?;
        let (_, entity_tag, elem_type, n_in_block) = parse_four_u64(bline, bno)?;
        let kind = ElementKind::from_gmsh_code(elem_type)?;
        let remaining = declared_elems.checked_sub(counted).ok_or(CaeError::Overflow {
            field: "gmsh element count",
        })?;
        if n_in_block > remaining {
            return Err(inv_fmt(bno, "element block exceeds declared element count".to_owned()));
        }
        let n_usize = to_usize(n_in_block, "gmsh element block")?;
        for _ in 0..n_usize {
            let (eno, eline) = next_non_empty(lines, cursor)
                .ok_or(CaeError::MissingSection { section: "$Elements row" })?;
            let mut parts = eline.split_whitespace();
            let eid_s = parts.next().ok_or_else(|| inv_fmt(eno, "missing element id".to_owned()))?;
            let eid = parse_u64_field(eid_s, eno)?;
            let mut node_ids = Vec::with_capacity(kind.node_count());
            for tok in parts {
                node_ids.push(parse_u64_field(tok, eno)?);
            }
            if node_ids.len() != kind.node_count() {
                return Err(CaeError::ArityMismatch {
                    element_id: eid,
                    expected: kind.node_count(),
                    actual: node_ids.len(),
                });
            }
            elements.push(CaeElement { id: eid, kind, material_id: entity_tag, nodes: node_ids });
        }
        counted = counted.checked_add(n_in_block).ok_or(CaeError::Overflow {
            field: "gmsh element count",
        })?;
    }
    if counted != declared_elems {
        return Err(inv_fmt(hdr_no, format!("declared {declared_elems} elements, read {counted}")));
    }
    expect_end(lines, cursor, "$EndElements")?;
    Ok(elements)
}

fn parse_node_data_section(
    lines: &[&str],
    cursor: &mut usize,
) -> Result<(String, Vec<(u64, f64)>), CaeError> {
    let (ns_no, ns_line) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: "$NodeData string tags" })?;
    let n_str = parse_u64_field(ns_line, ns_no)?;
    let mut name = String::from("scalar");
    for idx in 0..n_str {
        let (_, tline) = next_non_empty(lines, cursor)
            .ok_or(CaeError::MissingSection { section: "$NodeData string tag" })?;
        if idx == 0 {
            name = tline.trim_matches('"').to_owned();
        }
    }
    let (nr_no, nr_line) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: "$NodeData real tags" })?;
    for _ in 0..parse_u64_field(nr_line, nr_no)? {
        let _ignored = next_non_empty(lines, cursor)
            .ok_or(CaeError::MissingSection { section: "$NodeData real tag" })?;
    }
    let (ni_no, ni_line) = next_non_empty(lines, cursor)
        .ok_or(CaeError::MissingSection { section: "$NodeData int tags" })?;
    let mut count = 0_u64;
    for idx in 0..parse_u64_field(ni_line, ni_no)? {
        let (ino, iline) = next_non_empty(lines, cursor)
            .ok_or(CaeError::MissingSection { section: "$NodeData int tag" })?;
        let val = parse_u64_field(iline, ino)?;
        if idx == 2 {
            count = val;
        }
    }
    let count_usize = to_usize(count, "gmsh node data count")?;
    let mut entries = Vec::with_capacity(count_usize);
    for _ in 0..count_usize {
        let (dno, dline) = next_non_empty(lines, cursor)
            .ok_or(CaeError::MissingSection { section: "$NodeData value" })?;
        let mut parts = dline.split_whitespace();
        let nid_s = parts
            .next()
            .ok_or_else(|| inv_fmt(dno, "missing node id in $NodeData".to_owned()))?;
        let val_s = parts
            .next()
            .ok_or_else(|| inv_fmt(dno, "missing scalar value in $NodeData".to_owned()))?;
        entries.push((parse_u64_field(nid_s, dno)?, parse_f64_field(val_s, dno)?));
    }
    expect_end(lines, cursor, "$EndNodeData")?;
    Ok((name, entries))
}

pub fn lift_gmsh_msh41(text: &str) -> Result<(CaeMesh, LiftReport), CaeError> {
    if text.trim().is_empty() {
        return Err(CaeError::EmptyInput);
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut cursor = 0_usize;
    let mut seen_format = false;
    let mut seen_nodes = false;
    let mut seen_elements = false;
    let mut mesh = CaeMesh::new();
    let mut pending_scalars: Vec<(String, Vec<(u64, f64)>)> = Vec::new();
    let mut skipped_sections = Vec::new();

    while let Some((line_no, line)) = next_non_empty(&lines, &mut cursor) {
        match line {
            "$MeshFormat" => {
                if seen_format {
                    return Err(CaeError::DuplicateSection { section: "$MeshFormat" });
                }
                parse_format_section(&lines, &mut cursor)?;
                seen_format = true;
            }
            "$Nodes" => {
                if seen_nodes {
                    return Err(CaeError::DuplicateSection { section: "$Nodes" });
                }
                mesh.nodes = parse_nodes_section(&lines, &mut cursor)?;
                seen_nodes = true;
            }
            "$Elements" => {
                if seen_elements {
                    return Err(CaeError::DuplicateSection { section: "$Elements" });
                }
                mesh.elements = parse_elements_section(&lines, &mut cursor)?;
                seen_elements = true;
            }
            "$NodeData" => pending_scalars.push(parse_node_data_section(&lines, &mut cursor)?),
            other if other.starts_with('$') => {
                let end_marker = format!("$End{}", other.trim_start_matches('$'));
                let mut closed = false;
                while let Some((_, sline)) = next_non_empty(&lines, &mut cursor) {
                    if sline == end_marker {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    return Err(CaeError::MissingSection { section: "unknown $-section end" });
                }
                skipped_sections.push(other.to_owned());
            }
            other => {
                return Err(inv_fmt(line_no, format!("unexpected line outside section: '{other}'")));
            }
        }
    }

    if !seen_format {
        return Err(CaeError::MissingSection { section: "$MeshFormat" });
    }
    if !seen_nodes {
        return Err(CaeError::MissingSection { section: "$Nodes" });
    }
    if !seen_elements {
        return Err(CaeError::MissingSection { section: "$Elements" });
    }

    let node_map = mesh.node_index_map()?;
    for (name, entries) in pending_scalars {
        if entries.len() != mesh.nodes.len() {
            return Err(CaeError::ScalarLengthMismatch {
                name,
                expected: mesh.nodes.len(),
                actual: entries.len(),
            });
        }
        let mut values = vec![0.0_f64; mesh.nodes.len()];
        for (nid, val) in entries {
            let idx = node_map
                .get(&nid)
                .copied()
                .ok_or(CaeError::UnknownNodeRef { element_id: 0, node_id: nid })?;
            let slot = values.get_mut(idx).ok_or_else(|| CaeError::ScalarLengthMismatch {
                name: name.clone(),
                expected: mesh.nodes.len(),
                actual: idx,
            })?;
            *slot = val;
        }
        let _prev = mesh.node_scalars.insert(name, values);
    }

    Ok((
        mesh.clone(),
        LiftReport {
            lifted_nodes: mesh.nodes.len(),
            lifted_elements: mesh.elements.len(),
            skipped_sections,
        },
    ))
}
