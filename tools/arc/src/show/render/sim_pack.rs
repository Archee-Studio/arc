use std::collections::{BTreeMap, BTreeSet};

use arc_design::{Design, Node, Value};
use arc_mesh::Skin;
use arc_solid::Body;
use serde::{Deserialize, Serialize};

use super::sim::{
    MIN_INERTIA, MM_TO_M, SimError, body_inertia_and_mass, clamp_inertia, mjcf_xml, push_esc,
    sanitize_id, urdf_xml,
};
use crate::body::kin::{Chain, JointKind, Link, Se3, normalize3};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SrdfGroup {
    pub name: String,
    pub base_link: String,
    pub tip_link: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JointSpec {
    pub name: String,
    pub parent: String,
    pub child: String,
    pub kind: String,
    pub axis: [f64; 3],
    pub origin: [f64; 3],
    pub lower_rad: f64,
    pub upper_rad: f64,
    pub effort_nm: f64,
    pub velocity_rad_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimPack {
    pub robot_name: String,
    pub urdf: String,
    pub srdf: String,
    pub mjcf: String,
    pub link_count: usize,
    pub total_mass_kg: f64,
    pub joint_count: usize,
}

#[must_use]
pub fn box_inertia(mass_kg: f64, size_m: [f64; 3]) -> [f64; 6] {
    let m = if mass_kg.is_finite() {
        mass_kg.max(MIN_INERTIA)
    } else {
        MIN_INERTIA
    };
    let [dx, dy, dz] = [size_m[0].abs(), size_m[1].abs(), size_m[2].abs()];
    let ixx = m * (dy.mul_add(dy, dz * dz)) / 12.0;
    let iyy = m * (dx.mul_add(dx, dz * dz)) / 12.0;
    let izz = m * (dx.mul_add(dx, dy * dy)) / 12.0;
    clamp_inertia([ixx, 0.0, 0.0, iyy, 0.0, izz])
}

pub fn joint_spec_to_kind(spec: &JointSpec) -> Result<JointKind, SimError> {
    let invalid = || SimError::InvalidJoint {
        name: spec.name.clone(),
    };
    let kind_lc = spec.kind.trim().to_ascii_lowercase();
    if kind_lc == "fixed" {
        return Ok(JointKind::Fixed);
    }
    let Some(unit_axis) = normalize3(spec.axis) else {
        return Err(invalid());
    };
    if ![
        spec.lower_rad,
        spec.upper_rad,
        spec.effort_nm,
        spec.velocity_rad_s,
    ]
    .iter()
    .all(|v| v.is_finite())
        || spec.lower_rad > spec.upper_rad
        || spec.effort_nm < 0.0
        || spec.velocity_rad_s < 0.0
    {
        return Err(invalid());
    }
    match kind_lc.as_str() {
        "revolute" => Ok(JointKind::Revolute {
            axis: unit_axis,
            lower: spec.lower_rad,
            upper: spec.upper_rad,
            effort: spec.effort_nm,
            velocity: spec.velocity_rad_s,
        }),
        "prismatic" => Ok(JointKind::Prismatic {
            axis: unit_axis,
            lower: spec.lower_rad,
            upper: spec.upper_rad,
            effort: spec.effort_nm,
            velocity: spec.velocity_rad_s,
        }),
        _ => Err(invalid()),
    }
}

pub fn srdf_xml(
    robot_name: &str,
    links: &[String],
    groups: &[SrdfGroup],
    disable_adjacent_pairs: &[(String, String)],
) -> Result<String, SimError> {
    if links.is_empty() {
        return Err(SimError::Empty);
    }
    let mut known = BTreeSet::new();
    for link in links {
        if !known.insert(link.as_str()) {
            return Err(SimError::DuplicateLink { name: link.clone() });
        }
    }
    for group in groups {
        if group.name.trim().is_empty()
            || !known.contains(group.base_link.as_str())
            || !known.contains(group.tip_link.as_str())
        {
            return Err(SimError::InvalidJoint {
                name: group.name.clone(),
            });
        }
    }
    let mut out =
        String::with_capacity(256 + groups.len() * 128 + disable_adjacent_pairs.len() * 96);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<robot name=\"");
    push_esc(&mut out, robot_name);
    out.push_str("\">\n");
    for group in groups {
        out.push_str("  <group name=\"");
        push_esc(&mut out, &group.name);
        out.push_str("\">\n    <chain base_link=\"");
        push_esc(&mut out, &group.base_link);
        out.push_str("\" tip_link=\"");
        push_esc(&mut out, &group.tip_link);
        out.push_str("\"/>\n  </group>\n");
    }
    let mut seen_pairs = BTreeSet::new();
    for (link1, link2) in disable_adjacent_pairs {
        if link1 == link2 || !known.contains(link1.as_str()) || !known.contains(link2.as_str()) {
            continue;
        }
        let key = if link1 <= link2 {
            (link1.as_str(), link2.as_str())
        } else {
            (link2.as_str(), link1.as_str())
        };
        if !seen_pairs.insert(key) {
            continue;
        }
        out.push_str("  <disable_collisions link1=\"");
        push_esc(&mut out, link1);
        out.push_str("\" link2=\"");
        push_esc(&mut out, link2);
        out.push_str("\" reason=\"Adjacent\"/>\n");
    }
    out.push_str("</robot>\n");
    Ok(out)
}

pub fn build_sim_pack_from_chain(
    robot_name: &str,
    chain: &Chain,
    mesh_refs: &[String],
    groups: &[SrdfGroup],
) -> Result<SimPack, SimError> {
    let urdf = urdf_xml(robot_name, chain, mesh_refs)?;
    let mjcf = mjcf_xml(robot_name, chain, mesh_refs)?;
    let link_names: Vec<String> = chain.links.iter().map(|l| l.name.clone()).collect();
    let mut adjacent = Vec::new();
    let mut joint_count = 0_usize;
    let mut total_mass_kg = 0.0;
    for link in &chain.links {
        total_mass_kg += link.mass_kg;
        if let Some(parent_idx) = link.parent
            && let Some(parent) = chain.links.get(parent_idx)
        {
            joint_count += 1;
            adjacent.push((parent.name.clone(), link.name.clone()));
        }
    }
    let srdf = srdf_xml(robot_name, &link_names, groups, &adjacent)?;
    Ok(SimPack {
        robot_name: robot_name.to_owned(),
        urdf,
        srdf,
        mjcf,
        link_count: chain.links.len(),
        total_mass_kg,
        joint_count,
    })
}

fn find_node<'a>(root: &'a Node, path: &str) -> Option<&'a Node> {
    root.walk().find(|n| n.path == path)
}

