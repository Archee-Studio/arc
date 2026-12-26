use super::{
    BltBlock, Causality, CsrBipartite, EqSpec, EqSystem, Fmi2ModelInfo, StructuralStatus, VarSpec,
    Variability, analyze_csr, analyze_system, export_fmi2_xml,
};

fn mk_var(
    name: &str,
    causality: Causality,
    variability: Variability,
    unit: Option<&str>,
    start: Option<f64>,
) -> VarSpec {
    VarSpec {
        name: name.to_owned(),
        causality,
        variability,
        unit: unit.map(str::to_owned),
        start,
        description: None,
    }
}

fn mk_eq(name: &str, vars: Vec<usize>) -> EqSpec {
    EqSpec {
        name: name.to_owned(),
        vars,
    }
}

fn block_eq_order(blocks: &[BltBlock]) -> Vec<usize> {
    let mut order = Vec::new();
    for block in blocks {
        match block {
            BltBlock::ScalarEq { eq, .. } => order.push(*eq),
            BltBlock::AlgebraicLoop { eqs, .. } => order.extend_from_slice(eqs),
        }
    }
    order
}

#[test]
fn blt_pure_triangular_chain_is_causal() {
    let sys = EqSystem {
        vars: vec![
            mk_var(
                "x0",
                Causality::Local,
                Variability::Continuous,
                Some("m"),
                Some(1.0),
            ),
            mk_var(
                "x1",
                Causality::Local,
                Variability::Continuous,
                Some("m"),
                None,
            ),
            mk_var(
                "x2",
                Causality::Output,
                Variability::Continuous,
                Some("m"),
                None,
            ),
            mk_var(
                "x3",
                Causality::Output,
                Variability::Continuous,
                Some("m/s"),
                None,
            ),
        ],
        eqs: vec![
            mk_eq("e0_depends_on_x1", vec![0, 1]),
            mk_eq("e1_depends_on_x2", vec![1, 2]),
            mk_eq("e2_depends_on_x3", vec![2, 3]),
            mk_eq("e3_base", vec![3]),
        ],
    };
    let res = analyze_system(&sys);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert_eq!(r.status, StructuralStatus::Regular);
        assert_eq!(r.matched_count, 4);
        assert!(r.unmatched_eqs.is_empty());
        assert!(r.unmatched_vars.is_empty());
        assert_eq!(r.blocks.len(), 4);
        assert_eq!(block_eq_order(&r.blocks), vec![3, 2, 1, 0]);
    }
}

#[test]
fn blt_isolates_algebraic_loop_and_tearing_candidates() {
    let sys = EqSystem {
        vars: vec![
            mk_var(
                "u",
                Causality::Output,
                Variability::Continuous,
                Some("m"),
                None,
            ),
            mk_var(
                "a",
                Causality::Local,
                Variability::Continuous,
                Some("Pa"),
                Some(1e5),
            ),
            mk_var(
                "b",
                Causality::Local,
                Variability::Continuous,
                Some("Pa"),
                Some(1e5),
            ),
            mk_var(
                "c",
                Causality::Local,
                Variability::Continuous,
                Some("Pa"),
                Some(1e5),
            ),
            mk_var(
                "y",
                Causality::Output,
                Variability::Continuous,
                Some("kg/s"),
                None,
            ),
        ],
        eqs: vec![
            mk_eq("eq_u", vec![0]),
            mk_eq("eq_a", vec![0, 1, 2, 3]),
            mk_eq("eq_b", vec![1, 2]),
            mk_eq("eq_c", vec![1, 3]),
            mk_eq("eq_y", vec![3, 4]),
        ],
    };
    let res = analyze_system(&sys);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert_eq!(r.status, StructuralStatus::Regular);
        assert_eq!(r.matched_count, 5);
        assert_eq!(r.blocks.len(), 3);
        assert_eq!(
            r.blocks.first(),
            Some(&BltBlock::ScalarEq { eq: 0, var: 0 })
        );
        assert_eq!(r.blocks.get(2), Some(&BltBlock::ScalarEq { eq: 4, var: 4 }));
        if let Some(BltBlock::AlgebraicLoop {
            eqs,
            vars,
            tearing_candidates,
        }) = r.blocks.get(1)
        {
            assert_eq!(eqs, &vec![1, 2, 3]);
            assert_eq!(vars, &vec![1, 2, 3]);
            assert_eq!(tearing_candidates.first().copied(), Some(1));
        } else {
            assert!(matches!(
                r.blocks.get(1),
                Some(BltBlock::AlgebraicLoop { .. })
            ));
        }
    }
}

