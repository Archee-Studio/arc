use arc_design::{
    FitClass, FitLimits, Library, Quantity, StackTerm, Value, design, fit_limits, mate_fit,
    stack_1d,
};

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "actual={actual} expected={expected}"
    );
}

#[test]
fn iso286_bounds_for_key_sizes_and_pairs() {
    let k6_40 = fit_limits(40.0, "k6").unwrap();
    close(k6_40.lower_mm, 0.002);
    close(k6_40.upper_mm, 0.018);
    close(k6_40.min_mm(40.0), 40.002);
    close(k6_40.max_mm(40.0), 40.018);
    close(k6_40.span_mm(), 0.016);

    let h7_85 = fit_limits(85.0, "H7").unwrap();
    close(h7_85.lower_mm, 0.0);
    close(h7_85.upper_mm, 0.035);
    close(h7_85.min_mm(85.0), 85.0);
    close(h7_85.max_mm(85.0), 85.035);

    let pair_120 = mate_fit(120.0, "H7", 120.0, "h6").unwrap();
    close(pair_120.min_clearance_mm, 0.0);
    close(pair_120.max_clearance_mm, 0.057);
    assert_eq!(pair_120.kind, FitClass::Clearance);

    let clearance_50 = mate_fit(50.0, "H7", 50.0, "g6").unwrap();
    close(clearance_50.min_clearance_mm, 0.009);
    close(clearance_50.max_clearance_mm, 0.050);
    assert_eq!(clearance_50.kind, FitClass::Clearance);

    let interference_50 = mate_fit(50.0, "H7", 50.0, "p6").unwrap();
    close(interference_50.min_clearance_mm, -0.042);
    close(interference_50.max_clearance_mm, -0.001);
    assert_eq!(interference_50.kind, FitClass::Interference);

    let transition_50 = mate_fit(50.0, "H7", 50.0, "k6").unwrap();
    close(transition_50.min_clearance_mm, -0.018);
    close(transition_50.max_clearance_mm, 0.023);
    assert_eq!(transition_50.kind, FitClass::Transition);
}

#[test]
fn evaluated_design_keeps_nominal_size_and_exposes_fit_limits() {
    let source = concat!(
        "arc 0.1.0\n",
        "part sleeve {\n",
        "  stem = cylinder { d = fit(40 mm, \"k6\"), length = 50 mm }\n",
        "  bore = cylinder { d = fit(85 mm, \"H7\"), length = 50 mm, cut = true }\n",
        "  join bore in stem.end\n",
        "}\n",
    );
    let library = Library::load("sleeve.arcl", &|_| Some(source.to_owned())).unwrap();
    let (built, _) = design(&library, None).unwrap();
    let stem_node = built
        .root
        .nodes
        .iter()
        .find(|node| node.name == "stem")
        .unwrap();
    let stem_d = stem_node.fact("d").and_then(Value::number).unwrap();
    close(stem_d.base, 40.0);
    let stem_limits = stem_d.fit_limits().unwrap();
    close(stem_limits.lower_mm, 0.002);
    close(stem_limits.upper_mm, 0.018);

    let bore_node = built
        .root
        .nodes
        .iter()
        .find(|node| node.name == "bore")
        .unwrap();
    let bore_d = bore_node.fact("d").and_then(Value::number).unwrap();
    close(bore_d.base, 85.0);
    let bore_limits = bore_d.fit_limits().unwrap();
    close(bore_limits.lower_mm, 0.0);
    close(bore_limits.upper_mm, 0.035);

    let plain_len = Quantity::length(40.0);
    assert_eq!(plain_len.fit_limits(), None);
}

#[test]
fn tolerance_stack_catches_nominal_zero_clash_that_seizes() {
    let bore = Quantity {
        fit: Some("H7".to_owned()),
        ..Quantity::length(50.0)
    };
    let pin = Quantity {
        fit: Some("k6".to_owned()),
        ..Quantity::length(50.0)
    };
    let shim_gap = FitLimits {
        lower_mm: -0.02,
        upper_mm: 0.02,
    };
    let stack = stack_1d(&[
        StackTerm::add(bore.base, bore.fit_limits().unwrap()),
        StackTerm::sub(pin.base, pin.fit_limits().unwrap()),
        StackTerm::add(0.0, shim_gap),
    ]);
    close(stack.nominal_mm, 0.0);
    close(stack.mean_mm, 0.0025);
    close(stack.min_mm, -0.038);
    close(stack.max_mm, 0.043);
    let rss_half = (0.0125_f64.powi(2) + 0.008_f64.powi(2) + 0.02_f64.powi(2)).sqrt();
    close(stack.rss_min_mm, 0.0025 - rss_half);
    close(stack.rss_max_mm, 0.0025 + rss_half);
    assert!(stack.min_mm < 0.0);
    assert!(stack.rss_min_mm < 0.0);
    assert!(stack.rss_min_mm > stack.min_mm);
}
