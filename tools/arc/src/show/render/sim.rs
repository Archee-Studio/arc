use std::collections::BTreeSet;
use std::fmt::Write as _;

use arc_design::Design;
use arc_mesh::Skin;
use arc_solid::Body;
use thiserror::Error;

use crate::body::kin::{Chain, JointKind, KinError, Link, Quat, Se3, normalize3};
use crate::show::weigh;

const DEFAULT_DENSITY_KG_M3: f64 = 7850.0;
pub(super) const MM_TO_M: f64 = 1e-3;
pub(super) const MIN_INERTIA: f64 = 1e-9;
const MATERIAL: &str = "arc_metal";
const TWO_PI_OVER_3: f64 = 2.0 * std::f64::consts::PI / 3.0;

#[derive(Clone, Debug, PartialEq, Error)]
pub enum SimError {
    #[error("robot has no links to export")]
    Empty,
    #[error("link `{name}` has invalid mass {mass_kg}")]
    InvalidMass { name: String, mass_kg: f64 },
    #[error("link `{name}` has invalid inertia tensor")]
    InvalidInertia { name: String },
    #[error("link `{name}` has non-finite origin transform")]
    InvalidOrigin { name: String },
    #[error("link `{name}` has invalid joint definition")]
    InvalidJoint { name: String },
    #[error("duplicate link name `{name}`")]
    DuplicateLink { name: String },
    #[error("kinematic tree contains a cycle at link `{name}`")]
    Cycle { name: String },
    #[error("mesh reference count {got} does not match link count {expected}")]
    MeshCountMismatch { expected: usize, got: usize },
    #[error("link `{name}` references invalid parent {parent}")]
    InvalidParent { name: String, parent: usize },
}

pub(super) fn push_esc(out: &mut String, text: &str) {
    if !text
        .bytes()
        .any(|b| matches!(b, b'&' | b'<' | b'>' | b'"' | b'\''))
    {
        out.push_str(text);
        return;
    }
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
}

fn push_esc_suf(out: &mut String, text: &str, suf: &str) {
    push_esc(out, text);
    out.push_str(suf);
}

#[must_use]
pub fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_esc(&mut out, text);
    out
}

pub(super) fn sanitize_id(text: &str) -> String {
    let mut clean = String::with_capacity(text.len());
    for c in text.chars() {
        clean.push(if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            c
        } else {
            '_'
        });
    }
    if clean.is_empty() {
        "link".to_owned()
    } else {
        clean
    }
}

fn push_vec3(out: &mut String, v: [f64; 3]) {
    write!(out, "{:.9e} {:.9e} {:.9e}", v[0], v[1], v[2]).unwrap_or(());
}

