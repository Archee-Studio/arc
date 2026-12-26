use super::{
    ObstacleBox, WireSpec, awg_resistance_ohm_per_m, default_min_bend_r_mm, route_harness,
    route_wire, segment_intersects_box,
};

fn wire(name: &str, gauge_awg: u8, start: [f64; 3], end: [f64; 3], current_a: f64) -> WireSpec {
    WireSpec {
        name: name.to_owned(),
        gauge_awg,
        outer_d_mm: 4.0,
        min_bend_r_mm: 0.0,
        start,
        end,
        current_a,
    }
}

fn blocker() -> ObstacleBox {
    ObstacleBox {
        name: "center_block".to_owned(),
        min: [-10.0, -10.0, -10.0],
        max: [10.0, 10.0, 10.0],
    }
}

#[test]
fn routes_straight_wire_with_service_loop_and_voltage_drop() {
    let spec = wire("power", 18, [0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], 2.0);
    let routed = route_wire(&spec, &[], 2.0).unwrap();
    assert_eq!(routed.waypoints.len(), 2);
    assert!((routed.length_mm - 1100.0).abs() < 1e-6);
    assert!(routed.clearance_ok);
    assert!(routed.bend_ok);
    assert!(routed.min_achieved_bend_r_mm.is_infinite());
    let expected_v = 2.0 * awg_resistance_ohm_per_m(18) * 1.1;
    assert!((routed.voltage_drop_v - expected_v).abs() < 1e-9);
    assert!(routed.voltage_drop_v > 0.04 && routed.voltage_drop_v < 0.05);
}

#[test]
fn avoids_blocking_obstacle_with_clearance_and_bend_radius() {
    let obs = vec![blocker()];
    let spec = wire("signal", 22, [-60.0, 0.0, 0.0], [60.0, 0.0, 0.0], 0.5);
    let routed = route_wire(&spec, &obs, 2.0).unwrap();
    let pad = spec.outer_d_mm * 0.5 + 2.0;
    let lo = [-10.0 - pad, -10.0 - pad, -10.0 - pad];
    let hi = [10.0 + pad, 10.0 + pad, 10.0 + pad];
    assert!(routed.clearance_ok);
    assert!(routed.bend_ok);
    assert!(routed.min_achieved_bend_r_mm >= default_min_bend_r_mm(4.0) - 1e-6);
    assert!(routed.waypoints.len() > 4);
    for seg in routed.waypoints.windows(2) {
        assert!(!segment_intersects_box(seg[0], seg[1], lo, hi));
    }
    assert!(routed.length_mm > 120.0 * 1.1);
}

#[test]
fn route_is_deterministic_across_repeated_runs() {
    let obs = vec![
        blocker(),
        ObstacleBox {
            name: "side_box".to_owned(),
            min: [20.0, -5.0, -20.0],
            max: [35.0, 25.0, 20.0],
        },
    ];
    let spec = wire("bus", 16, [-50.0, 0.0, 0.0], [60.0, 0.0, 0.0], 3.0);
    let a = route_wire(&spec, &obs, 3.0).unwrap();
    let b = route_wire(&spec, &obs, 3.0).unwrap();
    assert_eq!(a, b);
    assert!(a.clearance_ok);
}

#[test]
fn harness_bundle_aggregates_lengths_and_flags() {
    let obs = vec![blocker()];
    let wires = vec![
        wire("w1", 18, [-60.0, 0.0, 0.0], [60.0, 0.0, 0.0], 1.5),
        wire("w2", 20, [0.0, 30.0, 0.0], [100.0, 30.0, 0.0], 0.8),
    ];
    let bundle = route_harness(&wires, &obs, 2.0).unwrap();
    assert_eq!(bundle.wires.len(), 2);
    assert!(bundle.all_clear);
    assert!(bundle.all_bend_ok);
    let sum: f64 = bundle.wires.iter().map(|w| w.length_mm).sum();
    assert!((bundle.total_length_mm - sum).abs() < 1e-9);
}

#[test]
fn flags_tight_bend_radius_when_corridor_is_smaller_than_requested_radius() {
    let obs = vec![blocker()];
    let spec = WireSpec {
        name: "stiff_cable".to_owned(),
        gauge_awg: 10,
        outer_d_mm: 8.0,
        min_bend_r_mm: 40.0,
        start: [-22.0, 0.0, 0.0],
        end: [22.0, 0.0, 0.0],
        current_a: 10.0,
    };
    let routed = route_wire(&spec, &obs, 2.0).unwrap();
    assert!(routed.clearance_ok);
    assert!(!routed.bend_ok);
    assert!(routed.min_achieved_bend_r_mm < 40.0);
}

#[test]
fn rejects_endpoint_inside_obstacle_and_invalid_inputs() {
    let obs = vec![blocker()];
    let inside = wire("bad_start", 18, [0.0, 0.0, 0.0], [50.0, 0.0, 0.0], 1.0);
    assert!(route_wire(&inside, &obs, 2.0).is_err());

    let neg_d = WireSpec {
        outer_d_mm: -1.0,
        ..wire("bad_d", 18, [0.0, 0.0, 0.0], [50.0, 0.0, 0.0], 1.0)
    };
    assert!(route_wire(&neg_d, &[], 2.0).is_err());
}

#[test]
fn awg_resistance_matches_standard_copper_table() {
    let r14 = awg_resistance_ohm_per_m(14);
    let r18 = awg_resistance_ohm_per_m(18);
    let r22 = awg_resistance_ohm_per_m(22);
    assert!((r14 - 0.008286).abs() < 2e-4);
    assert!((r18 - 0.02095).abs() < 5e-4);
    assert!((r22 - 0.05296).abs() < 1e-3);
}
