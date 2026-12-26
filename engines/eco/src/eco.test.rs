use super::{
    ChangeKind, ENGINE, EcoChange, EcoClass, EcoGate, EcoRecord, EcoSignoff, Interchangeability,
    SignoffDecision, SignoffRole, eco_to_markdown, evaluate_eco,
};
use arc_design::{Design, Node, Quantity, Value};

fn change(
    target: &str,
    kind: ChangeKind,
    mass_delta_kg: f64,
    cost_delta_usd: f64,
    docs: u32,
    interchange: Interchangeability,
) -> EcoChange {
    EcoChange {
        target_path: target.to_owned(),
        kind,
        summary: format!("{kind} update on {target}"),
        mass_delta_kg,
        cost_delta_usd,
        affected_docs: docs,
        interchangeability: interchange,
    }
}

fn signoff(role: SignoffRole, reviewer: &str, decision: SignoffDecision) -> EcoSignoff {
    EcoSignoff {
        role,
        reviewer: reviewer.to_owned(),
        decision,
        date: "2026-12-25".to_owned(),
        note: String::new(),
    }
}

fn base_record(changes: Vec<EcoChange>, approvals: Vec<EcoSignoff>) -> EcoRecord {
    EcoRecord {
        eco_id: "ECO-2026-042".to_owned(),
        from_rev: "A".to_owned(),
        to_rev: "B".to_owned(),
        title: "Update frame wall thickness".to_owned(),
        reason: "Improve thermal margin".to_owned(),
        changes,
        approvals,
    }
}

fn num(base: f64) -> Value {
    Value::Number(Quantity::plain(base))
}

#[test]
fn class1_major_requires_full_ccb_and_passes_when_signed() {
    let record = base_record(
        vec![
            change(
                "top.frame",
                ChangeKind::Form,
                0.35,
                14.5,
                2,
                Interchangeability::Breaking,
            ),
            change(
                "top.supply",
                ChangeKind::Supplier,
                0.0,
                -3.5,
                1,
                Interchangeability::DropIn,
            ),
        ],
        vec![
            signoff(
                SignoffRole::Engineering,
                "lead_eng",
                SignoffDecision::Approved,
            ),
            signoff(SignoffRole::Quality, "qa_lead", SignoffDecision::Approved),
            signoff(
                SignoffRole::Manufacturing,
                "mfg_lead",
                SignoffDecision::Approved,
            ),
            signoff(
                SignoffRole::Procurement,
                "buyer_1",
                SignoffDecision::Approved,
            ),
            signoff(
                SignoffRole::Documentation,
                "doc_ctrl",
                SignoffDecision::Approved,
            ),
        ],
    );

    let verdict = evaluate_eco(&record);
    assert_eq!(verdict.class, EcoClass::Class1Major);
    assert_eq!(verdict.interchangeability, Interchangeability::Breaking);
    assert_eq!(verdict.gate, EcoGate::Approved);
    assert!(verdict.missing_approvals.is_empty());
    assert!(verdict.blockers.is_empty());
    assert_eq!(verdict.total_affected_docs, 3);
    assert!((verdict.total_mass_delta_kg - 0.35).abs() < 1e-9);
    assert!((verdict.total_cost_delta_usd - 11.0).abs() < 1e-9);
}

#[test]
fn class2_minor_pending_reports_missing_roles() {
    let record = base_record(
        vec![change(
            "top.bracket",
            ChangeKind::Cost,
            0.0,
            -2.0,
            1,
            Interchangeability::OneWay,
        )],
        vec![signoff(
            SignoffRole::Engineering,
            "lead_eng",
            SignoffDecision::Approved,
        )],
    );

    let verdict = evaluate_eco(&record);
    assert_eq!(verdict.class, EcoClass::Class2Minor);
    assert_eq!(verdict.interchangeability, Interchangeability::OneWay);
    assert_eq!(verdict.gate, EcoGate::PendingSignoff);
    assert_eq!(
        verdict.missing_approvals,
        vec![
            SignoffRole::Quality,
            SignoffRole::Procurement,
            SignoffRole::Documentation,
        ]
    );
}