fn push_quat(out: &mut String, q: &Quat) {
    let q = q.normalized();
    write!(out, "{:.9e} {:.9e} {:.9e} {:.9e}", q.w, q.x, q.y, q.z).unwrap_or(());
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

#[inline]
fn sort3(mut x: f64, mut y: f64, mut z: f64) -> [f64; 3] {
    if x > y {
        std::mem::swap(&mut x, &mut y);
    }
    if y > z {
        std::mem::swap(&mut y, &mut z);
    }
    if x > y {
        std::mem::swap(&mut x, &mut y);
    }
    [x, y, z]
}

fn inertia_eigenvalues(inertia: [f64; 6]) -> [f64; 3] {
    let [a00, a01, a02, a11, a12, a22] = inertia;
    if a01.abs() <= 0.0 && a02.abs() <= 0.0 && a12.abs() <= 0.0 {
        return sort3(a00, a11, a22);
    }
    let scale = a00.abs().max(a11.abs()).max(a22.abs()).max(1e-30);
    if a01.abs().max(a02.abs()).max(a12.abs()) <= 1e-14 * scale {
        return sort3(a00, a11, a22);
    }
    let q = (a00 + a11 + a22) / 3.0;
    let (b00, b11, b22) = (a00 - q, a11 - q, a22 - q);
    let p1 = a01.mul_add(a01, a02.mul_add(a02, a12 * a12));
    let p2 = b00.mul_add(b00, b11.mul_add(b11, b22.mul_add(b22, 2.0 * p1)));
    let p = (p2 / 6.0).sqrt();
    if p <= 0.0 || !p.is_finite() {
        return [q, q, q];
    }
    let inv_p = 1.0 / p;
    let (c00, c11, c22) = (b00 * inv_p, b11 * inv_p, b22 * inv_p);
    let (c01, c02, c12) = (a01 * inv_p, a02 * inv_p, a12 * inv_p);
    let det = c00 * c11.mul_add(c22, -(c12 * c12)) - c01 * c01.mul_add(c22, -(c12 * c02))
        + c02 * c01.mul_add(c12, -(c11 * c02));
    let phi = (det * 0.5).clamp(-1.0, 1.0).acos() / 3.0;
    let eig2 = (2.0 * p).mul_add(phi.cos(), q);
    let eig0 = (2.0 * p).mul_add((phi + TWO_PI_OVER_3).cos(), q);
    let eig1 = 3.0_f64.mul_add(q, -(eig0 + eig2));
    sort3(eig0, eig1, eig2)
}

fn valid_inertia(inertia: [f64; 6]) -> bool {
    if !inertia.iter().all(|v| v.is_finite()) {
        return false;
    }
    let [ixx, ixy, ixz, iyy, iyz, izz] = inertia;
    let det2 = ixx.mul_add(iyy, -(ixy * ixy));
    let det3 = ixx * iyy.mul_add(izz, -(iyz * iyz)) - ixy * ixy.mul_add(izz, -(iyz * ixz))
        + ixz * ixy.mul_add(iyz, -(iyy * ixz));
    if !(ixx > 0.0 && iyy > 0.0 && izz > 0.0 && det2 > 0.0 && det3 > 0.0) {
        return false;
    }
    let [l0, l1, l2] = inertia_eigenvalues(inertia);
    l0 > 0.0 && l0 + l1 + 1e-6 * l2.max(MIN_INERTIA) >= l2
}

fn valid_origin(origin: &Se3) -> bool {
    origin.pos.iter().all(|v| v.is_finite())
        && origin.rot.rows.iter().flatten().all(|v| v.is_finite())
}

fn check_joint(link: &Link) -> Result<(), SimError> {
    let (axis, lo, hi, eff, vel) = match link.joint {
        JointKind::Fixed => return Ok(()),
        JointKind::Revolute {
            axis,
            lower,
            upper,
            effort,
            velocity,
        }
        | JointKind::Prismatic {
            axis,
            lower,
            upper,
            effort,
            velocity,
        } => (axis, lower, upper, effort, velocity),
    };
    let ok = normalize3(axis).is_some()
        && [lo, hi, eff, vel].iter().all(|v| v.is_finite())
        && lo <= hi
        && eff >= 0.0
        && vel >= 0.0;
    if ok {
        Ok(())
    } else {
        Err(SimError::InvalidJoint {
            name: link.name.clone(),
        })
    }
}

fn unit_axis(axis: [f64; 3]) -> [f64; 3] {
    normalize3(axis).unwrap_or([0.0, 0.0, 1.0])
}

fn link_name(chain: &Chain, idx: usize) -> String {
    chain
        .links
        .get(idx)
        .map_or_else(|| idx.to_string(), |l| l.name.clone())
}

fn validate_links(chain: &Chain, mesh_refs: &[String]) -> Result<(), SimError> {
    if chain.links.is_empty() {
        return Err(SimError::Empty);
    }
    if mesh_refs.len() != chain.links.len() {
        return Err(SimError::MeshCountMismatch {
            expected: chain.links.len(),
            got: mesh_refs.len(),
        });
    }
    let mut names = BTreeSet::new();
    for link in &chain.links {
        if !link.mass_kg.is_finite() || link.mass_kg <= 0.0 {
            return Err(SimError::InvalidMass {
                name: link.name.clone(),
                mass_kg: link.mass_kg,
            });
        }
        if !link.com_m.iter().all(|v| v.is_finite()) || !valid_inertia(link.inertia) {
            return Err(SimError::InvalidInertia {
                name: link.name.clone(),
            });
        }
        if !valid_origin(&link.origin) {
            return Err(SimError::InvalidOrigin {
                name: link.name.clone(),
            });
        }
        check_joint(link)?;
        if !names.insert(link.name.as_str()) {
            return Err(SimError::DuplicateLink {
                name: link.name.clone(),
            });
        }
        if let Some(parent) = link.parent
            && parent >= chain.links.len()
        {
            return Err(SimError::InvalidParent {
                name: link.name.clone(),
                parent,
            });
        }
    }
    match chain.validate() {
        Ok(_)
        | Err(
            KinError::DofMismatch { .. }
            | KinError::LinkOutOfRange { .. }
            | KinError::NonFiniteInput,
        ) => Ok(()),
        Err(KinError::Cycle { link }) => Err(SimError::Cycle {
            name: link_name(chain, link),
        }),
        Err(KinError::InvalidParent { link, parent }) => Err(SimError::InvalidParent {
            name: link_name(chain, link),
            parent,
        }),
        Err(KinError::InvalidJointLimits { link }) => Err(SimError::InvalidJoint {
            name: link_name(chain, link),
        }),
    }
}

pub fn urdf_xml(robot_name: &str, chain: &Chain, mesh_refs: &[String]) -> Result<String, SimError> {
    validate_links(chain, mesh_refs)?;
    let mut out = String::with_capacity(512 + chain.links.len() * 1024);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<robot name=\"");
    push_esc(&mut out, robot_name);
    writeln!(out, "\">\n  <material name=\"{MATERIAL}\">\n    <color rgba=\"0.72 0.74 0.78 1.0\"/>\n  </material>").unwrap_or(());
    for (link, mesh) in chain.links.iter().zip(mesh_refs) {
        let [ixx, ixy, ixz, iyy, iyz, izz] = link.inertia;
        out.push_str("  <link name=\"");
        push_esc(&mut out, &link.name);
        out.push_str("\">\n    <inertial>\n      <origin xyz=\"");
        push_vec3(&mut out, link.com_m);
        write!(out, "\" rpy=\"0 0 0\"/>\n      <mass value=\"{:.9e}\"/>\n      <inertia ixx=\"{ixx:.9e}\" ixy=\"{ixy:.9e}\" ixz=\"{ixz:.9e}\" iyy=\"{iyy:.9e}\" iyz=\"{iyz:.9e}\" izz=\"{izz:.9e}\"/>\n    </inertial>\n    <visual>\n      <geometry>\n        <mesh filename=\"", link.mass_kg).unwrap_or(());
        push_esc(&mut out, mesh);
        write!(out, "\"/>\n      </geometry>\n      <material name=\"{MATERIAL}\"/>\n    </visual>\n    <collision>\n      <geometry>\n        <mesh filename=\"").unwrap_or(());
        push_esc(&mut out, mesh);
        out.push_str("\"/>\n      </geometry>\n    </collision>\n  </link>\n");
    }
    for link in &chain.links {
        let Some(parent) = link.parent.and_then(|p| chain.links.get(p)) else {
            continue;
        };
        let jtype = match link.joint {
            JointKind::Fixed => "fixed",
            JointKind::Revolute { .. } => "revolute",
            JointKind::Prismatic { .. } => "prismatic",
        };
        out.push_str("  <joint name=\"");
        push_esc_suf(&mut out, &link.name, "_joint");
        write!(out, "\" type=\"{jtype}\">\n    <parent link=\"").unwrap_or(());
        push_esc(&mut out, &parent.name);
        out.push_str("\"/>\n    <child link=\"");
        push_esc(&mut out, &link.name);
        out.push_str("\"/>\n    <origin xyz=\"");
        push_vec3(&mut out, link.origin.pos);
        out.push_str("\" rpy=\"");
        push_vec3(&mut out, link.origin.rot.to_rpy());
        out.push_str("\"/>\n");
        if let JointKind::Revolute {
            axis,
            lower,
            upper,
            effort,
            velocity,
        }
        | JointKind::Prismatic {
            axis,
            lower,
            upper,
            effort,
            velocity,
        } = link.joint
        {
            out.push_str("    <axis xyz=\"");
            push_vec3(&mut out, unit_axis(axis));
            writeln!(out, "\"/>\n    <limit lower=\"{lower:.9e}\" upper=\"{upper:.9e}\" effort=\"{effort:.9e}\" velocity=\"{velocity:.9e}\"/>\n    <dynamics damping=\"0.0\" friction=\"0.0\"/>").unwrap_or(());
        }
        out.push_str("  </joint>\n");
    }
    out.push_str("</robot>\n");
    Ok(out)
}

