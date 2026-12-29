use std::collections::{BTreeMap, BTreeSet};

use crate::robotics::error::RoboticsError;
use crate::robotics::model::{
    ActuatorKind, ActuatorSpec, LoopConstraint, RobotModel, TendonSpec, TouchSensor, VisualGeom,
};

pub(crate) fn validate_visual_geom(link_name: &str, geom: &VisualGeom) -> Result<(), RoboticsError> {
    let ok = match geom {
        VisualGeom::Box { size } => size.is_finite() && size.x > 0.0 && size.y > 0.0 && size.z > 0.0,
        VisualGeom::Cylinder { radius, length } => {
            radius.is_finite() && *radius > 0.0 && length.is_finite() && *length > 0.0
        }
        VisualGeom::Sphere { radius } => radius.is_finite() && *radius > 0.0,
        VisualGeom::Mesh { uri, scale } => {
            !uri.trim().is_empty()
                && scale.is_finite()
                && scale.x > 0.0
                && scale.y > 0.0
                && scale.z > 0.0
        }
    };
    if !ok {
        return Err(RoboticsError::InvalidVisualGeom {
            link: link_name.to_owned(),
        });
    }
    Ok(())
}

pub(crate) fn validate_actuator(joint_name: &str, act: &ActuatorSpec) -> Result<(), RoboticsError> {
    if !act.motor_torque_nm.is_finite() || act.motor_torque_nm <= 0.0 {
        return Err(RoboticsError::InvalidActuator {
            joint: joint_name.to_owned(),
            detail: "motor_torque_nm must be finite and positive",
        });
    }
    if !act.gear_ratio.is_finite() || act.gear_ratio <= 0.0 {
        return Err(RoboticsError::InvalidActuator {
            joint: joint_name.to_owned(),
            detail: "gear_ratio must be finite and positive",
        });
    }
    if !act.max_vel.is_finite() || act.max_vel <= 0.0 {
        return Err(RoboticsError::InvalidActuator {
            joint: joint_name.to_owned(),
            detail: "max_vel must be finite and positive",
        });
    }
    if !act.ctrl_range.0.is_finite()
        || !act.ctrl_range.1.is_finite()
        || act.ctrl_range.0 >= act.ctrl_range.1
    {
        return Err(RoboticsError::InvalidActuator {
            joint: joint_name.to_owned(),
            detail: "ctrl_range must be finite with lower < upper",
        });
    }
    if matches!(act.kind, ActuatorKind::Position) && (!act.kp.is_finite() || act.kp < 0.0) {
        return Err(RoboticsError::InvalidActuator {
            joint: joint_name.to_owned(),
            detail: "position actuator kp must be finite and non-negative",
        });
    }
    if matches!(act.kind, ActuatorKind::Velocity) && (!act.kv.is_finite() || act.kv < 0.0) {
        return Err(RoboticsError::InvalidActuator {
            joint: joint_name.to_owned(),
            detail: "velocity actuator kv must be finite and non-negative",
        });
    }
    Ok(())
}

pub(crate) struct ValidatedSites {
    pub(crate) site_indices: BTreeMap<String, usize>,
    pub(crate) link_sites: Vec<Vec<usize>>,
}

pub(crate) fn validate_sites_and_extras(
    model: &RobotModel,
    link_indices: &BTreeMap<String, usize>,
) -> Result<ValidatedSites, RoboticsError> {
    let mut site_indices = BTreeMap::new();
    let mut link_sites = vec![Vec::new(); model.links.len()];
    for (s_idx, site) in model.sites.iter().enumerate() {
        if site.name.trim().is_empty() {
            return Err(RoboticsError::EmptyName { field: "site.name" });
        }
        if site_indices.insert(site.name.clone(), s_idx).is_some() {
            return Err(RoboticsError::DuplicateName {
                kind: "site",
                name: site.name.clone(),
            });
        }
        let l_idx = link_indices
            .get(&site.link)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: format!("site:{}", site.name),
                link: site.link.clone(),
            })?;
        if let Some(bucket) = link_sites.get_mut(l_idx) {
            bucket.push(s_idx);
        }
    }

    let mut loop_names = BTreeSet::new();
    for lc in &model.loop_constraints {
        validate_loop_constraint(lc, &site_indices, &mut loop_names)?;
    }

    let mut tendon_names = BTreeSet::new();
    for tendon in &model.tendons {
        validate_tendon(tendon, &site_indices, &mut tendon_names)?;
    }

    let mut sensor_names = BTreeSet::new();
    for sensor in &model.touch_sensors {
        validate_sensor(sensor, &site_indices, &mut sensor_names)?;
    }

    Ok(ValidatedSites {
        site_indices,
        link_sites,
    })
}

