use arc_cfd::{
    Branch, CfdError, DuctRun, FlowCase, FlowFrom, Mark, Network, Node, NodeFlow, NodePressure,
    idealize_runs, network_of, solve,
};

use crate::support::{STEEL, water};

fn built(spec: &FlowFrom) -> Result<Network, CfdError> {
    network_of(&idealize_runs(&spec.runs, &spec.marks)?.model, spec)
}

#[test]
fn idealized_elbow_matches_hand_written_and_rejects_45_deg() {
    let case = FlowCase {
        id: "FC1".to_owned(),
        pressures: vec![NodePressure {
            node: "outlet".to_owned(),
            pressure_pa: 0.0,
        }],
        flows: vec![NodeFlow {
            node: "inlet".to_owned(),
            flow_kg_s: 3.0,
        }],
        available_head_pa: Some(50_000.0),
        velocity_limit_m_s: None,
        inlet_temperature_c: None,
        ambient_temperature_c: None,
        temperature_limit_c: None,
    };
    let marks = vec![
        Mark {
            name: "inlet".to_owned(),
            at_m: [0.0, 0.0, 0.0],
        },
        Mark {
            name: "outlet".to_owned(),
            at_m: [1.0, 1.0, 0.0],
        },
    ];
    let spec = FlowFrom {
        runs: vec![DuctRun {
            id: "pipe".to_owned(),
            points_m: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            diameter_m: 0.05,
        }],
        marks,
        fluid: water(),
        roughness_m: STEEL,
        flow_cases: vec![case.clone()],
    };
    let network = built(&spec).unwrap_or_else(|e| panic!("{e}"));
    let hand = Network {
        fluid: water(),
        nodes: vec![
            Node {
                id: "inlet".to_owned(),
            },
            Node {
                id: "n1".to_owned(),
            },
            Node {
                id: "outlet".to_owned(),
            },
        ],
        branches: vec![
            Branch {
                id: "pipe_1".to_owned(),
                from_node: "inlet".to_owned(),
                to_node: "n1".to_owned(),
                length_m: 1.0,
                diameter_m: 0.05,
                roughness_m: STEEL,
                fittings: vec!["elbow_90_standard".to_owned()],
                heat: None,
            },
            Branch {
                id: "pipe_2".to_owned(),
                from_node: "n1".to_owned(),
                to_node: "outlet".to_owned(),
                length_m: 1.0,
                diameter_m: 0.05,
                roughness_m: STEEL,
                fittings: Vec::new(),
                heat: None,
            },
        ],
        flow_cases: vec![case.clone()],
        heat_sinks: Vec::new(),
    };
    assert_eq!(network, hand);
    assert_eq!(
        solve(&network, "FC1").unwrap_or_else(|e| panic!("{e}")),
        solve(&hand, "FC1").unwrap_or_else(|e| panic!("{e}"))
    );

    let bent = FlowFrom {
        runs: vec![DuctRun {
            id: "pipe".to_owned(),
            points_m: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 1.0, 0.0]],
            diameter_m: 0.05,
        }],
        marks: vec![
            Mark {
                name: "inlet".to_owned(),
                at_m: [0.0, 0.0, 0.0],
            },
            Mark {
                name: "outlet".to_owned(),
                at_m: [2.0, 1.0, 0.0],
            },
        ],
        fluid: water(),
        roughness_m: STEEL,
        flow_cases: vec![case],
    };
    let error = built(&bent).err().map(|error| error.to_string());
    assert!(
        error
            .as_deref()
            .is_some_and(|text| text.contains("45 degree bend")),
        "{error:?}"
    );
}