fn build_children(links: &[Link]) -> (Vec<usize>, Vec<usize>) {
    let n = links.len();
    let mut offsets = vec![0usize; n + 1];
    for link in links {
        if let Some(p) = link.parent
            && let Some(slot) = offsets.get_mut(p + 1)
        {
            *slot += 1;
        }
    }
    for i in 0..n {
        let prev = offsets.get(i).copied().unwrap_or(0);
        if let Some(curr) = offsets.get_mut(i + 1) {
            *curr += prev;
        }
    }
    let mut children = vec![0usize; offsets.get(n).copied().unwrap_or(0)];
    let mut cursor = offsets.get(..n).unwrap_or(&[]).to_vec();
    for (idx, link) in links.iter().enumerate() {
        if let Some(p) = link.parent
            && let Some(pos) = cursor.get_mut(p)
        {
            if let Some(slot) = children.get_mut(*pos) {
                *slot = idx;
            }
            *pos += 1;
        }
    }
    (offsets, children)
}

fn write_mjcf_body(
    out: &mut String,
    chain: &Chain,
    mesh_refs: &[String],
    offsets: &[usize],
    children: &[usize],
    idx: usize,
    depth: usize,
) {
    let Some(link) = chain.links.get(idx) else {
        return;
    };
    let quat = Quat::from_mat3(&link.origin.rot);
    let [ixx, ixy, ixz, iyy, iyz, izz] = link.inertia;
    push_indent(out, depth);
    out.push_str("<body name=\"");
    push_esc(out, &link.name);
    out.push_str("\" pos=\"");
    push_vec3(out, link.origin.pos);
    out.push_str("\" quat=\"");
    push_quat(out, &quat);
    out.push_str("\">\n");
    push_indent(out, depth + 1);
    out.push_str("<inertial pos=\"");
    push_vec3(out, link.com_m);
    writeln!(out, "\" mass=\"{:.9e}\" fullinertia=\"{ixx:.9e} {iyy:.9e} {izz:.9e} {ixy:.9e} {ixz:.9e} {iyz:.9e}\"/>", link.mass_kg).unwrap_or(());
    let jpair = match link.joint {
        JointKind::Fixed => None,
        JointKind::Revolute {
            axis, lower, upper, ..
        } => Some(("hinge", axis, lower, upper)),
        JointKind::Prismatic {
            axis, lower, upper, ..
        } => Some(("slide", axis, lower, upper)),
    };
    if let Some((jtype, axis, lower, upper)) = jpair {
        push_indent(out, depth + 1);
        out.push_str("<joint name=\"");
        push_esc_suf(out, &link.name, "_joint");
        write!(out, "\" type=\"{jtype}\" axis=\"").unwrap_or(());
        push_vec3(out, unit_axis(axis));
        writeln!(
            out,
            "\" limited=\"true\" range=\"{lower:.9e} {upper:.9e}\" damping=\"0\" armature=\"0\"/>"
        )
        .unwrap_or(());
    }
    if mesh_refs.get(idx).is_some() {
        push_indent(out, depth + 1);
        out.push_str("<geom name=\"");
        push_esc_suf(out, &link.name, "_geom");
        out.push_str("\" type=\"mesh\" mesh=\"");
        push_esc_suf(out, &link.name, "_mesh");
        writeln!(out, "\" material=\"{MATERIAL}\"/>").unwrap_or(());
    }
    if let (Some(&s), Some(&e)) = (offsets.get(idx), offsets.get(idx + 1))
        && let Some(slice) = children.get(s..e)
    {
        for &child in slice {
            write_mjcf_body(out, chain, mesh_refs, offsets, children, child, depth + 1);
        }
    }
    push_indent(out, depth);
    out.push_str("</body>\n");
}

