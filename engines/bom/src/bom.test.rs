use super::{BomError, BomItem, ENGINE, SupplyKind, bom_to_csv, rollup_bom};
use arc_design::{Design, Node, Quantity, Value};

struct ItemSpec {
    qty: u64,
    mass: f64,
    cost: f64,
    lead: u32,
    supply: SupplyKind,
    suppliers: u32,
}

fn make_item(code: &str, rev: &str, spec: ItemSpec, children: Vec<BomItem>) -> BomItem {
    BomItem {
        part_code: code.to_owned(),
        revision: rev.to_owned(),
        description: format!("item {code}"),
        quantity: spec.qty,
        unit_mass_kg: spec.mass,
        unit_cost_usd: spec.cost,
        lead_time_days: spec.lead,
        supply: spec.supply,
        supplier_count: spec.suppliers,
        material: "Al-6061".to_owned(),
        children,
    }
}

fn num(base: f64) -> Value {
    Value::Number(Quantity::plain(base))
}

#[test]
fn rollup_aggregates_shared_parts_with_multipliers() {
    let fastener = make_item(
        "F-100",
        "A",
        ItemSpec {
            qty: 4,
            mass: 0.02,
            cost: 0.50,
            lead: 3,
            supply: SupplyKind::Stock,
            suppliers: 3,
        },
        vec![],
    );
    let bracket = make_item(
        "M-200",
        "B",
        ItemSpec {
            qty: 2,
            mass: 1.5,
            cost: 25.0,
            lead: 10,
            supply: SupplyKind::Make,
            suppliers: 1,
        },
        vec![fastener],
    );
    let sensor = make_item(
        "E-300",
        "A",
        ItemSpec {
            qty: 1,
            mass: 0.3,
            cost: 120.0,
            lead: 21,
            supply: SupplyKind::Buy,
            suppliers: 1,
        },
        vec![],
    );
    let top = make_item(
        "A-001",
        "C",
        ItemSpec {
            qty: 1,
            mass: 0.5,
            cost: 10.0,
            lead: 2,
            supply: SupplyKind::Make,
            suppliers: 1,
        },
        vec![
            bracket,
            sensor,
            make_item(
                "F-100",
                "A",
                ItemSpec {
                    qty: 2,
                    mass: 0.02,
                    cost: 0.50,
                    lead: 5,
                    supply: SupplyKind::Stock,
                    suppliers: 2,
                },
                vec![],
            ),
        ],
    );

    let summary = rollup_bom(&[top]).unwrap();
    assert_eq!(summary.unique_parts, 4);
    assert_eq!(summary.total_instances, 1 + 2 + 1 + 10);
    assert_eq!(summary.make_count, 2);
    assert_eq!(summary.buy_count, 1);
    assert_eq!(summary.stock_count, 1);
    assert_eq!(summary.single_source_items, vec!["E-300".to_owned()]);
    assert_eq!(summary.critical_path_days, 23);

    let codes: Vec<&str> = summary
        .lines
        .iter()
        .map(|line| line.part_code.as_str())
        .collect();
    assert_eq!(codes, vec!["A-001", "E-300", "F-100", "M-200"]);

    let f_line = summary
        .lines
        .iter()
        .find(|line| line.part_code == "F-100")
        .unwrap();
    assert_eq!(f_line.total_quantity, 10);
    assert_eq!(f_line.max_depth, 2);
    assert_eq!(f_line.occurrences, 2);
    assert_eq!(f_line.lead_time_days, 5);
    assert_eq!(f_line.supplier_count, 2);

    let expected_mass = 0.5 + 3.0 + 0.3 + 0.2;
    assert!((summary.total_mass_kg - expected_mass).abs() < 1e-9);
    let expected_cost = 10.0 + 50.0 + 120.0 + 5.0;
    assert!((summary.total_cost_usd - expected_cost).abs() < 1e-9);
}

#[test]
fn rollup_allows_diamond_reuse_without_cycle_error() {
    let leaf = make_item(
        "C-10",
        "A",
        ItemSpec {
            qty: 3,
            mass: 0.1,
            cost: 2.0,
            lead: 4,
            supply: SupplyKind::Buy,
            suppliers: 2,
        },
        vec![],
    );
    let left = make_item(
        "S-1",
        "A",
        ItemSpec {
            qty: 2,
            mass: 1.0,
            cost: 10.0,
            lead: 6,
            supply: SupplyKind::Make,
            suppliers: 1,
        },
        vec![leaf.clone()],
    );
    let right = make_item(
        "S-2",
        "A",
        ItemSpec {
            qty: 1,
            mass: 1.0,
            cost: 12.0,
            lead: 8,
            supply: SupplyKind::Make,
            suppliers: 1,
        },
        vec![leaf],
    );

    let summary = rollup_bom(&[left, right]).unwrap();
    let leaf_line = summary
        .lines
        .iter()
        .find(|line| line.part_code == "C-10")
        .unwrap();
    assert_eq!(leaf_line.total_quantity, 9);
    assert_eq!(summary.critical_path_days, 12);
    assert!(summary.single_source_items.is_empty());
}