#[test]
fn blt_detects_under_over_and_hall_singular() {
    let under = EqSystem {
        vars: vec![
            mk_var("x", Causality::Local, Variability::Continuous, None, None),
            mk_var("y", Causality::Local, Variability::Continuous, None, None),
            mk_var("z", Causality::Local, Variability::Continuous, None, None),
        ],
        eqs: vec![mk_eq("e0", vec![0, 1]), mk_eq("e1", vec![1, 2])],
    };
    if let Ok(r) = analyze_system(&under) {
        assert_eq!(r.status, StructuralStatus::UnderConstrained);
        assert_eq!(r.matched_count, 2);
        assert!(r.unmatched_eqs.is_empty());
        assert_eq!(r.unmatched_vars.len(), 1);
    } else {
        assert!(analyze_system(&under).is_ok());
    }

    let over = EqSystem {
        vars: vec![
            mk_var("x", Causality::Local, Variability::Continuous, None, None),
            mk_var("y", Causality::Local, Variability::Continuous, None, None),
        ],
        eqs: vec![
            mk_eq("e0", vec![0]),
            mk_eq("e1", vec![1]),
            mk_eq("e2", vec![0, 1]),
        ],
    };
    if let Ok(r) = analyze_system(&over) {
        assert_eq!(r.status, StructuralStatus::OverConstrained);
        assert_eq!(r.matched_count, 2);
        assert_eq!(r.unmatched_eqs.len(), 1);
        assert!(r.unmatched_vars.is_empty());
    } else {
        assert!(analyze_system(&over).is_ok());
    }

    let singular = EqSystem {
        vars: vec![
            mk_var("x", Causality::Local, Variability::Continuous, None, None),
            mk_var("y", Causality::Local, Variability::Continuous, None, None),
            mk_var("z", Causality::Local, Variability::Continuous, None, None),
        ],
        eqs: vec![
            mk_eq("e0", vec![0]),
            mk_eq("e1", vec![0]),
            mk_eq("e2", vec![1, 2]),
        ],
    };
    if let Ok(r) = analyze_system(&singular) {
        assert_eq!(r.status, StructuralStatus::Singular);
        assert_eq!(r.matched_count, 2);
        assert_eq!(r.unmatched_eqs.len(), 1);
        assert_eq!(r.unmatched_vars.len(), 1);
    } else {
        assert!(analyze_system(&singular).is_ok());
    }
}

#[test]
fn blt_csr_2000_equation_sparse_system() {
    let n: usize = 2000;
    let mut row_offsets: Vec<u32> = Vec::with_capacity(n + 1);
    let mut col_vars: Vec<u32> = Vec::with_capacity(n * 3);
    row_offsets.push(0);
    let mut eq = 0usize;
    while eq < n {
        let mut cols = Vec::with_capacity(4);
        if let Ok(self_v) = u32::try_from(eq) {
            cols.push(self_v);
        }
        let block_start = (eq / 10) * 10;
        let offset = eq % 10;
        if offset < 4 {
            let next_in_cyc = block_start + ((offset + 1) % 4);
            if let Ok(v) = u32::try_from(next_in_cyc) {
                cols.push(v);
            }
        } else if eq > 0
            && let Ok(prev) = u32::try_from(eq - 1)
        {
            cols.push(prev);
        }
        if eq >= 10
            && offset == 5
            && let Ok(cross) = u32::try_from(block_start - 5)
        {
            cols.push(cross);
        }
        cols.sort_unstable();
        cols.dedup();
        col_vars.extend_from_slice(&cols);
        if let Ok(off) = u32::try_from(col_vars.len()) {
            row_offsets.push(off);
        }
        eq += 1;
    }
    let csr = CsrBipartite {
        num_eqs: n,
        num_vars: n,
        row_offsets,
        col_vars,
    };
    let res = analyze_csr(&csr);
    assert!(res.is_ok());
    if let Ok(r) = res {
        assert_eq!(r.status, StructuralStatus::Regular);
        assert_eq!(r.matched_count, n);
        let loop_count = r
            .blocks
            .iter()
            .filter(|b| matches!(b, BltBlock::AlgebraicLoop { .. }))
            .count();
        let scalar_count = r
            .blocks
            .iter()
            .filter(|b| matches!(b, BltBlock::ScalarEq { .. }))
            .count();
        assert_eq!(loop_count, 200);
        assert_eq!(scalar_count, 1200);
    }
}

#[test]
fn fmi2_xml_exports_valid_metadata_and_escapes() {
    let sys = EqSystem {
        vars: vec![
            mk_var(
                "p_supply",
                Causality::Parameter,
                Variability::Fixed,
                Some("Pa"),
                Some(6e5),
            ),
            mk_var(
                "q_in",
                Causality::Input,
                Variability::Continuous,
                Some("m3/s"),
                Some(0.0),
            ),
            mk_var(
                "p_vac<1>",
                Causality::Output,
                Variability::Continuous,
                Some("Pa"),
                Some(5e4),
            ),
            mk_var(
                "dp&loss",
                Causality::Local,
                Variability::Continuous,
                Some("Pa"),
                None,
            ),
        ],
        eqs: vec![],
    };
    let info = Fmi2ModelInfo {
        model_name: "Vacuum Gripper 1".to_owned(),
        guid: "arc-guid-001".to_owned(),
        description: Some("Pneumatic & BLT test".to_owned()),
        generation_tool: "arc-design".to_owned(),
        number_of_event_indicators: 0,
        default_start_time: Some(0.0),
        default_stop_time: Some(2.5),
        default_step_size: Some(0.001),
    };
    let xml = export_fmi2_xml(&sys, &info);
    assert!(xml.is_ok());
    if let Ok(doc) = xml {
        assert!(doc.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(doc.contains("fmiVersion=\"2.0\""));
        assert!(doc.contains("modelIdentifier=\"Vacuum_Gripper_1\""));
        assert!(doc.contains("description=\"Pneumatic &amp; BLT test\""));
        assert!(doc.contains("<Unit name=\"Pa\"/>"));
        assert!(doc.contains("<Unit name=\"m3/s\"/>"));
        assert!(doc.contains("name=\"p_vac&lt;1&gt;\""));
        assert!(doc.contains("name=\"dp&amp;loss\""));
        assert!(doc.contains("initial=\"approx\""));
        assert!(
            doc.contains(
                "<DefaultExperiment startTime=\"0\" stopTime=\"2.5\" stepSize=\"0.001\"/>"
            )
        );
        assert!(doc.contains("<Unknown index=\"3\"/>"));
        assert!(doc.contains("</fmiModelDescription>"));
    }
}
