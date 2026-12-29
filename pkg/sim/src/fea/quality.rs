use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::geom::Vec3;

use super::error::CaeError;
use super::model::{CaeElement, CaeMesh, ElementKind};

const DEG_EPS: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QualityReport {
    pub node_count: usize,
    pub element_count: usize,
    pub min_measure: f64,
    pub total_volume: f64,
    pub total_area: f64,
    pub orphan_nodes: usize,
}

pub fn bar2_length(a: Vec3, b: Vec3) -> Result<f64, CaeError> {
    if !a.is_finite() || !b.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "bar2 node", value: a.x });
    }
    let len_sq = (b - a).norm_sq();
    if len_sq <= DEG_EPS * DEG_EPS {
        return Err(CaeError::DegenerateElement { element_id: 0, reason: "zero length bar2" });
    }
    Ok(len_sq.sqrt())
}

pub fn tri3_area(a: Vec3, b: Vec3, c: Vec3) -> Result<f64, CaeError> {
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "tri3 node", value: a.x });
    }
    let area = 0.5 * (b - a).cross(c - a).norm();
    if area <= DEG_EPS {
        return Err(CaeError::DegenerateElement { element_id: 0, reason: "zero area tri3" });
    }
    Ok(area)
}

pub fn quad4_min_corner_area(
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
) -> Result<f64, CaeError> {
    if !p0.is_finite() || !p1.is_finite() || !p2.is_finite() || !p3.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "quad4 node", value: p0.x });
    }
    let n0 = (p1 - p0).cross(p3 - p0);
    let n1 = (p2 - p1).cross(p0 - p1);
    let n2 = (p3 - p2).cross(p1 - p2);
    let n3 = (p0 - p3).cross(p2 - p3);
    let ref_len = n0.norm();
    if ref_len <= DEG_EPS {
        return Err(CaeError::DegenerateElement {
            element_id: 0,
            reason: "zero corner jacobian in quad4",
        });
    }
    let mut min_area = ref_len;
    for n in [n1, n2, n3] {
        let proj = n.dot(n0) / ref_len;
        if proj <= DEG_EPS {
            return Err(CaeError::NegativeVolume { element_id: 0 });
        }
        if proj < min_area {
            min_area = proj;
        }
    }
    Ok(0.5 * min_area)
}

fn tet4_signed_vol_raw(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3) -> f64 {
    (p1 - p0).dot((p2 - p0).cross(p3 - p0)) / 6.0
}

pub fn tet4_signed_volume(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3) -> Result<f64, CaeError> {
    if !p0.is_finite() || !p1.is_finite() || !p2.is_finite() || !p3.is_finite() {
        return Err(CaeError::NonFiniteValue { field: "tet4 node", value: p0.x });
    }
    let vol = tet4_signed_vol_raw(p0, p1, p2, p3);
    if vol.abs() <= DEG_EPS {
        return Err(CaeError::DegenerateElement { element_id: 0, reason: "zero volume tet4" });
    }
    if vol < 0.0 {
        return Err(CaeError::NegativeVolume { element_id: 0 });
    }
    Ok(vol)
}

pub fn hex8_signed_volume(pts: &[Vec3; 8]) -> Result<f64, CaeError> {
    for p in pts {
        if !p.is_finite() {
            return Err(CaeError::NonFiniteValue { field: "hex8 node", value: p.x });
        }
    }
    let [p0, p1, p2, p3, p4, p5, p6, p7] = *pts;
    let vols = [
        tet4_signed_vol_raw(p0, p1, p3, p4),
        tet4_signed_vol_raw(p1, p2, p3, p6),
        tet4_signed_vol_raw(p3, p4, p6, p7),
        tet4_signed_vol_raw(p1, p4, p5, p6),
        tet4_signed_vol_raw(p1, p3, p4, p6),
    ];
    let mut sum = 0.0_f64;
    for v in vols {
        if v <= DEG_EPS {
            return Err(CaeError::NegativeVolume { element_id: 0 });
        }
        sum += v;
    }
    Ok(sum)
}

fn tag_error_elem(err: CaeError, element_id: u64) -> CaeError {
    match err {
        CaeError::DegenerateElement { reason, .. } => {
            CaeError::DegenerateElement { element_id, reason }
        }
        CaeError::NegativeVolume { .. } => CaeError::NegativeVolume { element_id },
        other => other,
    }
}

fn node_pos(
    mesh: &CaeMesh,
    node_map: &BTreeMap<u64, usize>,
    elem: &CaeElement,
    local_idx: usize,
) -> Result<Vec3, CaeError> {
    let nid = elem.nodes.get(local_idx).copied().ok_or(CaeError::ArityMismatch {
        element_id: elem.id,
        expected: elem.kind.node_count(),
        actual: elem.nodes.len(),
    })?;
    let ni = node_map.get(&nid).copied().ok_or(CaeError::UnknownNodeRef {
        element_id: elem.id,
        node_id: nid,
    })?;
    let node = mesh.nodes.get(ni).ok_or(CaeError::UnknownNodeRef {
        element_id: elem.id,
        node_id: nid,
    })?;
    Ok(node.pos)
}

