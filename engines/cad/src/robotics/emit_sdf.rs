use crate::robotics::emit_xml::{escape_xml, fmt_f64, fmt_pose_rpy, fmt_vec3, push_line};
use crate::robotics::error::RoboticsError;
use crate::robotics::model::{GeomPlacement, JointKind, LoopConstraint, RobotModel, VisualGeom};
use crate::robotics::validate::validate_robot;

fn write_sdf_geom(out: &mut String, tag: &str, name: &str, spec: &GeomPlacement) {
    push_line(out, &format!("      <{tag} name=\"{}\">", escape_xml(name)));
    push_line(out, &format!("        <pose>{}</pose>", fmt_pose_rpy(&spec.origin)));
    push_line(out, "        <geometry>");
    match &spec.geom {
        VisualGeom::Box { size } => {
            push_line(
                out,
                &format!("          <box><size>{}</size></box>", fmt_vec3(*size)),
            );
        }
        VisualGeom::Cylinder { radius, length } => {
            push_line(
                out,
                &format!(
                    "          <cylinder><radius>{}</radius><length>{}</length></cylinder>",
                    fmt_f64(*radius),
                    fmt_f64(*length)
                ),
            );
        }
        VisualGeom::Sphere { radius } => {
            push_line(
                out,
                &format!("          <sphere><radius>{}</radius></sphere>", fmt_f64(*radius)),
            );
        }
        VisualGeom::Mesh { uri, scale } => {
            push_line(
                out,
                &format!(
                    "          <mesh><uri>{}</uri><scale>{}</scale></mesh>",
                    escape_xml(uri),
                    fmt_vec3(*scale)
                ),
            );
        }
    }
    push_line(out, "        </geometry>");
    push_line(out, &format!("      </{tag}>"));
}

fn write_sdf_axis(out: &mut String, tag: &str, axis: arc_kernel::geom::Vec3, limits: Option<crate::robotics::model::JointLimits>, bounded: bool) {
    push_line(out, &format!("      <{tag}>"));
    push_line(out, &format!("        <xyz>{}</xyz>", fmt_vec3(axis)));
    if let Some(lim) = limits {
        push_line(out, "        <limit>");
        if bounded {
            push_line(out, &format!("          <lower>{}</lower>", fmt_f64(lim.lower)));
            push_line(out, &format!("          <upper>{}</upper>", fmt_f64(lim.upper)));
        }
        push_line(out, &format!("          <effort>{}</effort>", fmt_f64(lim.effort_nm)));
        push_line(out, &format!("          <velocity>{}</velocity>", fmt_f64(lim.velocity_rad_s)));
        push_line(out, "        </limit>");
    }
    push_line(out, &format!("      </{tag}>"));
}

pub fn emit_sdf(model: &RobotModel) -> Result<String, RoboticsError> {
    let tree = validate_robot(model)?;
    let mut out = String::new();
    push_line(&mut out, "<?xml version=\"1.0\"?>");
    push_line(&mut out, "<sdf version=\"1.9\">");
    push_line(&mut out, &format!("  <model name=\"{}\">", escape_xml(&model.name)));

    for idx in tree.link_indices.values().copied() {
        let Some(link) = model.links.get(idx) else {
            continue;
        };
        push_line(&mut out, &format!("    <link name=\"{}\">", escape_xml(&link.name)));
        if let Some(iner) = &link.inertial {
            let (sxy, sxz, syz) = iner.inertia_tensor.symmetrized_off_diag();
            push_line(&mut out, "      <inertial>");
            push_line(&mut out, &format!("        <mass>{}</mass>", fmt_f64(iner.mass_kg)));
            push_line(
                &mut out,
                &format!("        <pose>{} 0.0 0.0 0.0</pose>", fmt_vec3(iner.com)),
            );
            push_line(&mut out, "        <inertia>");
            push_line(&mut out, &format!("          <ixx>{}</ixx>", fmt_f64(iner.inertia_tensor.ixx)));
            push_line(&mut out, &format!("          <ixy>{}</ixy>", fmt_f64(sxy)));
            push_line(&mut out, &format!("          <ixz>{}</ixz>", fmt_f64(sxz)));
            push_line(&mut out, &format!("          <iyy>{}</iyy>", fmt_f64(iner.inertia_tensor.iyy)));
            push_line(&mut out, &format!("          <iyz>{}</iyz>", fmt_f64(syz)));
            push_line(&mut out, &format!("          <izz>{}</izz>", fmt_f64(iner.inertia_tensor.izz)));
            push_line(&mut out, "        </inertia>");
            push_line(&mut out, "      </inertial>");
        }
        if let Some(vis) = &link.visual {
            write_sdf_geom(&mut out, "visual", &format!("{}_visual", link.name), vis);
        }
        if let Some(col) = &link.collision {
            write_sdf_geom(&mut out, "collision", &format!("{}_collision", link.name), col);
        }
        for sensor in &model.touch_sensors {
            let matches_link = tree
                .site_indices
                .get(&sensor.site)
                .and_then(|s_idx| model.sites.get(*s_idx))
                .is_some_and(|s| s.link == link.name);
            if matches_link {
                push_line(
                    &mut out,
                    &format!(
                        "      <sensor name=\"{}\" type=\"contact\"><always_on>true</always_on></sensor>",
                        escape_xml(&sensor.name)
                    ),
                );
            }
        }
        push_line(&mut out, "    </link>");
    }

    for j_idx in tree.joint_indices.values().copied() {
        let Some(joint) = model.joints.get(j_idx) else {
            continue;
        };
        push_line(
            &mut out,
            &format!(
                "    <joint name=\"{}\" type=\"{}\">",
                escape_xml(&joint.name),
                joint.kind.as_sdf_str()
            ),
        );
        push_line(&mut out, &format!("      <parent>{}</parent>", escape_xml(&joint.parent)));
        push_line(&mut out, &format!("      <child>{}</child>", escape_xml(&joint.child)));
        push_line(&mut out, &format!("      <pose>{}</pose>", fmt_pose_rpy(&joint.origin)));
        if joint.kind.is_actuated() {
            write_sdf_axis(&mut out, "axis", joint.axis, joint.limits, joint.kind.is_bounded_1dof());
            if joint.kind == JointKind::Universal
                && let Some(sec) = joint.secondary_axis
            {
                write_sdf_axis(&mut out, "axis2", sec, joint.limits, false);
            }
        }
        push_line(&mut out, "    </joint>");
    }

    for lc in &model.loop_constraints {
        let (sa, sb) = lc.sites();
        let link_a = tree
            .site_indices
            .get(sa)
            .and_then(|i| model.sites.get(*i))
            .map_or(sa, |s| s.link.as_str());
        let link_b = tree
            .site_indices
            .get(sb)
            .and_then(|i| model.sites.get(*i))
            .map_or(sb, |s| s.link.as_str());
        let j_type = match lc {
            LoopConstraint::SphericalConnect { .. } => "ball",
            LoopConstraint::Weld { .. } => "fixed",
            LoopConstraint::Distance { .. } => "ball",
        };
        push_line(
            &mut out,
            &format!(
                "    <joint name=\"{}\" type=\"{j_type}\">",
                escape_xml(lc.name())
            ),
        );
        push_line(&mut out, &format!("      <parent>{}</parent>", escape_xml(link_a)));
        push_line(&mut out, &format!("      <child>{}</child>", escape_xml(link_b)));
        push_line(&mut out, "    </joint>");
    }

    push_line(&mut out, "  </model>");
    push_line(&mut out, "</sdf>");
    Ok(out)
}
