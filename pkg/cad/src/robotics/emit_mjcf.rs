use arc_kernel::geom::{Transform3, Vec3};

use crate::robotics::emit_xml::{escape_xml, fmt_f64, fmt_quat, fmt_vec3, push_line};
use crate::robotics::error::RoboticsError;
use crate::robotics::model::{
    ActuatorKind, ActuatorSpec, GeomPlacement, Joint, JointKind, LoopConstraint, RobotModel,
    VisualGeom,
};
use crate::robotics::validate::{ValidatedRobot, validate_robot};

fn write_mjcf_assets(out: &mut String, model: &RobotModel) {
    let mut meshes: Vec<(String, String, Vec3)> = Vec::new();
    for link in &model.links {
        for (suffix, opt) in [("visual", &link.visual), ("collision", &link.collision)] {
            if let Some(placement) = opt
                && let VisualGeom::Mesh { uri, scale } = &placement.geom
            {
                meshes.push((format!("{}_{suffix}_mesh", link.name), uri.clone(), *scale));
            }
        }
    }
    if meshes.is_empty() {
        return;
    }
    push_line(out, "  <asset>");
    for (name, uri, scale) in meshes {
        push_line(
            out,
            &format!(
                "    <mesh file=\"{}\" name=\"{}\" scale=\"{}\"/>",
                escape_xml(&uri),
                escape_xml(&name),
                fmt_vec3(scale)
            ),
        );
    }
    push_line(out, "  </asset>");
}

fn write_mjcf_geom(
    out: &mut String,
    indent: &str,
    link_name: &str,
    suffix: &str,
    spec: &GeomPlacement,
    group: u8,
) {
    let name_esc = escape_xml(&format!("{link_name}_{suffix}"));
    let p_str = fmt_vec3(spec.origin.translation());
    let q_str = fmt_quat(&spec.origin);
    match &spec.geom {
        VisualGeom::Box { size } => {
            push_line(
                out,
                &format!(
                    "{indent}<geom group=\"{group}\" name=\"{name_esc}\" pos=\"{p_str}\" quat=\"{q_str}\" size=\"{}\" type=\"box\"/>",
                    fmt_vec3(size.scale(0.5))
                ),
            );
        }
        VisualGeom::Cylinder { radius, length } => {
            push_line(
                out,
                &format!(
                    "{indent}<geom group=\"{group}\" name=\"{name_esc}\" pos=\"{p_str}\" quat=\"{q_str}\" size=\"{} {}\" type=\"cylinder\"/>",
                    fmt_f64(*radius),
                    fmt_f64(0.5 * *length)
                ),
            );
        }
        VisualGeom::Sphere { radius } => {
            push_line(
                out,
                &format!(
                    "{indent}<geom group=\"{group}\" name=\"{name_esc}\" pos=\"{p_str}\" quat=\"{q_str}\" size=\"{}\" type=\"sphere\"/>",
                    fmt_f64(*radius)
                ),
            );
        }
        VisualGeom::Mesh { .. } => {
            let mesh_name = escape_xml(&format!("{link_name}_{suffix}_mesh"));
            push_line(
                out,
                &format!(
                    "{indent}<geom group=\"{group}\" mesh=\"{mesh_name}\" name=\"{name_esc}\" pos=\"{p_str}\" quat=\"{q_str}\" type=\"mesh\"/>"
                ),
            );
        }
    }
}

