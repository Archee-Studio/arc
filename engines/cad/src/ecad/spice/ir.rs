use std::collections::BTreeSet;

use arc_kernel::units::{Dims, Quantity, parse_unit};

use crate::ecad::error::EcadError;

pub const ECAD_SCHEMA_VERSION: &str = "0.1.0";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComponentKind {
    Resistor,
    Capacitor,
    Inductor,
    VoltageSource,
    CurrentSource,
    Diode,
}

impl ComponentKind {
    #[must_use]
    pub fn prefix(self) -> char {
        match self {
            Self::Resistor => 'R',
            Self::Capacitor => 'C',
            Self::Inductor => 'L',
            Self::VoltageSource => 'V',
            Self::CurrentSource => 'I',
            Self::Diode => 'D',
        }
    }

    #[must_use]
    pub fn unit_symbol(self) -> &'static str {
        match self {
            Self::Resistor => "Ohm",
            Self::Capacitor => "F",
            Self::Inductor => "H",
            Self::VoltageSource | Self::Diode => "V",
            Self::CurrentSource => "A",
        }
    }

    #[must_use]
    pub fn expected_dims(self) -> Dims {
        match self {
            Self::Resistor => Dims::RESISTANCE,
            Self::Capacitor => Dims::CAPACITANCE,
            Self::Inductor => Dims::INDUCTANCE,
            Self::VoltageSource | Self::Diode => Dims::VOLTAGE,
            Self::CurrentSource => Dims::CURRENT,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub name: String,
    pub kind: ComponentKind,
    pub node_pos: String,
    pub node_neg: String,
    pub value: f64,
    pub power_rating_w: Option<f64>,
    pub model: Option<String>,
}

impl Component {
    pub fn resistor(
        name: impl Into<String>,
        node_pos: impl Into<String>,
        node_neg: impl Into<String>,
        resistance_ohm: f64,
        power_rating_w: Option<f64>,
    ) -> Result<Self, EcadError> {
        let comp = Self {
            name: name.into(),
            kind: ComponentKind::Resistor,
            node_pos: node_pos.into(),
            node_neg: node_neg.into(),
            value: resistance_ohm,
            power_rating_w,
            model: None,
        };
        comp.validate()?;
        Ok(comp)
    }

    pub fn capacitor(
        name: impl Into<String>,
        node_pos: impl Into<String>,
        node_neg: impl Into<String>,
        capacitance_f: f64,
    ) -> Result<Self, EcadError> {
        let comp = Self {
            name: name.into(),
            kind: ComponentKind::Capacitor,
            node_pos: node_pos.into(),
            node_neg: node_neg.into(),
            value: capacitance_f,
            power_rating_w: None,
            model: None,
        };
        comp.validate()?;
        Ok(comp)
    }

    pub fn inductor(
        name: impl Into<String>,
        node_pos: impl Into<String>,
        node_neg: impl Into<String>,
        inductance_h: f64,
    ) -> Result<Self, EcadError> {
        let comp = Self {
            name: name.into(),
            kind: ComponentKind::Inductor,
            node_pos: node_pos.into(),
            node_neg: node_neg.into(),
            value: inductance_h,
            power_rating_w: None,
            model: None,
        };
        comp.validate()?;
        Ok(comp)
    }

    pub fn voltage_source(
        name: impl Into<String>,
        node_pos: impl Into<String>,
        node_neg: impl Into<String>,
        voltage_v: f64,
    ) -> Result<Self, EcadError> {
        let comp = Self {
            name: name.into(),
            kind: ComponentKind::VoltageSource,
            node_pos: node_pos.into(),
            node_neg: node_neg.into(),
            value: voltage_v,
            power_rating_w: None,
            model: None,
        };
        comp.validate()?;
        Ok(comp)
    }

    pub fn current_source(
        name: impl Into<String>,
        node_pos: impl Into<String>,
        node_neg: impl Into<String>,
        current_a: f64,
    ) -> Result<Self, EcadError> {
        let comp = Self {
            name: name.into(),
            kind: ComponentKind::CurrentSource,
            node_pos: node_pos.into(),
            node_neg: node_neg.into(),
            value: current_a,
            power_rating_w: None,
            model: None,
        };
        comp.validate()?;
        Ok(comp)
    }

    pub fn diode(
        name: impl Into<String>,
        node_pos: impl Into<String>,
        node_neg: impl Into<String>,
        model: impl Into<String>,
        forward_v: f64,
    ) -> Result<Self, EcadError> {
        let comp = Self {
            name: name.into(),
            kind: ComponentKind::Diode,
            node_pos: node_pos.into(),
            node_neg: node_neg.into(),
            value: forward_v,
            power_rating_w: None,
            model: Some(model.into()),
        };
        comp.validate()?;
        Ok(comp)
    }

    pub fn validate(&self) -> Result<(), EcadError> {
        if self.name.trim().is_empty() {
            return Err(EcadError::InvalidComponent {
                name: self.name.clone(),
                reason: "empty component name".to_owned(),
            });
        }
        if self.name.chars().any(char::is_whitespace) {
            return Err(EcadError::InvalidComponent {
                name: self.name.clone(),
                reason: "component name contains whitespace".to_owned(),
            });
        }
        let Some(first) = self.name.chars().next() else {
            return Err(EcadError::InvalidComponent {
                name: self.name.clone(),
                reason: "empty component name".to_owned(),
            });
        };
        if !first.eq_ignore_ascii_case(&self.kind.prefix()) {
            return Err(EcadError::InvalidComponent {
                name: self.name.clone(),
                reason: format!("expected prefix '{}'", self.kind.prefix()),
            });
        }
        if self.node_pos.trim().is_empty() || self.node_neg.trim().is_empty() {
            return Err(EcadError::InvalidComponent {
                name: self.name.clone(),
                reason: "node name must not be empty".to_owned(),
            });
        }
        if self.node_pos.chars().any(char::is_whitespace)
            || self.node_neg.chars().any(char::is_whitespace)
        {
            return Err(EcadError::InvalidComponent {
                name: self.name.clone(),
                reason: "node name contains whitespace".to_owned(),
            });
        }
        if !self.value.is_finite() {
            return Err(EcadError::NonFiniteValue {
                context: "component value",
            });
        }
        match self.kind {
            ComponentKind::Resistor | ComponentKind::Capacitor | ComponentKind::Inductor => {
                if self.value <= 0.0 {
                    return Err(EcadError::NonPositiveValue {
                        name: "passive component value",
                        value: format!("{}", self.value),
                    });
                }
            }
            ComponentKind::VoltageSource => {
                if normalize_node(&self.node_pos) == normalize_node(&self.node_neg) {
                    return Err(EcadError::InvalidComponent {
                        name: self.name.clone(),
                        reason: "voltage source nodes must be distinct".to_owned(),
                    });
                }
            }
            ComponentKind::Diode => {
                if self.value < 0.0 {
                    return Err(EcadError::NonPositiveValue {
                        name: "diode forward voltage",
                        value: format!("{}", self.value),
                    });
                }
                if let Some(model) = &self.model
                    && (model.trim().is_empty() || model.chars().any(char::is_whitespace))
                {
                    return Err(EcadError::InvalidComponent {
                        name: self.name.clone(),
                        reason: "invalid diode model name".to_owned(),
                    });
                }
            }
            ComponentKind::CurrentSource => {}
        }
        if let Some(rating) = self.power_rating_w
            && (!rating.is_finite() || rating <= 0.0)
        {
            return Err(EcadError::NonPositiveValue {
                name: "power_rating_w",
                value: format!("{rating}"),
            });
        }
        let _qty = check_component_units(self)?;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub title: String,
    pub components: Vec<Component>,
}

impl Circuit {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            components: Vec::new(),
        }
    }

    pub fn add(&mut self, component: Component) -> Result<(), EcadError> {
        component.validate()?;
        let upper = component.name.to_ascii_uppercase();
        if self
            .components
            .iter()
            .any(|existing| existing.name.to_ascii_uppercase() == upper)
        {
            return Err(EcadError::InvalidComponent {
                name: component.name,
                reason: "duplicate component designator".to_owned(),
            });
        }
        self.components.push(component);
        Ok(())
    }

    pub fn validate(&self) -> Result<(), EcadError> {
        if self.title.trim().is_empty() {
            return Err(EcadError::InvalidCircuit {
                reason: "circuit title must not be empty".to_owned(),
            });
        }
        if self.components.is_empty() {
            return Err(EcadError::InvalidCircuit {
                reason: "circuit contains no components".to_owned(),
            });
        }
        let mut seen = BTreeSet::new();
        for comp in &self.components {
            comp.validate()?;
            let key = comp.name.to_ascii_uppercase();
            if !seen.insert(key) {
                return Err(EcadError::InvalidComponent {
                    name: comp.name.clone(),
                    reason: "duplicate component designator".to_owned(),
                });
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn has_ground(&self) -> bool {
        self.components
            .iter()
            .any(|c| is_ground_node(&c.node_pos) || is_ground_node(&c.node_neg))
    }

    #[must_use]
    pub fn node_names(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for comp in &self.components {
            let p = normalize_node(&comp.node_pos);
            if p != "0" {
                let _inserted = set.insert(p);
            }
            let n = normalize_node(&comp.node_neg);
            if n != "0" {
                let _inserted = set.insert(n);
            }
        }
        set.into_iter().collect()
    }
}

#[must_use]
pub fn is_ground_node(node: &str) -> bool {
    let trimmed = node.trim();
    trimmed == "0" || trimmed.eq_ignore_ascii_case("gnd")
}

#[must_use]
pub fn normalize_node_str(node: &str) -> &str {
    let trimmed = node.trim();
    if is_ground_node(trimmed) {
        "0"
    } else {
        trimmed
    }
}

#[must_use]
pub fn normalize_node(node: &str) -> String {
    normalize_node_str(node).to_owned()
}

pub fn check_component_units(comp: &Component) -> Result<Quantity, EcadError> {
    let unit = parse_unit(comp.kind.unit_symbol())?;
    let qty = Quantity::from_unit(comp.value, &unit)?;
    let expected = comp.kind.expected_dims();
    if qty.dims != expected {
        return Err(EcadError::InvalidComponent {
            name: comp.name.clone(),
            reason: format!("expected dimension {expected}, got {}", qty.dims),
        });
    }
    Ok(qty)
}

pub fn ohms_law_current(voltage_v: f64, resistance_ohm: f64) -> Result<Quantity, EcadError> {
    let v_unit = parse_unit("V")?;
    let r_unit = parse_unit("Ohm")?;
    let v = Quantity::from_unit(voltage_v, &v_unit)?;
    let r = Quantity::from_unit(resistance_ohm, &r_unit)?;
    if r.base <= 0.0 {
        return Err(EcadError::NonPositiveValue {
            name: "resistance_ohm",
            value: format!("{resistance_ohm}"),
        });
    }
    let current = v.checked_div(r)?;
    if current.dims != Dims::CURRENT {
        return Err(EcadError::InvalidCircuit {
            reason: format!("expected current dims, got {}", current.dims),
        });
    }
    Ok(current)
}

pub fn resistor_power(voltage_drop_v: f64, resistance_ohm: f64) -> Result<Quantity, EcadError> {
    let v_unit = parse_unit("V")?;
    let r_unit = parse_unit("Ohm")?;
    let v = Quantity::from_unit(voltage_drop_v, &v_unit)?;
    let r = Quantity::from_unit(resistance_ohm, &r_unit)?;
    if r.base <= 0.0 {
        return Err(EcadError::NonPositiveValue {
            name: "resistance_ohm",
            value: format!("{resistance_ohm}"),
        });
    }
    let v_sq = v.checked_pow_int(2)?;
    let power = v_sq.checked_div(r)?;
    if power.dims != Dims::POWER {
        return Err(EcadError::InvalidCircuit {
            reason: format!("expected power dims, got {}", power.dims),
        });
    }
    Ok(power)
}
