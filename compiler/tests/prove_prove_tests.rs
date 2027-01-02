use arc_compiler::prove::{
    Interval, ProofConfig, ProofExpr, ProofOutcome, ProveError, Reason, export_lean4,
    issue_certificate, prove_bound, prove_bound_with_report, verify_certificate,
};

fn iv(lo: f64, hi: f64) -> Interval {
    Interval::new(lo, hi).unwrap_or(Interval::ENTIRE)
}

fn turbopump_burst_margin_expr() -> ProofExpr {
    let omega = ProofExpr::var(0);
    let radius = ProofExpr::var(1);
    let rho = ProofExpr::constant(8190.0);
    let sigma_yield = ProofExpr::constant(1.03e9);
    let v_tip_sq = ProofExpr::pow2(omega * radius);
    let hoop_stress = rho * v_tip_sq;
    let safety_factor = sigma_yield / hoop_stress;
    ProofExpr::ge(safety_factor, ProofExpr::constant(1.5))
}

#[test]
fn turbopump_tip_speed_burst_margin_proved_falsified_and_budget_unknown() {
    let expr = turbopump_burst_margin_expr();
    let cfg = ProofConfig::default();

    let safe_box = [iv(2000.0, 2200.0), iv(0.115, 0.120)];
    let safe_report = prove_bound_with_report(&expr, &safe_box, &cfg);
    assert_eq!(safe_report.outcome, ProofOutcome::Proved);
    assert!(safe_report.boxes_checked >= 1);
    assert!(safe_report.min_margin_lo.unwrap_or(-1.0) >= 0.0);

    let overspeed_box = [iv(2200.0, 2900.0), iv(0.115, 0.125)];
    let fail_outcome = prove_bound(&expr, &overspeed_box, &cfg);
    match fail_outcome {
        ProofOutcome::Counterexample(pt) => {
            assert_eq!(pt.len(), 2);
            let p_env: Vec<Interval> = pt.iter().map(|&v| iv(v, v)).collect();
            let margin = expr.eval_interval(&p_env);
            assert!(matches!(margin, Ok(m) if m.hi() < 0.0));
        }
        other => assert_eq!(other, ProofOutcome::Proved),
    }

    let borderline_box = [iv(2000.0, 2700.0), iv(0.105, 0.125)];
    let tiny_budget = ProofConfig {
        max_boxes: 1,
        max_depth: 16,
        min_width: 1e-12,
    };
    let unknown = prove_bound(&expr, &borderline_box, &tiny_budget);
    assert!(matches!(
        unknown,
        ProofOutcome::Unknown(Reason::BoxBudgetExhausted { .. })
    ));
}

#[test]
fn cryo_wall_stress_margin_and_thin_wall_counterexample() {
    let pressure = ProofExpr::var(0);
    let radius = ProofExpr::var(1);
    let wall_t = ProofExpr::var(2);
    let hoop = (pressure * radius) / wall_t;
    let margin = ProofExpr::ge(ProofExpr::constant(120.0e6), hoop);

    let nominal = [iv(2.8e6, 3.2e6), iv(0.148, 0.152), iv(0.0048, 0.0052)];
    assert_eq!(
        prove_bound(&margin, &nominal, &ProofConfig::default()),
        ProofOutcome::Proved
    );

    let thin_defect = [iv(2.8e6, 3.2e6), iv(0.148, 0.152), iv(0.0030, 0.0052)];
    let outcome = prove_bound(&margin, &thin_defect, &ProofConfig::default());
    assert!(matches!(outcome, ProofOutcome::Counterexample(_)));
}

#[test]
fn pcb_voltage_rail_3v3_bounds_and_lean4_export() {
    let v_ref = ProofExpr::var(0);
    let r1 = ProofExpr::var(1);
    let r2 = ProofExpr::var(2);
    let i_load = ProofExpr::var(3);
    let r_trace = ProofExpr::constant(0.025);

    let ratio = ProofExpr::constant(1.0) + (r1 / r2);
    let v_rail = (v_ref * ratio) - (i_load * r_trace);
    let lower_ok = ProofExpr::ge(v_rail.clone(), ProofExpr::constant(3.135));
    let upper_ok = ProofExpr::le(v_rail, ProofExpr::constant(3.465));

    let box_bounds = [
        iv(0.796, 0.804),
        iv(31.2e3, 31.4e3),
        iv(9.95e3, 10.05e3),
        iv(0.05, 1.20),
    ];

    let cfg = ProofConfig::default();
    assert_eq!(
        prove_bound(&lower_ok, &box_bounds, &cfg),
        ProofOutcome::Proved
    );
    assert_eq!(
        prove_bound(&upper_ok, &box_bounds, &cfg),
        ProofOutcome::Proved
    );

    let lean = export_lean4(
        "pcb_rail_3v3_upper",
        &["v_ref", "r1", "r2", "i_load"],
        &upper_ok,
        &box_bounds,
    );
    assert!(
        matches!(lean, Ok(ref s) if s.contains("theorem pcb_rail_3v3_upper") && s.contains("<= (3.465 : Real)"))
    );
    assert!(matches!(
        export_lean4("theorem", &["x"], &ProofExpr::var(0), &[iv(0.0, 1.0)]),
        Err(ProveError::InvalidIdentifier(_))
    ));
    assert!(matches!(
        export_lean4("valid_thm", &["sorry"], &ProofExpr::var(0), &[iv(0.0, 1.0)]),
        Err(ProveError::InvalidIdentifier(_))
    ));
    assert!(matches!(
        export_lean4("valid_thm", &["match"], &ProofExpr::var(0), &[iv(0.0, 1.0)]),
        Err(ProveError::InvalidIdentifier(_))
    ));
}

#[test]
fn verification_certificate_detects_tampering() {
    let expr = turbopump_burst_margin_expr();
    let bounds = [iv(2000.0, 2200.0), iv(0.115, 0.120)];
    let outcome = prove_bound(&expr, &bounds, &ProofConfig::default());
    assert_eq!(outcome, ProofOutcome::Proved);

    let world = *blake3::hash(b"turbopump-world-0.1.0").as_bytes();
    let cert = issue_certificate("turbopump_burst_margin", world, &expr, &bounds, &outcome);
    assert!(verify_certificate(&cert, world, &expr, &bounds).is_ok());

    let mut wrong_world = world;
    if let Some(first) = wrong_world.first_mut() {
        *first ^= 1;
    }
    assert!(matches!(
        verify_certificate(&cert, wrong_world, &expr, &bounds),
        Err(ProveError::WorldDigestMismatch)
    ));

    let changed_bounds = [iv(2000.0, 2250.0), iv(0.115, 0.120)];
    assert!(matches!(
        verify_certificate(&cert, world, &expr, &changed_bounds),
        Err(ProveError::ObligationMismatch)
    ));

    let mut forged = cert;
    if let Some(last) = forged.cert_digest.last_mut() {
        *last ^= 0xaa;
    }
    assert!(matches!(
        verify_certificate(&forged, world, &expr, &bounds),
        Err(ProveError::CertificateMismatch { .. })
    ));
}