#[test]
fn rollup_detects_direct_and_indirect_cycles() {
    let unit_make = || ItemSpec {
        qty: 1,
        mass: 1.0,
        cost: 1.0,
        lead: 1,
        supply: SupplyKind::Make,
        suppliers: 1,
    };
    let self_ref = make_item(
        "A-1",
        "A",
        unit_make(),
        vec![make_item("A-1", "A", unit_make(), vec![])],
    );
    assert!(
        matches!(rollup_bom(&[self_ref]), Err(BomError::Cycle(chain)) if chain == "A-1 -> A-1")
    );

    let deep = make_item(
        "A",
        "1",
        unit_make(),
        vec![make_item(
            "B",
            "1",
            unit_make(),
            vec![make_item("A", "1", unit_make(), vec![])],
        )],
    );
    assert!(matches!(rollup_bom(&[deep]), Err(BomError::Cycle(chain)) if chain == "A -> B -> A"));
}

#[test]
fn rollup_rejects_invalid_inputs_and_revision_conflicts() {
    let empty_code = make_item(
        "  ",
        "A",
        ItemSpec {
            qty: 1,
            mass: 1.0,
            cost: 1.0,
            lead: 1,
            supply: SupplyKind::Buy,
            suppliers: 2,
        },
        vec![],
    );
    assert_eq!(rollup_bom(&[empty_code]), Err(BomError::EmptyPartCode));

    let zero_qty = make_item(
        "Z-1",
        "A",
        ItemSpec {
            qty: 0,
            mass: 1.0,
            cost: 1.0,
            lead: 1,
            supply: SupplyKind::Buy,
            suppliers: 2,
        },
        vec![],
    );
    assert_eq!(
        rollup_bom(&[zero_qty]),
        Err(BomError::ZeroQuantity("Z-1".to_owned()))
    );

    let neg_cost = make_item(
        "N-1",
        "A",
        ItemSpec {
            qty: 1,
            mass: 1.0,
            cost: -5.0,
            lead: 1,
            supply: SupplyKind::Buy,
            suppliers: 2,
        },
        vec![],
    );
    assert!(matches!(
        rollup_bom(&[neg_cost]),
        Err(BomError::InvalidNumber {
            field: "unit_cost_usd",
            ..
        })
    ));

    let r1 = make_item(
        "DUP",
        "A",
        ItemSpec {
            qty: 1,
            mass: 1.0,
            cost: 2.0,
            lead: 1,
            supply: SupplyKind::Buy,
            suppliers: 2,
        },
        vec![],
    );
    let r2 = make_item(
        "DUP",
        "B",
        ItemSpec {
            qty: 1,
            mass: 1.0,
            cost: 2.0,
            lead: 1,
            supply: SupplyKind::Buy,
            suppliers: 2,
        },
        vec![],
    );
    assert!(matches!(
        rollup_bom(&[r1, r2]),
        Err(BomError::ConflictingRevision { .. })
    ));
}

#[test]
fn csv_exporter_escapes_rfc4180_fields() {
    let mut item = make_item(
        "P-9",
        "A",
        ItemSpec {
            qty: 2,
            mass: 0.25,
            cost: 12.5,
            lead: 7,
            supply: SupplyKind::Buy,
            suppliers: 1,
        },
        vec![],
    );
    item.description = "Plate, \"anodized\"\nrev A".to_owned();
    item.material = "6061, T6".to_owned();

    let summary = rollup_bom(&[item]).unwrap();
    let csv = bom_to_csv(&summary);
    let mut parts = csv.split("\r\n");
    assert_eq!(
        parts.next(),
        Some(
            "part_code,revision,description,supply,material,total_quantity,unit_mass_kg,extended_mass_kg,unit_cost_usd,extended_cost_usd,lead_time_days,supplier_count,max_depth,occurrences,single_source_risk"
        )
    );
    assert!(csv.contains("\"Plate, \"\"anodized\"\"\nrev A\""));
    assert!(csv.contains("\"6061, T6\""));
    assert!(csv.ends_with(",true\r\n"));
}

#[test]
fn engine_evaluates_declared_bom_policies() {
    let item = Value::Record(vec![
        ("part_code".to_owned(), Value::Text("E-10".to_owned())),
        ("revision".to_owned(), Value::Text("A".to_owned())),
        (
            "description".to_owned(),
            Value::Text("controller".to_owned()),
        ),
        ("quantity".to_owned(), num(2.0)),
        ("unit_mass_kg".to_owned(), num(0.8)),
        ("unit_cost_usd".to_owned(), num(90.0)),
        ("lead_time_days".to_owned(), num(18.0)),
        ("supply".to_owned(), Value::Text("buy".to_owned())),
        ("supplier_count".to_owned(), num(1.0)),
        ("material".to_owned(), Value::Text("FR-4".to_owned())),
    ]);
    let record = Value::Record(vec![
        ("items".to_owned(), Value::List(vec![item])),
        ("mass_budget_kg".to_owned(), num(2.0)),
        ("cost_budget_usd".to_owned(), num(150.0)),
        ("max_lead_time_days".to_owned(), num(14.0)),
        ("allow_single_source".to_owned(), Value::Flag(false)),
    ]);
    let node = Node::told("top", "top".to_owned(), vec![("bom", record)]);
    let design = Design {
        arc: "0.1.0".to_owned(),
        file: "test.arcl".to_owned(),
        root: node,
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    };

    assert_eq!(ENGINE.hint, "bom");
    assert!(ENGINE.asked(&design));
    let answer = (ENGINE.check)(&design).unwrap();
    assert_eq!(answer.findings.len(), 4);
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "mass_budget_kg" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "cost_budget_usd" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "max_lead_time_days" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "single_source_policy" && !f.pass)
    );
    assert!(!answer.pass());
}