fn write_mjcf_joint(out: &mut String, indent: &str, j: &Joint) {
    let name = escape_xml(&j.name);
    match j.kind {
        JointKind::Fixed => {}
        JointKind::Revolute | JointKind::Continuous | JointKind::Prismatic => {
            let mut attrs = format!(
                "axis=\"{}\" name=\"{name}\" type=\"{}\"",
                fmt_vec3(j.axis),
                j.kind.as_mjcf_str()
            );
            if j.kind.is_bounded_1dof()
                && let Some(lim) = j.limits
            {
                attrs.push_str(&format!(
                    " limited=\"true\" range=\"{} {}\"",
                    fmt_f64(lim.lower),
                    fmt_f64(lim.upper)
                ));
            }
            push_line(out, &format!("{indent}<joint {attrs}/>"));
        }
        JointKind::Universal => {
            push_line(
                out,
                &format!(
                    "{indent}<joint axis=\"{}\" name=\"{name}_u1\" type=\"hinge\"/>",
                    fmt_vec3(j.axis)
                ),
            );
            if let Some(sec) = j.secondary_axis {
                push_line(
                    out,
                    &format!(
                        "{indent}<joint axis=\"{}\" name=\"{name}_u2\" type=\"hinge\"/>",
                        fmt_vec3(sec)
                    ),
                );
            }
        }
        JointKind::Spherical => {
            push_line(out, &format!("{indent}<joint name=\"{name}\" type=\"ball\"/>"));
        }
        JointKind::Planar => {
            let (u, v) = Vec3::orthonormal_basis(j.axis).unwrap_or((Vec3::UNIT_X, Vec3::UNIT_Y));
            push_line(
                out,
                &format!("{indent}<joint axis=\"{}\" name=\"{name}_tx\" type=\"slide\"/>", fmt_vec3(u)),
            );
            push_line(
                out,
                &format!("{indent}<joint axis=\"{}\" name=\"{name}_ty\" type=\"slide\"/>", fmt_vec3(v)),
            );
            push_line(
                out,
                &format!(
                    "{indent}<joint axis=\"{}\" name=\"{name}_rz\" type=\"hinge\"/>",
                    fmt_vec3(j.axis)
                ),
            );
        }
    }
}

fn write_mjcf_body(
    out: &mut String,
    model: &RobotModel,
    tree: &ValidatedRobot,
    link_idx: usize,
    depth: usize,
) {
    let Some(link) = model.links.get(link_idx) else {
        return;
    };
    let indent = "  ".repeat(depth);
    let inner = "  ".repeat(depth + 1);
    let parent_joint = tree
        .parent_joint
        .get(link_idx)
        .copied()
        .flatten()
        .and_then(|j| model.joints.get(j));
    let origin = parent_joint.map_or(Transform3::IDENTITY, |j| j.origin);
    push_line(
        out,
        &format!(
            "{indent}<body name=\"{}\" pos=\"{}\" quat=\"{}\">",
            escape_xml(&link.name),
            fmt_vec3(origin.translation()),
            fmt_quat(&origin)
        ),
    );
    if let Some(j) = parent_joint {
        write_mjcf_joint(out, &inner, j);
    }
    if let Some(iner) = &link.inertial {
        let (sxy, sxz, syz) = iner.inertia_tensor.symmetrized_off_diag();
        push_line(
            out,
            &format!(
                "{inner}<inertial fullinertia=\"{} {} {} {} {} {}\" mass=\"{}\" pos=\"{}\"/>",
                fmt_f64(iner.inertia_tensor.ixx),
                fmt_f64(iner.inertia_tensor.iyy),
                fmt_f64(iner.inertia_tensor.izz),
                fmt_f64(sxy),
                fmt_f64(sxz),
                fmt_f64(syz),
                fmt_f64(iner.mass_kg),
                fmt_vec3(iner.com)
            ),
        );
    }
    if let Some(vis) = &link.visual {
        write_mjcf_geom(out, &inner, &link.name, "visual", vis, 1);
    }
    if let Some(col) = &link.collision {
        write_mjcf_geom(out, &inner, &link.name, "collision", col, 3);
    }
    for s_idx in tree.sites_on_link(link_idx).iter().copied() {
        if let Some(site) = model.sites.get(s_idx) {
            push_line(
                out,
                &format!(
                    "{inner}<site name=\"{}\" pos=\"{}\" quat=\"{}\"/>",
                    escape_xml(&site.name),
                    fmt_vec3(site.origin.translation()),
                    fmt_quat(&site.origin)
                ),
            );
        }
    }
    for j_idx in tree.child_joints(link_idx).iter().copied() {
        if let Some(cj) = model.joints.get(j_idx)
            && let Some(c_idx) = tree.link_indices.get(&cj.child).copied()
        {
            write_mjcf_body(out, model, tree, c_idx, depth + 1);
        }
    }
    push_line(out, &format!("{indent}</body>"));
}