fn write_mjcf_sections(out: &mut String, chain: &Chain) {
    if chain.links.iter().any(|l| l.parent.is_some()) {
        out.push_str("  <contact>\n");
        for link in &chain.links {
            let Some(parent) = link.parent.and_then(|p| chain.links.get(p)) else {
                continue;
            };
            out.push_str("    <exclude name=\"");
            push_esc_suf(out, &link.name, "_parent_exclude");
            out.push_str("\" body1=\"");
            push_esc(out, &parent.name);
            out.push_str("\" body2=\"");
            push_esc(out, &link.name);
            out.push_str("\"/>\n");
        }
        out.push_str("  </contact>\n");
    }
    if chain.dof() == 0 {
        return;
    }
    out.push_str("  <actuator>\n");
    for link in &chain.links {
        if let JointKind::Revolute { effort, .. } | JointKind::Prismatic { effort, .. } = link.joint
        {
            let b = effort.abs();
            out.push_str("    <motor name=\"");
            push_esc_suf(out, &link.name, "_motor");
            out.push_str("\" joint=\"");
            push_esc_suf(out, &link.name, "_joint");
            writeln!(
                out,
                concat!(
                    "\" ctrllimited=\"true\" ge",
                    "ar=\"1\" ctrlrange=\"{:.9e} {:.9e}\"/>"
                ),
                -b, b
            )
            .unwrap_or(());
        }
    }
    out.push_str("  </actuator>\n  <sensor>\n");
    for link in chain.links.iter().filter(|l| l.joint.is_actuated()) {
        for (tag, suf, attr, target) in [
            ("jointpos", "_pos", "joint", "_joint"),
            ("jointvel", "_vel", "joint", "_joint"),
            ("actuatorfrc", "_frc", "actuator", "_motor"),
        ] {
            write!(out, "    <{tag} name=\"").unwrap_or(());
            push_esc_suf(out, &link.name, suf);
            write!(out, "\" {attr}=\"").unwrap_or(());
            push_esc_suf(out, &link.name, target);
            out.push_str("\"/>\n");
        }
    }
    out.push_str("  </sensor>\n");
}

