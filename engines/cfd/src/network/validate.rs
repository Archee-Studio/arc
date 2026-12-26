use std::collections::BTreeSet;

use crate::error::CfdError;

use super::{
    ABSOLUTE_ZERO_C, Branch, FlowCase, Fluid, HeatSink, MAX_BRANCHES, Network, Node, WallHeat,
    fittings,
};

#[must_use]
pub fn is_valid_id(text: &str) -> bool {
    let mut bytes = text.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn require_finite(value: f64, label: &str) -> Result<(), CfdError> {
    if !value.is_finite() {
        return Err(CfdError::Validation(format!("{label} must be finite")));
    }
    Ok(())
}

fn require_gt(value: f64, bound: f64, label: &str) -> Result<(), CfdError> {
    require_finite(value, label)?;
    if value <= bound {
        return Err(CfdError::Validation(format!(
            "{label} must be greater than {bound}"
        )));
    }
    Ok(())
}

fn require_ge(value: f64, bound: f64, label: &str) -> Result<(), CfdError> {
    require_finite(value, label)?;
    if value < bound {
        return Err(CfdError::Validation(format!(
            "{label} must be at least {bound}"
        )));
    }
    Ok(())
}

impl Fluid {
    pub fn validate(&self) -> Result<(), CfdError> {
        if self.name.is_empty() {
            return Err(CfdError::Validation(
                "fluid name must not be empty".to_owned(),
            ));
        }
        require_gt(self.density_kg_m3, 0.0, "fluid.density_kg_m3")?;
        require_gt(self.viscosity_pa_s, 0.0, "fluid.viscosity_Pa_s")?;
        if let Some(k) = self.conductivity_w_mk {
            require_gt(k, 0.0, "fluid.conductivity_W_mK")?;
        }
        if let Some(cp) = self.specific_heat_j_kgk {
            require_gt(cp, 0.0, "fluid.specific_heat_J_kgK")?;
        }
        Ok(())
    }
}

impl Node {
    pub fn validate(&self) -> Result<(), CfdError> {
        if !is_valid_id(&self.id) {
            return Err(CfdError::Validation(format!(
                "invalid node id {:?}",
                self.id
            )));
        }
        Ok(())
    }
}

impl WallHeat {
    pub fn validate(&self) -> Result<(), CfdError> {
        if self.heat_w.is_none() == self.wall_temperature_c.is_none() {
            return Err(CfdError::Validation(
                "wall heat names exactly one of heat_W or wall_temperature_C".to_owned(),
            ));
        }
        if let Some(q) = self.heat_w {
            require_finite(q, "wall_heat.heat_W")?;
        }
        if let Some(t) = self.wall_temperature_c {
            require_gt(t, ABSOLUTE_ZERO_C, "wall_heat.wall_temperature_C")?;
        }
        Ok(())
    }
}

impl Branch {
    pub fn validate(&self) -> Result<(), CfdError> {
        if !is_valid_id(&self.id) {
            return Err(CfdError::Validation(format!(
                "invalid branch id {:?}",
                self.id
            )));
        }
        require_gt(self.length_m, 0.0, "branch.length_m")?;
        require_gt(self.diameter_m, 0.0, "branch.diameter_m")?;
        require_ge(self.roughness_m, 0.0, "branch.roughness_m")?;
        if let Some(wall) = &self.heat {
            wall.validate()?;
        }
        Ok(())
    }
}

impl HeatSink {
    pub fn validate(&self) -> Result<(), CfdError> {
        if !is_valid_id(&self.id) {
            return Err(CfdError::Validation(format!(
                "invalid heat sink id {:?}",
                self.id
            )));
        }
        require_gt(self.base_width_m, 0.0, "heat_sink.base_width_m")?;
        require_gt(self.base_length_m, 0.0, "heat_sink.base_length_m")?;
        require_gt(self.fin_height_m, 0.0, "heat_sink.fin_height_m")?;
        require_gt(self.fin_thickness_m, 0.0, "heat_sink.fin_thickness_m")?;
        if self.fin_count < 2 {
            return Err(CfdError::Validation(format!(
                "heat sink {} needs at least 2 fins",
                self.id
            )));
        }
        require_gt(self.conductivity_w_mk, 0.0, "heat_sink.conductivity_W_mK")?;
        require_ge(self.heat_load_w, 0.0, "heat_sink.heat_load_W")?;
        if let Some(velocity) = self.approach_velocity_m_s {
            require_gt(velocity, 0.0, "heat_sink.approach_velocity_m_s")?;
        }
        if self.approach_velocity_m_s.is_none() == self.branch.is_none() {
            return Err(CfdError::Validation(format!(
                "heat sink {} names exactly one of approach_velocity_m_s or branch",
                self.id
            )));
        }
        if f64::from(self.fin_count) * self.fin_thickness_m >= self.base_width_m {
            return Err(CfdError::Validation(format!(
                "heat sink {} fins fill the base width: no channel is left",
                self.id
            )));
        }
        Ok(())
    }
}

impl FlowCase {
    pub fn validate(&self) -> Result<(), CfdError> {
        if !is_valid_id(&self.id) {
            return Err(CfdError::Validation(format!(
                "invalid flow case id {:?}",
                self.id
            )));
        }
        if self.pressures.is_empty() {
            return Err(CfdError::Validation(format!(
                "flow case {} needs at least one fixed pressure",
                self.id
            )));
        }
        for pressure in &self.pressures {
            require_finite(pressure.pressure_pa, "pressure.pressure_Pa")?;
        }
        for flow in &self.flows {
            require_finite(flow.flow_kg_s, "flow.flow_kg_s")?;
        }
        if let Some(head) = self.available_head_pa {
            require_gt(head, 0.0, "flow_case.available_head_Pa")?;
        }
        if let Some(vel) = self.velocity_limit_m_s {
            require_gt(vel, 0.0, "flow_case.velocity_limit_m_s")?;
        }
        if let Some(inlet) = self.inlet_temperature_c {
            require_gt(inlet, ABSOLUTE_ZERO_C, "flow_case.inlet_temperature_C")?;
        }
        if let Some(ambient) = self.ambient_temperature_c {
            require_gt(ambient, ABSOLUTE_ZERO_C, "flow_case.ambient_temperature_C")?;
        }
        if let Some(limit) = self.temperature_limit_c {
            require_gt(limit, ABSOLUTE_ZERO_C, "flow_case.temperature_limit_C")?;
        }
        Ok(())
    }
}

impl Network {
    pub fn validate(&self) -> Result<(), CfdError> {
        self.fluid.validate()?;
        if self.nodes.len() < 2 {
            return Err(CfdError::Validation(
                "network needs at least 2 nodes".to_owned(),
            ));
        }
        if self.branches.is_empty() || self.branches.len() > MAX_BRANCHES {
            return Err(CfdError::Validation(format!(
                "network must have between 1 and {MAX_BRANCHES} branches"
            )));
        }
        let mut known = BTreeSet::new();
        for node in &self.nodes {
            node.validate()?;
            if !known.insert(node.id.as_str()) {
                return Err(CfdError::Validation("node ids must be unique".to_owned()));
            }
        }
        let branch_ids = self.validate_branches(&known)?;
        self.validate_cases(&known)?;
        self.validate_heat_references(&branch_ids)
    }

    fn validate_branches(&self, known: &BTreeSet<&str>) -> Result<BTreeSet<&str>, CfdError> {
        let table = fittings()?;
        let mut branch_ids = BTreeSet::new();
        for branch in &self.branches {
            branch.validate()?;
            if !branch_ids.insert(branch.id.as_str()) {
                return Err(CfdError::Validation("branch ids must be unique".to_owned()));
            }
            if !known.contains(branch.from_node.as_str())
                || !known.contains(branch.to_node.as_str())
            {
                return Err(CfdError::Validation(format!(
                    "branch {} names an unknown node",
                    branch.id
                )));
            }
            if branch.from_node == branch.to_node {
                return Err(CfdError::Validation(format!(
                    "branch {} starts and ends at one node",
                    branch.id
                )));
            }
            let unknown: Vec<&str> = branch
                .fittings
                .iter()
                .map(String::as_str)
                .filter(|name| !table.contains_key(*name))
                .collect();
            if !unknown.is_empty() {
                return Err(CfdError::Validation(format!(
                    "branch {} names unknown fittings {unknown:?}",
                    branch.id
                )));
            }
        }
        Ok(branch_ids)
    }

    fn validate_cases(&self, known: &BTreeSet<&str>) -> Result<(), CfdError> {
        for case in &self.flow_cases {
            case.validate()?;
            let mut fixed = BTreeSet::new();
            for p in &case.pressures {
                if !known.contains(p.node.as_str()) {
                    return Err(CfdError::Validation(format!(
                        "flow case {} names an unknown node",
                        case.id
                    )));
                }
                if !fixed.insert(p.node.as_str()) {
                    return Err(CfdError::Validation(format!(
                        "flow case {} names a node twice",
                        case.id
                    )));
                }
            }
            let mut loaded = BTreeSet::new();
            for f in &case.flows {
                if !known.contains(f.node.as_str()) {
                    return Err(CfdError::Validation(format!(
                        "flow case {} names an unknown node",
                        case.id
                    )));
                }
                if !loaded.insert(f.node.as_str()) {
                    return Err(CfdError::Validation(format!(
                        "flow case {} names a node twice",
                        case.id
                    )));
                }
                if fixed.contains(f.node.as_str()) {
                    return Err(CfdError::Validation(format!(
                        "flow case {} fixes the pressure and the flow of one node",
                        case.id
                    )));
                }
            }
        }
        Ok(())
    }

    fn validate_heat_references(&self, branch_ids: &BTreeSet<&str>) -> Result<(), CfdError> {
        let mut sink_ids = BTreeSet::new();
        let mut hosts = BTreeSet::new();
        let heated: BTreeSet<&str> = self
            .branches
            .iter()
            .filter(|branch| branch.heat.is_some())
            .map(|branch| branch.id.as_str())
            .collect();
        for sink in &self.heat_sinks {
            sink.validate()?;
            if !sink_ids.insert(sink.id.as_str()) {
                return Err(CfdError::Validation(
                    "heat sink ids must be unique".to_owned(),
                ));
            }
            if let Some(host) = sink.branch.as_deref() {
                if !hosts.insert(host) {
                    return Err(CfdError::Validation(
                        "one branch holds at most one heat sink".to_owned(),
                    ));
                }
                if !branch_ids.contains(host) {
                    return Err(CfdError::Validation(format!(
                        "a heat sink names unknown branch {host}"
                    )));
                }
                if heated.contains(host) {
                    return Err(CfdError::Validation(format!(
                        "branch {host} holds a heat sink and its own wall heat"
                    )));
                }
            }
        }
        if self.ducted_heat()
            && (self.fluid.conductivity_w_mk.is_none() || self.fluid.specific_heat_j_kgk.is_none())
        {
            return Err(CfdError::Validation(
                "heat in the network needs fluid conductivity_W_mK and specific_heat_J_kgK"
                    .to_owned(),
            ));
        }
        let has_free = self
            .heat_sinks
            .iter()
            .any(|sink| sink.approach_velocity_m_s.is_some());
        for case in &self.flow_cases {
            if self.ducted_heat() && case.inlet_temperature_c.is_none() {
                return Err(CfdError::Validation(format!(
                    "flow case {} needs inlet_temperature_C for its heat",
                    case.id
                )));
            }
            if has_free && case.ambient_temperature_c.is_none() {
                return Err(CfdError::Validation(format!(
                    "flow case {} needs ambient_temperature_C for its heat sinks",
                    case.id
                )));
            }
        }
        Ok(())
    }
}
