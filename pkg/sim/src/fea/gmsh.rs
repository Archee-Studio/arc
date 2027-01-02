use std::collections::BTreeMap;
use std::fmt::Write;

use super::error::{CaeError, fmt_write_err};
use super::model::{CaeElement, CaeMesh, ElementKind, fmt_f64};

pub use super::gmsh_lift::lift_gmsh_msh41;

pub fn emit_gmsh_msh41(mesh: &CaeMesh) -> Result<String, CaeError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(CaeError::EmptyMesh);
    }
    let node_map = mesh.node_index_map()?;
    let nodes = mesh.canonical_nodes();
    let elems = mesh.canonical_elements();
    let min_nid = nodes.first().ok_or(CaeError::EmptyMesh)?.id;
    let max_nid = nodes.last().ok_or(CaeError::EmptyMesh)?.id;
    let min_eid = elems.first().ok_or(CaeError::EmptyMesh)?.id;
    let max_eid = elems.last().ok_or(CaeError::EmptyMesh)?.id;

    let mut groups: BTreeMap<(u8, u64, ElementKind), Vec<&CaeElement>> = BTreeMap::new();
    for elem in &elems {
        if elem.nodes.len() != elem.kind.node_count() {
            return Err(CaeError::ArityMismatch {
                element_id: elem.id,
                expected: elem.kind.node_count(),
                actual: elem.nodes.len(),
            });
        }
        groups
            .entry((elem.kind.dim(), elem.material_id, elem.kind))
            .or_default()
            .push(elem);
    }

    let mut out = String::new();
    writeln!(&mut out, "$MeshFormat").map_err(fmt_write_err)?;
    writeln!(&mut out, "4.1 0 8").map_err(fmt_write_err)?;
    writeln!(&mut out, "$EndMeshFormat").map_err(fmt_write_err)?;

    writeln!(&mut out, "$Nodes").map_err(fmt_write_err)?;
    writeln!(&mut out, "1 {} {min_nid} {max_nid}", nodes.len()).map_err(fmt_write_err)?;
    writeln!(&mut out, "3 1 0 {}", nodes.len()).map_err(fmt_write_err)?;
    for node in &nodes {
        writeln!(&mut out, "{}", node.id).map_err(fmt_write_err)?;
    }
    for node in &nodes {
        let sx = fmt_f64(node.pos.x)?;
        let sy = fmt_f64(node.pos.y)?;
        let sz = fmt_f64(node.pos.z)?;
        writeln!(&mut out, "{sx} {sy} {sz}").map_err(fmt_write_err)?;
    }
    writeln!(&mut out, "$EndNodes").map_err(fmt_write_err)?;

    writeln!(&mut out, "$Elements").map_err(fmt_write_err)?;
    writeln!(&mut out, "{} {} {min_eid} {max_eid}", groups.len(), elems.len())
        .map_err(fmt_write_err)?;
    for ((dim, mat_id, kind), block) in &groups {
        writeln!(&mut out, "{dim} {mat_id} {} {}", kind.gmsh_code(), block.len())
            .map_err(fmt_write_err)?;
        for elem in block {
            write!(&mut out, "{}", elem.id).map_err(fmt_write_err)?;
            for nid in &elem.nodes {
                if !node_map.contains_key(nid) {
                    return Err(CaeError::UnknownNodeRef {
                        element_id: elem.id,
                        node_id: *nid,
                    });
                }
                write!(&mut out, " {nid}").map_err(fmt_write_err)?;
            }
            writeln!(&mut out).map_err(fmt_write_err)?;
        }
    }
    writeln!(&mut out, "$EndElements").map_err(fmt_write_err)?;

    for (name, values) in &mesh.node_scalars {
        if values.len() != mesh.nodes.len() {
            return Err(CaeError::ScalarLengthMismatch {
                name: name.clone(),
                expected: mesh.nodes.len(),
                actual: values.len(),
            });
        }
        writeln!(&mut out, "$NodeData").map_err(fmt_write_err)?;
        writeln!(&mut out, "1").map_err(fmt_write_err)?;
        writeln!(&mut out, "\"{name}\"").map_err(fmt_write_err)?;
        writeln!(&mut out, "1").map_err(fmt_write_err)?;
        writeln!(&mut out, "0.0").map_err(fmt_write_err)?;
        writeln!(&mut out, "3").map_err(fmt_write_err)?;
        writeln!(&mut out, "0").map_err(fmt_write_err)?;
        writeln!(&mut out, "1").map_err(fmt_write_err)?;
        writeln!(&mut out, "{}", nodes.len()).map_err(fmt_write_err)?;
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
            let sv = fmt_f64(val)?;
            writeln!(&mut out, "{} {sv}", node.id).map_err(fmt_write_err)?;
        }
        writeln!(&mut out, "$EndNodeData").map_err(fmt_write_err)?;
    }

    Ok(out)
}