pub fn mjcf_xml(model_name: &str, chain: &Chain, mesh_refs: &[String]) -> Result<String, SimError> {
    validate_links(chain, mesh_refs)?;
    let (offsets, children) = build_children(&chain.links);
    let mut out = String::with_capacity(512 + chain.links.len() * 1024);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mujoco model=\"");
    push_esc(&mut out, model_name);
    writeln!(out, "\">\n  <compiler angle=\"radian\"/>\n  <option gravity=\"0 0 -9.81\" timestep=\"0.002\" integrator=\"implicitfast\"/>\n  <asset>\n    <material name=\"{MATERIAL}\" rgba=\"0.72 0.74 0.78 1\"/>").unwrap_or(());
    for (link, mesh) in chain.links.iter().zip(mesh_refs) {
        out.push_str("    <mesh name=\"");
        push_esc_suf(&mut out, &link.name, "_mesh");
        out.push_str("\" file=\"");
        push_esc(&mut out, mesh);
        out.push_str("\"/>\n");
    }
    out.push_str("  </asset>\n  <worldbody>\n");
    for (idx, link) in chain.links.iter().enumerate() {
        if link.parent.is_none() {
            write_mjcf_body(&mut out, chain, mesh_refs, &offsets, &children, idx, 2);
        }
    }
    out.push_str("  </worldbody>\n");
    write_mjcf_sections(&mut out, chain);
    out.push_str("</mujoco>\n");
    Ok(out)
}