pub fn validate_mesh_quality(mesh: &CaeMesh) -> Result<QualityReport, CaeError> {
    if mesh.nodes.is_empty() || mesh.elements.is_empty() {
        return Err(CaeError::EmptyMesh);
    }
    let node_map = mesh.node_index_map()?;
    let mut seen_eids = BTreeSet::new();
    let mut used_nids = BTreeSet::new();
    let mut min_measure = f64::INFINITY;
    let mut total_volume = 0.0_f64;
    let mut total_area = 0.0_f64;

    for elem in &mesh.elements {
        if !seen_eids.insert(elem.id) {
            return Err(CaeError::DuplicateElementId { id: elem.id });
        }
        let expected = elem.kind.node_count();
        if elem.nodes.len() != expected {
            return Err(CaeError::ArityMismatch {
                element_id: elem.id,
                expected,
                actual: elem.nodes.len(),
            });
        }
        for &nid in &elem.nodes {
            if !node_map.contains_key(&nid) {
                return Err(CaeError::UnknownNodeRef {
                    element_id: elem.id,
                    node_id: nid,
                });
            }
            let _inserted = used_nids.insert(nid);
        }

        let measure = match elem.kind {
            ElementKind::Bar2 => {
                let p0 = node_pos(mesh, &node_map, elem, 0)?;
                let p1 = node_pos(mesh, &node_map, elem, 1)?;
                bar2_length(p0, p1).map_err(|err| tag_error_elem(err, elem.id))?
            }
            ElementKind::Tri3 => {
                let p0 = node_pos(mesh, &node_map, elem, 0)?;
                let p1 = node_pos(mesh, &node_map, elem, 1)?;
                let p2 = node_pos(mesh, &node_map, elem, 2)?;
                let area = tri3_area(p0, p1, p2).map_err(|err| tag_error_elem(err, elem.id))?;
                total_area += area;
                area
            }
            ElementKind::Quad4 => {
                let p0 = node_pos(mesh, &node_map, elem, 0)?;
                let p1 = node_pos(mesh, &node_map, elem, 1)?;
                let p2 = node_pos(mesh, &node_map, elem, 2)?;
                let p3 = node_pos(mesh, &node_map, elem, 3)?;
                let min_corner = quad4_min_corner_area(p0, p1, p2, p3)
                    .map_err(|err| tag_error_elem(err, elem.id))?;
                let area = 0.5 * ((p1 - p0).cross(p2 - p0).norm() + (p2 - p0).cross(p3 - p0).norm());
                total_area += area;
                min_corner
            }
            ElementKind::Tet4 => {
                let p0 = node_pos(mesh, &node_map, elem, 0)?;
                let p1 = node_pos(mesh, &node_map, elem, 1)?;
                let p2 = node_pos(mesh, &node_map, elem, 2)?;
                let p3 = node_pos(mesh, &node_map, elem, 3)?;
                let vol = tet4_signed_volume(p0, p1, p2, p3)
                    .map_err(|err| tag_error_elem(err, elem.id))?;
                total_volume += vol;
                vol
            }
            ElementKind::Hex8 => {
                let pts = [
                    node_pos(mesh, &node_map, elem, 0)?,
                    node_pos(mesh, &node_map, elem, 1)?,
                    node_pos(mesh, &node_map, elem, 2)?,
                    node_pos(mesh, &node_map, elem, 3)?,
                    node_pos(mesh, &node_map, elem, 4)?,
                    node_pos(mesh, &node_map, elem, 5)?,
                    node_pos(mesh, &node_map, elem, 6)?,
                    node_pos(mesh, &node_map, elem, 7)?,
                ];
                let vol = hex8_signed_volume(&pts).map_err(|err| tag_error_elem(err, elem.id))?;
                total_volume += vol;
                vol
            }
        };

        if measure < min_measure {
            min_measure = measure;
        }
    }

    let mut orphan_count = 0_usize;
    let mut first_orphan = 0_u64;
    for node in &mesh.nodes {
        if !used_nids.contains(&node.id) {
            if orphan_count == 0 {
                first_orphan = node.id;
            }
            orphan_count += 1;
        }
    }
    if orphan_count > 0 {
        return Err(CaeError::OrphanNodes { count: orphan_count, first_id: first_orphan });
    }

    for (name, values) in &mesh.node_scalars {
        if values.len() != mesh.nodes.len() {
            return Err(CaeError::ScalarLengthMismatch {
                name: name.clone(),
                expected: mesh.nodes.len(),
                actual: values.len(),
            });
        }
        for &v in values {
            if !v.is_finite() {
                return Err(CaeError::NonFiniteValue { field: "node_scalar", value: v });
            }
        }
    }

    Ok(QualityReport {
        node_count: mesh.nodes.len(),
        element_count: mesh.elements.len(),
        min_measure,
        total_volume,
        total_area,
        orphan_nodes: 0,
    })
}
