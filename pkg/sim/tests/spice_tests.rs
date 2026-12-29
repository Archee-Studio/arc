use std::collections::BTreeMap;

use arc_sim::{
    SimError, SpiceAnalysis, SpiceComponent, SpiceMnaSnapshot, SpiceSimSpec, build_ngspice_deck,
    digest_spice_spec, preflight_spice_spec, report_from_mna_snapshot, run_ngspice,
};

fn flight_power_divider_spec(analysis: SpiceAnalysis) -> SpiceSimSpec {
    SpiceSimSpec {
        title: "flight_pcb_divider".to_owned(),
        analysis,
        components: vec![
            SpiceComponent::VoltageSource {
                name: "V1".to_owned(),
                node_pos: "vin".to_owned(),
                node_neg: "GND".to_owned(),
                volts: 28.0,
            },
            SpiceComponent::Resistor {
                name: "R1".to_owned(),
                node_a: "vin".to_owned(),
                node_b: "vout".to_owned(),
                ohms: 4700.0,
                rating_w: Some(0.25),
            },
            SpiceComponent::Resistor {
                name: "R2".to_owned(),
                node_a: "vout".to_owned(),
                node_b: "0".to_owned(),
                ohms: 1000.0,
                rating_w: Some(0.25),
            },
            SpiceComponent::Capacitor {
                name: "C1".to_owned(),
                node_a: "vout".to_owned(),
                node_b: "0".to_owned(),
                farads: 10e-6,
            },
        ],
        max_kcl_residual_a: 1e-9,
        max_node_voltage_v: 32.0,
        max_power_w: Some(0.25),
        probe_nodes: vec!["vout".to_owned()],
    }
}

#[test]
fn preflight_and_deck_generation_for_dc_ac_tran() {
    let dc = flight_power_divider_spec(SpiceAnalysis::DcOp);
    let pf = preflight_spice_spec(&dc);
    assert!(pf.is_ok());
    if let Ok(info) = pf {
        assert!(info.has_ground);
        assert_eq!(info.component_count, 4);
        assert_eq!(info.node_count, 3);
    }
    let d1 = digest_spice_spec(&dc);
    let d2 = digest_spice_spec(&dc);
    assert_eq!(d1, d2);

    let deck_dc = build_ngspice_deck(&dc);
    assert!(deck_dc.is_ok());
    if let Ok(text) = deck_dc {
        assert!(text.contains(".op"));
        assert!(text.contains(".print op v(vout)"));
        assert!(text.contains(".end"));
    }

    let ac = flight_power_divider_spec(SpiceAnalysis::AcSweep {
        points_per_decade: 20,
        start_hz: 10.0,
        stop_hz: 100_000.0,
    });
    let deck_ac = build_ngspice_deck(&ac);
    assert!(deck_ac.is_ok());
    if let Ok(text) = deck_ac {
        assert!(text.contains(".ac dec 20"));
    }

    let tran = flight_power_divider_spec(SpiceAnalysis::Transient {
        step_s: 1e-5,
        stop_s: 5e-3,
    });
    let deck_tran = build_ngspice_deck(&tran);
    assert!(deck_tran.is_ok());
    if let Ok(text) = deck_tran {
        assert!(text.contains(".tran"));
    }
}

#[test]
fn rejects_floating_circuit_and_ingests_mna_snapshot() {
    let mut bad = flight_power_divider_spec(SpiceAnalysis::DcOp);
    bad.components = vec![SpiceComponent::Resistor {
        name: "R1".to_owned(),
        node_a: "a".to_owned(),
        node_b: "b".to_owned(),
        ohms: 100.0,
        rating_w: None,
    }];
    assert!(preflight_spice_spec(&bad).is_err());

    let spec = flight_power_divider_spec(SpiceAnalysis::DcOp);
    let mut voltages = BTreeMap::new();
    let _v1 = voltages.insert("vin".to_owned(), 28.0);
    let _v2 = voltages.insert("vout".to_owned(), 4.912);
    let mut powers = BTreeMap::new();
    let _p1 = powers.insert("R1".to_owned(), 0.113);
    let _p2 = powers.insert("R2".to_owned(), 0.024);
    let snap = SpiceMnaSnapshot {
        node_voltages: voltages,
        source_currents: BTreeMap::new(),
        resistor_powers: powers,
        max_kcl_residual_a: 1e-13,
        overloads: Vec::new(),
    };
    let report = report_from_mna_snapshot(&spec, snap);
    assert!(report.passed);
    assert!(report.violations.is_empty());

    let missing_ng = run_ngspice(&spec, "arc-nonexistent-ngspice-xyz");
    assert!(matches!(
        missing_ng,
        Err(SimError::BackendUnavailable { backend: "ngspice", .. })
    ));
}