fn validate_loop_constraint(
    lc: &LoopConstraint,
    site_indices: &BTreeMap<String, usize>,
    seen: &mut BTreeSet<String>,
) -> Result<(), RoboticsError> {
    let name = lc.name();
    if name.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "loop_constraint.name",
        });
    }
    if !seen.insert(name.to_owned()) {
        return Err(RoboticsError::DuplicateName {
            kind: "loop_constraint",
            name: name.to_owned(),
        });
    }
    let (sa, sb) = lc.sites();
    if !site_indices.contains_key(sa) {
        return Err(RoboticsError::UnknownSite {
            owner: format!("loop_constraint:{name}"),
            site: sa.to_owned(),
        });
    }
    if !site_indices.contains_key(sb) {
        return Err(RoboticsError::UnknownSite {
            owner: format!("loop_constraint:{name}"),
            site: sb.to_owned(),
        });
    }
    if sa == sb {
        return Err(RoboticsError::InvalidLoopConstraint {
            name: name.to_owned(),
            detail: "site_a and site_b must be distinct",
        });
    }
    if let LoopConstraint::Distance { distance_m, .. } = lc
        && (!distance_m.is_finite() || *distance_m <= 0.0)
    {
        return Err(RoboticsError::InvalidLoopConstraint {
            name: name.to_owned(),
            detail: "distance_m must be finite and positive",
        });
    }
    Ok(())
}

fn validate_tendon(
    tendon: &TendonSpec,
    site_indices: &BTreeMap<String, usize>,
    seen: &mut BTreeSet<String>,
) -> Result<(), RoboticsError> {
    if tendon.name.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "tendon.name",
        });
    }
    if !seen.insert(tendon.name.clone()) {
        return Err(RoboticsError::DuplicateName {
            kind: "tendon",
            name: tendon.name.clone(),
        });
    }
    if tendon.via_sites.len() < 2 {
        return Err(RoboticsError::InvalidTendon {
            name: tendon.name.clone(),
            detail: "via_sites must contain at least 2 sites",
        });
    }
    for s in &tendon.via_sites {
        if !site_indices.contains_key(s) {
            return Err(RoboticsError::UnknownSite {
                owner: format!("tendon:{}", tendon.name),
                site: s.clone(),
            });
        }
    }
    if !tendon.stiffness.is_finite() || tendon.stiffness < 0.0 {
        return Err(RoboticsError::InvalidTendon {
            name: tendon.name.clone(),
            detail: "stiffness must be finite and non-negative",
        });
    }
    if !tendon.damping.is_finite() || tendon.damping < 0.0 {
        return Err(RoboticsError::InvalidTendon {
            name: tendon.name.clone(),
            detail: "damping must be finite and non-negative",
        });
    }
    if !tendon.min_length.is_finite()
        || !tendon.max_length.is_finite()
        || tendon.min_length <= 0.0
        || tendon.min_length > tendon.max_length
    {
        return Err(RoboticsError::InvalidTendon {
            name: tendon.name.clone(),
            detail: "require 0 < min_length <= max_length",
        });
    }
    if !tendon.actuator_force_n.is_finite() || tendon.actuator_force_n < 0.0 {
        return Err(RoboticsError::InvalidTendon {
            name: tendon.name.clone(),
            detail: "actuator_force_n must be finite and non-negative",
        });
    }
    Ok(())
}

fn validate_sensor(
    sensor: &TouchSensor,
    site_indices: &BTreeMap<String, usize>,
    seen: &mut BTreeSet<String>,
) -> Result<(), RoboticsError> {
    if sensor.name.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "sensor.name",
        });
    }
    if !seen.insert(sensor.name.clone()) {
        return Err(RoboticsError::DuplicateName {
            kind: "sensor",
            name: sensor.name.clone(),
        });
    }
    if !site_indices.contains_key(&sensor.site) {
        return Err(RoboticsError::UnknownSite {
            owner: format!("sensor:{}", sensor.name),
            site: sensor.site.clone(),
        });
    }
    if !sensor.max_force_n.is_finite() || sensor.max_force_n <= 0.0 {
        return Err(RoboticsError::InvalidSensor {
            name: sensor.name.clone(),
            detail: "max_force_n must be finite and positive",
        });
    }
    Ok(())
}