fn fact_number(node: &Node, name: &str) -> Option<f64> {
    node.fact(name)?.number().map(|q| q.base)
}

fn fact_axis(node: &Node, name: &str) -> Option<[f64; 3]> {
    let Value::List(items) = node.fact(name)? else {
        return None;
    };
    let [a, b, c] = items.as_slice() else {
        return None;
    };
    Some([a.number()?.base, b.number()?.base, c.number()?.base])
}

fn node_joint_kind(root: &Node, path: &str) -> JointKind {
    let Some(node) = find_node(root, path) else {
        return JointKind::Fixed;
    };
    let Some(kind_text) = node.fact("joint_kind").and_then(Value::text) else {
        return JointKind::Fixed;
    };
    let spec = JointSpec {
        name: path.to_owned(),
        parent: String::new(),
        child: path.to_owned(),
        kind: kind_text.to_owned(),
        axis: fact_axis(node, "joint_axis").unwrap_or([0.0, 0.0, 1.0]),
        origin: [0.0, 0.0, 0.0],
        lower_rad: fact_number(node, "joint_lower").unwrap_or(-std::f64::consts::PI),
        upper_rad: fact_number(node, "joint_upper").unwrap_or(std::f64::consts::PI),
        effort_nm: fact_number(node, "joint_effort").unwrap_or(10.0),
        velocity_rad_s: fact_number(node, "joint_velocity").unwrap_or(1.0),
    };
    joint_spec_to_kind(&spec).unwrap_or(JointKind::Fixed)
}