fn write_mjcf_equality(out: &mut String, model: &RobotModel) {
    if model.loop_constraints.is_empty() {
        return;
    }
    push_line(out, "  <equality>");
    for lc in &model.loop_constraints {
        match lc {
            LoopConstraint::SphericalConnect { name, site_a, site_b } => {
                push_line(
                    out,
                    &format!(
                        "    <connect name=\"{}\" site1=\"{}\" site2=\"{}\"/>",
                        escape_xml(name),
                        escape_xml(site_a),
                        escape_xml(site_b)
                    ),
                );
            }
            LoopConstraint::Weld { name, site_a, site_b, rel_pose } => {
                let rel_attr = rel_pose.as_ref().map_or_else(String::new, |tf| {
                    format!(" relpose=\"{} {}\"", fmt_vec3(tf.translation()), fmt_quat(tf))
                });
                push_line(
                    out,
                    &format!(
                        "    <weld name=\"{}\" site1=\"{}\" site2=\"{}\"{rel_attr}/>",
                        escape_xml(name),
                        escape_xml(site_a),
                        escape_xml(site_b)
                    ),
                );
            }
            LoopConstraint::Distance { name, distance_m, .. } => {
                let n = escape_xml(name);
                let d = fmt_f64(*distance_m);
                push_line(
                    out,
                    &format!("    <tendon name=\"{n}_eq\" polycoef=\"{d} 0 0 0 0\" tendon1=\"{n}_dist\"/>"),
                );
            }
        }
    }
    push_line(out, "  </equality>");
}

fn write_mjcf_tendons(out: &mut String, model: &RobotModel) {
    let has_dist = model
        .loop_constraints
        .iter()
        .any(|lc| matches!(lc, LoopConstraint::Distance { .. }));
    if model.tendons.is_empty() && !has_dist {
        return;
    }
    push_line(out, "  <tendon>");
    for lc in &model.loop_constraints {
        if let LoopConstraint::Distance { name, site_a, site_b, distance_m } = lc {
            let d = fmt_f64(*distance_m);
            push_line(
                out,
                &format!(
                    "    <spatial limited=\"true\" name=\"{}_dist\" range=\"{d} {d}\">",
                    escape_xml(name)
                ),
            );
            push_line(out, &format!("      <site site=\"{}\"/>", escape_xml(site_a)));
            push_line(out, &format!("      <site site=\"{}\"/>", escape_xml(site_b)));
            push_line(out, "    </spatial>");
        }
    }
    for t in &model.tendons {
        push_line(
            out,
            &format!(
                "    <spatial damping=\"{}\" limited=\"true\" name=\"{}\" range=\"{} {}\" stiffness=\"{}\">",
                fmt_f64(t.damping),
                escape_xml(&t.name),
                fmt_f64(t.min_length),
                fmt_f64(t.max_length),
                fmt_f64(t.stiffness)
            ),
        );
        for s in &t.via_sites {
            push_line(out, &format!("      <site site=\"{}\"/>", escape_xml(s)));
        }
        push_line(out, "    </spatial>");
    }
    push_line(out, "  </tendon>");
}

fn mjcf_joint_targets(joint: &Joint, escaped_name: &str) -> Vec<String> {
    match joint.kind {
        JointKind::Fixed => Vec::new(),
        JointKind::Revolute | JointKind::Continuous | JointKind::Prismatic | JointKind::Spherical => {
            vec![escaped_name.to_owned()]
        }
        JointKind::Universal => {
            let mut out = vec![format!("{escaped_name}_u1")];
            if joint.secondary_axis.is_some() {
                out.push(format!("{escaped_name}_u2"));
            }
            out
        }
        JointKind::Planar => vec![
            format!("{escaped_name}_tx"),
            format!("{escaped_name}_ty"),
            format!("{escaped_name}_rz"),
        ],
    }
}

fn write_single_joint_actuator(
    out: &mut String,
    joint_ref: &str,
    act: &ActuatorSpec,
) -> String {
    let gear = fmt_f64(act.gear_ratio);
    let clo = fmt_f64(act.ctrl_range.0);
    let chi = fmt_f64(act.ctrl_range.1);
    let eff = fmt_f64(act.motor_torque_nm);
    match act.kind {
        ActuatorKind::Motor => {
            let n = format!("{joint_ref}_motor");
            push_line(
                out,
                &format!(
                    "    <motor ctrlrange=\"{clo} {chi}\" forcerange=\"-{eff} {eff}\" gear=\"{gear}\" joint=\"{joint_ref}\" name=\"{n}\"/>"
                ),
            );
            n
        }
        ActuatorKind::Position => {
            let n = format!("{joint_ref}_pos_act");
            push_line(
                out,
                &format!(
                    "    <position ctrlrange=\"{clo} {chi}\" forcerange=\"-{eff} {eff}\" gear=\"{gear}\" joint=\"{joint_ref}\" kp=\"{}\" name=\"{n}\"/>",
                    fmt_f64(act.kp)
                ),
            );
            n
        }
        ActuatorKind::Velocity => {
            let n = format!("{joint_ref}_vel_act");
            push_line(
                out,
                &format!(
                    "    <velocity ctrlrange=\"{clo} {chi}\" forcerange=\"-{eff} {eff}\" gear=\"{gear}\" joint=\"{joint_ref}\" kv=\"{}\" name=\"{n}\"/>",
                    fmt_f64(act.kv)
                ),
            );
            n
        }
    }
}