#[test]
fn administrative_eco_needs_only_documentation_signoff() {
    let record = base_record(
        vec![change(
            "top.title_block",
            ChangeKind::Documentation,
            0.0,
            0.0,
            1,
            Interchangeability::DropIn,
        )],
        vec![signoff(
            SignoffRole::Documentation,
            "doc_ctrl",
            SignoffDecision::Approved,
        )],
    );

    let verdict = evaluate_eco(&record);
    assert_eq!(verdict.class, EcoClass::Administrative);
    assert_eq!(verdict.gate, EcoGate::Approved);
    assert_eq!(verdict.required_approvals, vec![SignoffRole::Documentation]);
}

#[test]
fn rejected_signoff_or_bad_metadata_blocks_eco() {
    let rejected = base_record(
        vec![change(
            "top.link",
            ChangeKind::Fit,
            0.1,
            0.0,
            1,
            Interchangeability::DropIn,
        )],
        vec![signoff(
            SignoffRole::Quality,
            "qa_lead",
            SignoffDecision::Rejected,
        )],
    );
    let verdict = evaluate_eco(&rejected);
    assert_eq!(verdict.gate, EcoGate::Blocked);
    assert_eq!(verdict.rejected_approvals, vec![SignoffRole::Quality]);
    assert!(verdict.missing_approvals.contains(&SignoffRole::Quality));

    let mut bad = base_record(vec![], vec![]);
    bad.to_rev = "A".to_owned();
    let bad_verdict = evaluate_eco(&bad);
    assert_eq!(bad_verdict.gate, EcoGate::Blocked);
    assert!(bad_verdict.blockers.len() >= 2);
}

#[test]
fn markdown_summary_escapes_pipes_and_lists_signoffs() {
    let mut item = change(
        "top.frame",
        ChangeKind::Function,
        -0.2,
        5.0,
        2,
        Interchangeability::OneWay,
    );
    item.summary = "Tighten datum A|B".to_owned();
    let record = base_record(
        vec![item],
        vec![signoff(
            SignoffRole::Engineering,
            "lead_eng",
            SignoffDecision::Approved,
        )],
    );
    let verdict = evaluate_eco(&record);
    let md = eco_to_markdown(&record, &verdict);
    assert!(md.contains("# ECO ECO-2026-042: Update frame wall thickness"));
    assert!(md.contains("Tighten datum A\\|B"));
    assert!(md.contains("| engineering | approved | lead_eng | 2026-12-25 |"));
    assert!(md.contains("| quality | missing | - | - | - |"));
    assert!(md.contains("| Gate | pending_signoff |"));
}

#[test]
fn engine_checks_eco_gate_and_delta_budgets() {
    let ch = Value::Record(vec![
        (
            "target_path".to_owned(),
            Value::Text("top.panel".to_owned()),
        ),
        ("kind".to_owned(), Value::Text("form".to_owned())),
        ("summary".to_owned(), Value::Text("thicken rib".to_owned())),
        ("mass_delta_kg".to_owned(), num(0.6)),
        ("cost_delta_usd".to_owned(), num(4.0)),
        ("affected_docs".to_owned(), num(1.0)),
        (
            "interchangeability".to_owned(),
            Value::Text("drop_in".to_owned()),
        ),
    ]);
    let rec = Value::Record(vec![
        ("eco_id".to_owned(), Value::Text("ECO-9".to_owned())),
        ("from_rev".to_owned(), Value::Text("A".to_owned())),
        ("to_rev".to_owned(), Value::Text("B".to_owned())),
        ("title".to_owned(), Value::Text("Rib update".to_owned())),
        ("reason".to_owned(), Value::Text("stiffness".to_owned())),
        ("changes".to_owned(), Value::List(vec![ch])),
        ("approvals".to_owned(), Value::List(Vec::new())),
    ]);
    let hint_record = Value::Record(vec![
        ("record".to_owned(), rec),
        ("require_approved".to_owned(), Value::Flag(true)),
        ("max_mass_delta_kg".to_owned(), num(0.5)),
        ("max_cost_delta_usd".to_owned(), num(10.0)),
    ]);
    let node = Node::told("top", "top".to_owned(), vec![("eco", hint_record)]);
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

    assert_eq!(ENGINE.hint, "eco");
    assert!(ENGINE.asked(&design));
    let answer = (ENGINE.check)(&design).unwrap();
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "eco_gate" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "missing_approvals" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "max_mass_delta_kg" && !f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "max_cost_delta_usd" && f.pass)
    );
}