pub(super) fn clamp_inertia(raw: [f64; 6]) -> [f64; 6] {
    let c = [
        raw[0].max(MIN_INERTIA),
        raw[1],
        raw[2],
        raw[3].max(MIN_INERTIA),
        raw[4],
        raw[5].max(MIN_INERTIA),
    ];
    if valid_inertia(c) {
        return c;
    }
    let diag = [c[0], 0.0, 0.0, c[3], 0.0, c[5]];
    if valid_inertia(diag) {
        return diag;
    }
    let iso = c[0].max(c[3]).max(c[5]).max(MIN_INERTIA);
    [iso, 0.0, 0.0, iso, 0.0, iso]
}

pub(super) fn body_inertia_and_mass(
    design: &Design,
    body: &Body,
    skin: &Skin,
) -> (f64, [f64; 3], [f64; 6]) {
    let weight = skin.weight();
    let density = weigh::density_kg_m3(&design.root, &body.path, weight.volume)
        .unwrap_or(DEFAULT_DENSITY_KG_M3);
    if let Some(props) = skin.mass_props(density) {
        let t = props.inertia_com;
        return (
            props.mass.max(MIN_INERTIA),
            [
                props.com[0] * MM_TO_M,
                props.com[1] * MM_TO_M,
                props.com[2] * MM_TO_M,
            ],
            clamp_inertia([t.ixx, t.ixy, t.ixz, t.iyy, t.iyz, t.izz]),
        );
    }
    let mass = (weight.volume.abs() * 1e-9 * density).max(MIN_INERTIA);
    let com_m = [
        weight.middle.x * MM_TO_M,
        weight.middle.y * MM_TO_M,
        weight.middle.z * MM_TO_M,
    ];
    (
        mass,
        com_m,
        [MIN_INERTIA, 0.0, 0.0, MIN_INERTIA, 0.0, MIN_INERTIA],
    )
}

fn chain_from_design(
    design: &Design,
    bodies: &[Body],
    skins: &[(String, Skin)],
) -> (Chain, Vec<String>) {
    let mut links = Vec::with_capacity(bodies.len());
    let mut meshes = Vec::with_capacity(bodies.len());
    for (idx, (path, skin)) in skins.iter().enumerate() {
        let Some(body) = bodies.get(idx) else {
            break;
        };
        let (mass_kg, com_m, inertia) = body_inertia_and_mass(design, body, skin);
        links.push(Link {
            name: path.clone(),
            mass_kg,
            com_m,
            inertia,
            parent: (idx > 0).then_some(0),
            joint: JointKind::Fixed,
            origin: Se3::identity(),
        });
        meshes.push(format!("{}.stl", sanitize_id(path)));
    }
    (Chain { links }, meshes)
}

pub(crate) fn urdf_of(
    design: &Design,
    bodies: &[Body],
    skins: &[(String, Skin)],
) -> Result<Vec<u8>, String> {
    let (chain, meshes) = chain_from_design(design, bodies, skins);
    urdf_xml(&design.root.name, &chain, &meshes)
        .map(String::into_bytes)
        .map_err(|e| format!("{e}\n"))
}

pub(super) fn mjcf_of(
    design: &Design,
    bodies: &[Body],
    skins: &[(String, Skin)],
) -> Result<Vec<u8>, String> {
    let (chain, meshes) = chain_from_design(design, bodies, skins);
    mjcf_xml(&design.root.name, &chain, &meshes)
        .map(String::into_bytes)
        .map_err(|e| format!("{e}\n"))
}

#[cfg(test)]
#[path = "sim.test.rs"]
mod tests;