fn write_mjcf_actuators_and_sensors(out: &mut String, model: &RobotModel, tree: &ValidatedRobot) {
    let mut actuator_names = Vec::new();
    let mut jointpos_names = Vec::new();

    push_line(out, "  <actuator>");
    for j_idx in tree.joint_indices.values().copied() {
        let Some(joint) = model.joints.get(j_idx) else {
            continue;
        };
        if !joint.kind.is_actuated() {
            continue;
        }
        if matches!(joint.kind, JointKind::Revolute | JointKind::Continuous | JointKind::Prismatic) {
            jointpos_names.push(joint.name.clone());
        }
        let name = escape_xml(&joint.name);
        let targets = mjcf_joint_targets(joint, &name);
        if let Some(act) = &joint.actuator {
            for target in &targets {
                actuator_names.push(write_single_joint_actuator(out, target, act));
            }
        } else if model.tendons.is_empty()
            && let Some(lim) = joint.limits
        {
            let eff = fmt_f64(lim.effort_nm);
            for target in &targets {
                let n = format!("{target}_motor");
                push_line(
                    out,
                    &format!(
                        "    <motor ctrlrange=\"-{eff} {eff}\" forcerange=\"-{eff} {eff}\" gear=\"1.0\" joint=\"{target}\" name=\"{n}\"/>"
                    ),
                );
                actuator_names.push(n);
            }
        }
    }
    for t in &model.tendons {
        if t.actuator_force_n > 0.0 {
            let tn = escape_xml(&t.name);
            let f = fmt_f64(t.actuator_force_n);
            let an = format!("{tn}_motor");
            push_line(
                out,
                &format!(
                    "    <motor ctrlrange=\"-{f} {f}\" forcerange=\"-{f} {f}\" gear=\"1.0\" name=\"{an}\" tendon=\"{tn}\"/>"
                ),
            );
            actuator_names.push(an);
        }
    }
    push_line(out, "  </actuator>");

    if model.touch_sensors.is_empty() && jointpos_names.is_empty() && actuator_names.is_empty() {
        return;
    }
    push_line(out, "  <sensor>");
    for ts in &model.touch_sensors {
        push_line(
            out,
            &format!(
                "    <touch name=\"{}\" site=\"{}\"/>",
                escape_xml(&ts.name),
                escape_xml(&ts.site)
            ),
        );
    }
    for jn in jointpos_names {
        let e = escape_xml(&jn);
        push_line(out, &format!("    <jointpos joint=\"{e}\" name=\"{e}_pos\"/>"));
    }
    for an in actuator_names {
        push_line(out, &format!("    <actuatorfrc actuator=\"{an}\" name=\"{an}_frc\"/>"));
    }
    push_line(out, "  </sensor>");
}

pub fn emit_mjcf(model: &RobotModel) -> Result<String, RoboticsError> {
    let tree = validate_robot(model)?;
    let mut out = String::new();
    push_line(&mut out, &format!("<mujoco model=\"{}\">", escape_xml(&model.name)));
    push_line(&mut out, "  <compiler angle=\"radian\" autolimits=\"true\"/>");
    push_line(&mut out, "  <option timestep=\"0.002\"/>");
    write_mjcf_assets(&mut out, model);
    push_line(&mut out, "  <worldbody>");
    write_mjcf_body(&mut out, model, &tree, tree.root_index, 2);
    push_line(&mut out, "  </worldbody>");
    write_mjcf_equality(&mut out, model);
    write_mjcf_tendons(&mut out, model);
    write_mjcf_actuators_and_sensors(&mut out, model, &tree);
    push_line(&mut out, "</mujoco>");
    Ok(out)
}
