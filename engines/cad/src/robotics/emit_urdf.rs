use crate::robotics::emit_xml::{escape_xml, fmt_f64, fmt_vec3, push_line, rotation_to_rpy};
use crate::robotics::error::RoboticsError;
use crate::robotics::model::{GeomPlacement, JointKind, RobotModel, VisualGeom};
use crate::robotics::validate::validate_robot;

fn write_urdf_geom(out: &mut String, tag: &str, spec: &GeomPlacement) {
    let (r, p, y) = rotation_to_rpy(&spec.origin);
    push_line(out, &format!("    <{tag}>"));
    push_line(
        out,
        &format!(
            "      <origin rpy=\"{} {} {}\" xyz=\"{}\"/>",
            fmt_f64(r),
            fmt_f64(p),
            fmt_f64(y),
            fmt_vec3(spec.origin.translation())
        ),
    );
    push_line(out, "      <geometry>");
    match &spec.geom {
        VisualGeom::Box { size } => {
            push_line(out, &format!("        <box size=\"{}\"/>", fmt_vec3(*size)));
        }
        VisualGeom::Cylinder { radius, length } => {
            push_line(
                out,
                &format!(
                    "        <cylinder length=\"{}\" radius=\"{}\"/>",
                    fmt_f64(*length),
                    fmt_f64(*radius)
                ),
            );
        }
        VisualGeom::Sphere { radius } => {
            push_line(out, &format!("        <sphere radius=\"{}\"/>", fmt_f64(*radius)));
        }
        VisualGeom::Mesh { uri, scale } => {
            push_line(
                out,
                &format!(
                    "        <mesh filename=\"{}\" scale=\"{}\"/>",
                    escape_xml(uri),
                    fmt_vec3(*scale)
                ),
            );
        }
    }
    push_line(out, "      </geometry>");
    push_line(out, &format!("    </{tag}>"));
}

pub fn emit_urdf(model: &RobotModel) -> Result<String, RoboticsError> {
    let tree = validate_robot(model)?;
    let mut out = String::new();
    push_line(&mut out, "<?xml version=\"1.0\"?>");
    push_line(&mut out, &format!("<robot name=\"{}\">", escape_xml(&model.name)));

    for idx in tree.link_indices.values().copied() {
        let Some(link) = model.links.get(idx) else {
            continue;
        };
        push_line(&mut out, &format!("  <link name=\"{}\">", escape_xml(&link.name)));
        if let Some(iner) = &link.inertial {
            let (sxy, sxz, syz) = iner.inertia_tensor.symmetrized_off_diag();
            push_line(&mut out, "    <inertial>");
            push_line(&mut out, &format!("      <mass value=\"{}\"/>", fmt_f64(iner.mass_kg)));
            push_line(
                &mut out,
                &format!(
                    "      <origin rpy=\"0.0 0.0 0.0\" xyz=\"{}\"/>",
                    fmt_vec3(iner.com)
                ),
            );
            push_line(
                &mut out,
                &format!(
                    "      <inertia ixx=\"{}\" ixy=\"{}\" ixz=\"{}\" iyy=\"{}\" iyz=\"{}\" izz=\"{}\"/>",
                    fmt_f64(iner.inertia_tensor.ixx),
                    fmt_f64(sxy),
                    fmt_f64(sxz),
                    fmt_f64(iner.inertia_tensor.iyy),
                    fmt_f64(syz),
                    fmt_f64(iner.inertia_tensor.izz)
                ),
            );
            push_line(&mut out, "    </inertial>");
        }
        if let Some(vis) = &link.visual {
            write_urdf_geom(&mut out, "visual", vis);
        }
        if let Some(col) = &link.collision {
            write_urdf_geom(&mut out, "collision", col);
        }
        push_line(&mut out, "  </link>");
    }

    for j_idx in tree.joint_indices.values().copied() {
        let Some(joint) = model.joints.get(j_idx) else {
            continue;
        };
        let (r, p, y) = rotation_to_rpy(&joint.origin);
        push_line(
            &mut out,
            &format!(
                "  <joint name=\"{}\" type=\"{}\">",
                escape_xml(&joint.name),
                joint.kind.as_urdf_str()
            ),
        );
        push_line(&mut out, &format!("    <parent link=\"{}\"/>", escape_xml(&joint.parent)));
        push_line(&mut out, &format!("    <child link=\"{}\"/>", escape_xml(&joint.child)));
        push_line(
            &mut out,
            &format!(
                "    <origin rpy=\"{} {} {}\" xyz=\"{}\"/>",
                fmt_f64(r),
                fmt_f64(p),
                fmt_f64(y),
                fmt_vec3(joint.origin.translation())
            ),
        );
        if joint.kind.is_actuated() {
            push_line(&mut out, &format!("    <axis xyz=\"{}\"/>", fmt_vec3(joint.axis)));
            if let Some(lim) = joint.limits {
                if joint.kind == JointKind::Continuous || joint.kind == JointKind::Spherical {
                    push_line(
                        &mut out,
                        &format!(
                            "    <limit effort=\"{}\" velocity=\"{}\"/>",
                            fmt_f64(lim.effort_nm),
                            fmt_f64(lim.velocity_rad_s)
                        ),
                    );
                } else {
                    push_line(
                        &mut out,
                        &format!(
                            "    <limit effort=\"{}\" lower=\"{}\" upper=\"{}\" velocity=\"{}\"/>",
                            fmt_f64(lim.effort_nm),
                            fmt_f64(lim.lower),
                            fmt_f64(lim.upper),
                            fmt_f64(lim.velocity_rad_s)
                        ),
                    );
                }
            }
        }
        push_line(&mut out, "  </joint>");
    }

    push_line(&mut out, "</robot>");
    Ok(out)
}
