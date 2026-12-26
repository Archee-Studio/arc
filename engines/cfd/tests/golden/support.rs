use arc_cfd::{Branch, FlowCase, Fluid, Network, Node, NodeFlow, NodePressure};

pub(crate) const STEEL: f64 = 4.5e-5;

pub(crate) fn water() -> Fluid {
    Fluid {
        name: "water 20 C".to_owned(),
        density_kg_m3: 998.2,
        viscosity_pa_s: 1.002e-3,
        conductivity_w_mk: None,
        specific_heat_j_kgk: None,
    }
}

pub(crate) fn oil() -> Fluid {
    Fluid {
        name: "oil".to_owned(),
        density_kg_m3: 880.0,
        viscosity_pa_s: 0.1,
        conductivity_w_mk: None,
        specific_heat_j_kgk: None,
    }
}

pub(crate) fn one_pipe(
    fluid: Fluid,
    flow_kg_s: f64,
    fittings: Vec<String>,
    head_pa: Option<f64>,
    velocity_limit: Option<f64>,
) -> Network {
    Network {
        fluid,
        nodes: vec![Node { id: "A".to_owned() }, Node { id: "B".to_owned() }],
        branches: vec![Branch {
            id: "P1".to_owned(),
            from_node: "A".to_owned(),
            to_node: "B".to_owned(),
            length_m: 10.0,
            diameter_m: 0.05,
            roughness_m: STEEL,
            fittings,
            heat: None,
        }],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![NodePressure {
                node: "B".to_owned(),
                pressure_pa: 0.0,
            }],
            flows: vec![NodeFlow {
                node: "A".to_owned(),
                flow_kg_s,
            }],
            available_head_pa: head_pa,
            velocity_limit_m_s: velocity_limit,
            inlet_temperature_c: None,
            ambient_temperature_c: None,
            temperature_limit_c: None,
        }],
        heat_sinks: Vec::new(),
    }
}

pub(crate) fn default_one_pipe() -> Network {
    one_pipe(water(), 3.0, Vec::new(), Some(50_000.0), Some(3.0))
}

pub(crate) fn parallel() -> Network {
    Network {
        fluid: water(),
        nodes: vec![
            Node { id: "A".to_owned() },
            Node { id: "B".to_owned() },
            Node { id: "C".to_owned() },
        ],
        branches: vec![
            Branch {
                id: "FEED".to_owned(),
                from_node: "A".to_owned(),
                to_node: "B".to_owned(),
                length_m: 5.0,
                diameter_m: 0.08,
                roughness_m: STEEL,
                fittings: Vec::new(),
                heat: None,
            },
            Branch {
                id: "WIDE".to_owned(),
                from_node: "B".to_owned(),
                to_node: "C".to_owned(),
                length_m: 20.0,
                diameter_m: 0.05,
                roughness_m: 0.0,
                fittings: Vec::new(),
                heat: None,
            },
            Branch {
                id: "THIN".to_owned(),
                from_node: "B".to_owned(),
                to_node: "C".to_owned(),
                length_m: 20.0,
                diameter_m: 0.03,
                roughness_m: 0.0,
                fittings: Vec::new(),
                heat: None,
            },
        ],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![
                NodePressure {
                    node: "A".to_owned(),
                    pressure_pa: 40_000.0,
                },
                NodePressure {
                    node: "C".to_owned(),
                    pressure_pa: 0.0,
                },
            ],
            flows: Vec::new(),
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: None,
            ambient_temperature_c: None,
            temperature_limit_c: None,
        }],
        heat_sinks: Vec::new(),
    }
}

pub(crate) fn assert_rel(actual: f64, expected: f64, rel: f64, label: &str) {
    let tol = rel * expected.abs().max(1e-12);
    assert!(
        (actual - expected).abs() <= tol,
        "{label}: actual={actual} expected={expected} rel={rel}"
    );
}