fn is_isotropic_fallback(inertia: [f64; 6]) -> bool {
    let [ixx, ixy, ixz, iyy, iyz, izz] = inertia;
    ixx <= MIN_INERTIA * 1.01
        && iyy <= MIN_INERTIA * 1.01
        && izz <= MIN_INERTIA * 1.01
        && ixy == 0.0
        && ixz == 0.0
        && iyz == 0.0
}

fn resolve_parent_index(path: &str, seen: &BTreeMap<String, usize>, idx: usize) -> Option<usize> {
    if idx == 0 {
        return None;
    }
    let mut candidate = path;
    while let Some((prefix, _)) = candidate.rsplit_once('.') {
        if let Some(&parent_idx) = seen.get(prefix) {
            return Some(parent_idx);
        }
        candidate = prefix;
    }
    Some(0)
}

fn default_groups(robot_name: &str, chain: &Chain) -> Vec<SrdfGroup> {
    if chain.links.len() < 2 {
        return Vec::new();
    }
    let mut best_depth = 0_usize;
    let mut tip_idx = 0_usize;
    let mut root_idx = 0_usize;
    for idx in 0..chain.links.len() {
        let mut cur = idx;
        let mut depth = 0_usize;
        let mut steps = 0_usize;
        while let Some(p) = chain.links.get(cur).and_then(|l| l.parent) {
            cur = p;
            depth += 1;
            steps += 1;
            if steps > chain.links.len() {
                break;
            }
        }
        if depth > best_depth {
            best_depth = depth;
            tip_idx = idx;
            root_idx = cur;
        }
    }
    let (Some(base), Some(tip)) = (chain.links.get(root_idx), chain.links.get(tip_idx)) else {
        return Vec::new();
    };
    if base.name == tip.name {
        return Vec::new();
    }
    vec![SrdfGroup {
        name: format!("{}_chain", sanitize_id(robot_name)),
        base_link: base.name.clone(),
        tip_link: tip.name.clone(),
    }]
}

pub fn build_sim_pack(
    design: &Design,
    bodies: &[Body],
    skins: &[(String, Skin)],
) -> Result<SimPack, String> {
    let mut links = Vec::with_capacity(skins.len());
    let mut meshes = Vec::with_capacity(skins.len());
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for (idx, (path, skin)) in skins.iter().enumerate() {
        let Some(body) = bodies.get(idx) else {
            break;
        };
        let (mass_kg, mut com_m, mut inertia) = body_inertia_and_mass(design, body, skin);
        if is_isotropic_fallback(inertia)
            && let Some(bounds) = body.bounds()
        {
            let size_m = [
                (bounds.high.x - bounds.low.x).abs() * MM_TO_M,
                (bounds.high.y - bounds.low.y).abs() * MM_TO_M,
                (bounds.high.z - bounds.low.z).abs() * MM_TO_M,
            ];
            com_m = [
                (bounds.low.x + bounds.high.x) * 0.5 * MM_TO_M,
                (bounds.low.y + bounds.high.y) * 0.5 * MM_TO_M,
                (bounds.low.z + bounds.high.z) * 0.5 * MM_TO_M,
            ];
            inertia = box_inertia(mass_kg, size_m);
        }
        let parent = resolve_parent_index(path, &seen, idx);
        let joint = if parent.is_some() {
            node_joint_kind(&design.root, path)
        } else {
            JointKind::Fixed
        };
        seen.insert(path.clone(), idx);
        links.push(Link {
            name: path.clone(),
            mass_kg,
            com_m,
            inertia,
            parent,
            joint,
            origin: Se3::identity(),
        });
        meshes.push(format!("{}.stl", sanitize_id(path)));
    }
    let chain = Chain { links };
    let groups = default_groups(&design.root.name, &chain);
    build_sim_pack_from_chain(&design.root.name, &chain, &meshes, &groups)
        .map_err(|e| format!("{e}\n"))
}

#[cfg(test)]
#[path = "sim_pack.test.rs"]
mod tests;
