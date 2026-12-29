use std::f64::consts::TAU;

use arc_compiler::solve::egraph_cad::{CadEGraph, CadExpr, ExtractMode};

fn round_um(val: f64) -> i64 {
    let rounded = val.round();
    let abs = rounded.abs();
    let mut rem = abs;
    let mut out: u32 = 0;
    let mut bit: u32 = 1 << 31;
    while bit > 0 {
        let bf = f64::from(bit);
        if rem >= bf {
            out |= bit;
            rem -= bf;
        }
        bit >>= 1;
    }
    let mag = i64::from(out);
    if rounded < 0.0 { -mag } else { mag }
}

#[test]
fn compresses_eight_flange_bolts_to_circular_pattern() {
    let mut eg = CadEGraph::new();
    let bolt = CadExpr::Cut {
        base: Box::new(CadExpr::Prim {
            kind: "hex_bolt".to_owned(),
            dim_a_um: 12_000,
            dim_b_um: 40_000,
        }),
        tool: Box::new(CadExpr::Prim {
            kind: "thread_relief".to_owned(),
            dim_a_um: 10_000,
            dim_b_um: 4_000,
        }),
    };
    let radius = 100_000.0_f64;
    let mut instances = Vec::new();
    for k in 0_u32..8_u32 {
        let angle = TAU * f64::from(k) / 8.0;
        let dx = round_um(radius * angle.cos());
        let dy = round_um(radius * angle.sin());
        instances.push(CadExpr::Translate {
            child: Box::new(bolt.clone()),
            dx_um: dx,
            dy_um: dy,
            dz_um: 0,
        });
    }
    let flat_flange_bolts = CadExpr::Union(instances);
    let root = eg.add_expr(&flat_flange_bolts);
    let (_, before_cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert!(before_cost >= 25);

    let iters = eg.saturate(8);
    assert!(iters >= 1);

    let (best, after_cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert!(after_cost <= 6);
    assert!(before_cost > after_cost * 4);
    assert_eq!(
        best,
        CadExpr::CircularPattern {
            child: Box::new(bolt),
            count: 8,
            radius_um: 100_000,
            start_mdeg: 0,
        }
    );
    let snippet = best.to_arcl_snippet();
    assert!(snippet.contains("circular_pattern("));
    assert!(snippet.contains("100mm"));
}

#[test]
fn compresses_five_collinear_cooling_fins_to_linear_pattern() {
    let mut eg = CadEGraph::new();
    let fin = CadExpr::Prim {
        kind: "cooling_fin".to_owned(),
        dim_a_um: 2_000,
        dim_b_um: 60_000,
    };
    let mut fins = Vec::new();
    for k in 0_i64..5_i64 {
        fins.push(CadExpr::Translate {
            child: Box::new(fin.clone()),
            dx_um: k * 25_000,
            dy_um: 0,
            dz_um: 0,
        });
    }
    let root = eg.add_expr(&CadExpr::Union(fins));
    let (_, before_cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));

    eg.saturate(8);

    let (best, after_cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert!(after_cost < before_cost);
    assert_eq!(
        best,
        CadExpr::LinearPattern {
            child: Box::new(fin),
            count: 5,
            step_x_um: 25_000,
            step_y_um: 0,
        }
    );
    assert!(best.to_arcl_snippet().contains("linear_pattern("));
}

#[test]
fn fuses_nested_translations_and_eliminates_zero_transforms() {
    let mut eg = CadEGraph::new();
    let nozzle = CadExpr::Prim {
        kind: "injector_nozzle".to_owned(),
        dim_a_um: 8_000,
        dim_b_um: 24_000,
    };
    let expr = CadExpr::RotateZ {
        child: Box::new(CadExpr::Translate {
            child: Box::new(CadExpr::Translate {
                child: Box::new(CadExpr::Translate {
                    child: Box::new(nozzle.clone()),
                    dx_um: 0,
                    dy_um: 0,
                    dz_um: 0,
                }),
                dx_um: 12_000,
                dy_um: -5_000,
                dz_um: 3_000,
            }),
            dx_um: 8_000,
            dy_um: 15_000,
            dz_um: 7_000,
        }),
        deg_mdeg: 360_000,
    };
    let root = eg.add_expr(&expr);
    eg.saturate(8);

    let (best, cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(cost, 2);
    assert_eq!(
        best,
        CadExpr::Translate {
            child: Box::new(nozzle),
            dx_um: 20_000,
            dy_um: 10_000,
            dz_um: 10_000,
        }
    );
}

#[test]
fn rewrites_gear_and_bearing_to_iso_semantic_drafting_symbols() {
    let mut eg = CadEGraph::new();
    let gear = CadExpr::Prim {
        kind: "gear_teeth".to_owned(),
        dim_a_um: 84_000,
        dim_b_um: 22_000,
    };
    let bearing = CadExpr::Prim {
        kind: "bearing_30307".to_owned(),
        dim_a_um: 35_000,
        dim_b_um: 80_000,
    };
    let worm = CadExpr::Prim {
        kind: "worm_thread".to_owned(),
        dim_a_um: 28_000,
        dim_b_um: 60_000,
    };
    let bolt = CadExpr::Prim {
        kind: "hex_bolt".to_owned(),
        dim_a_um: 10_000,
        dim_b_um: 30_000,
    };
    let asm = CadExpr::Union(vec![gear.clone(), bearing.clone(), worm.clone(), bolt.clone()]);
    let root = eg.add_expr(&asm);
    eg.saturate(6);

    let (compact, compact_cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(compact_cost, 5);
    assert!(!compact.to_arcl_snippet().contains("draft_symbol("));

    let (draft, draft_cost) = eg
        .extract_best(root, ExtractMode::SemanticDrafting)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(draft_cost, 9);
    assert_eq!(
        draft,
        CadExpr::Union(vec![
            CadExpr::DraftSymbol {
                iso_code: "ISO 2203".to_owned(),
                child: Box::new(gear),
            },
            CadExpr::DraftSymbol {
                iso_code: "ISO 8826".to_owned(),
                child: Box::new(bearing),
            },
            CadExpr::DraftSymbol {
                iso_code: "ISO 2203".to_owned(),
                child: Box::new(worm),
            },
            CadExpr::DraftSymbol {
                iso_code: "ISO 6410-1".to_owned(),
                child: Box::new(bolt),
            },
        ])
    );
    let snippet = draft.to_arcl_snippet();
    assert!(snippet.contains("ISO 2203"));
    assert!(snippet.contains("ISO 8826"));
    assert!(snippet.contains("ISO 6410-1"));
}

#[test]
fn flattens_nested_unions_and_deduplicates_members() {
    let mut eg = CadEGraph::new();
    let a = CadExpr::Prim {
        kind: "rib".to_owned(),
        dim_a_um: 5_000,
        dim_b_um: 20_000,
    };
    let b = CadExpr::Prim {
        kind: "boss".to_owned(),
        dim_a_um: 14_000,
        dim_b_um: 12_000,
    };
    let nested = CadExpr::Union(vec![
        CadExpr::Union(vec![a.clone(), b.clone()]),
        a.clone(),
    ]);
    let root = eg.add_expr(&nested);
    eg.saturate(6);

    let (best, cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(cost, 3);
    assert_eq!(best, CadExpr::Union(vec![a, b]));
}

#[test]
fn discovers_bolt_circle_inside_assembly_with_flange_body() {
    let mut eg = CadEGraph::new();
    let flange = CadExpr::Prim {
        kind: "flange_body".to_owned(),
        dim_a_um: 240_000,
        dim_b_um: 18_000,
    };
    let hole = CadExpr::Prim {
        kind: "bolt_hole".to_owned(),
        dim_a_um: 11_000,
        dim_b_um: 18_000,
    };
    let mut items = vec![flange.clone()];
    for k in 0_u32..6_u32 {
        let a = TAU * f64::from(k) / 6.0;
        items.push(CadExpr::Translate {
            child: Box::new(hole.clone()),
            dx_um: round_um(80_000.0 * a.cos()),
            dy_um: round_um(80_000.0 * a.sin()),
            dz_um: 0,
        });
    }
    let root = eg.add_expr(&CadExpr::Union(items));
    eg.saturate(8);

    let (best, cost) = eg
        .extract_best(root, ExtractMode::CompactParametric)
        .unwrap_or_else(|e| unreachable!("{e}"));
    assert_eq!(cost, 4);
    assert_eq!(
        best,
        CadExpr::Union(vec![
            flange,
            CadExpr::CircularPattern {
                child: Box::new(hole),
                count: 6,
                radius_um: 80_000,
                start_mdeg: 0,
            },
        ])
    );
}

#[test]
fn rebuild_propagates_congruence_closure() {
    let mut eg = CadEGraph::new();
    let a = eg.add_expr(&CadExpr::Prim {
        kind: "pin".to_owned(),
        dim_a_um: 6_000,
        dim_b_um: 20_000,
    });
    let b = eg.add_expr(&CadExpr::Translate {
        child: Box::new(CadExpr::Prim {
            kind: "pin".to_owned(),
            dim_a_um: 6_000,
            dim_b_um: 20_000,
        }),
        dx_um: 0,
        dy_um: 0,
        dz_um: 0,
    });
    let ta = eg.add_expr(&CadExpr::Translate {
        child: Box::new(CadExpr::Prim {
            kind: "pin".to_owned(),
            dim_a_um: 6_000,
            dim_b_um: 20_000,
        }),
        dx_um: 10_000,
        dy_um: 0,
        dz_um: 0,
    });
    let tb = eg.add_node(arc_compiler::solve::egraph_cad::CadENode::Translate {
        child: b,
        dx_um: 10_000,
        dy_um: 0,
        dz_um: 0,
    });
    eg.union(a, b);
    eg.rebuild();
    assert_eq!(eg.find(ta), eg.find(tb));
}
