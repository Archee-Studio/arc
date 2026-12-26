use arc_design::{Design, Node, Quantity, Value};

use super::{
    BimClashKind, BimClashScope, BimElement, BimLayer, BimModel, BimStorey, ENGINE,
    audit_bim_model, audit_lod, detect_bim_clashes, is_valid_ifc_guid, rollup_qto,
};

fn guid_for(tag: usize) -> String {
    format!("0{tag:021}")
}

fn approx(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "expected {a} within {tol} of {b}");
}

fn base_model(elements: Vec<BimElement>) -> BimModel {
    BimModel {
        project_guid: guid_for(1),
        project_name: "Tower A".to_owned(),
        site_guid: guid_for(2),
        site_name: "North Plot".to_owned(),
        building_guid: guid_for(3),
        building_name: "Main Block".to_owned(),
        storeys: vec![
            BimStorey {
                guid: guid_for(10),
                name: "L1".to_owned(),
                elevation_m: 0.0,
            },
            BimStorey {
                guid: guid_for(11),
                name: "L2".to_owned(),
                elevation_m: 4.0,
            },
        ],
        elements,
    }
}

fn make_el(
    id: usize,
    layer: BimLayer,
    lod: u16,
    storey: &str,
    bbox: [f64; 6],
    vol: f64,
    area: f64,
) -> BimElement {
    BimElement {
        guid: guid_for(id),
        name: format!("el_{id}"),
        ifc_class: "IfcBuildingElementProxy".to_owned(),
        layer,
        lod,
        storey: storey.to_owned(),
        bbox,
        volume_m3: vol,
        area_m2: area,
    }
}

#[test]
fn ifc_guid_validation() {
    assert!(is_valid_ifc_guid("0YvctVUKr0kugbFTf53O9L"));
    assert!(is_valid_ifc_guid("3$9_azAZ0123456789_$ab"));
    assert!(!is_valid_ifc_guid("short"));
    assert!(!is_valid_ifc_guid("0YvctVUKr0kugbFTf53O9!"));
    assert!(!is_valid_ifc_guid("0YvctVUKr0kugbFTf53O9LL"));
}

#[test]
fn model_audit_catches_orphans_duplicates_and_bad_lod() {
    let mut model = base_model(vec![
        make_el(
            100,
            BimLayer::Structure,
            300,
            "L1",
            [0.0, 0.0, 0.0, 100.0, 100.0, 100.0],
            1.0,
            6.0,
        ),
        make_el(
            100,
            BimLayer::Mechanical,
            600,
            "L9",
            [10.0, 0.0, 0.0, 5.0, 10.0, 10.0],
            0.5,
            2.0,
        ),
    ]);
    model.project_guid = "bad-guid".to_owned();
    let audit = audit_bim_model(&model);
    assert!(!audit.valid_hierarchy);
    assert_eq!(audit.invalid_guids, vec!["bad-guid".to_owned()]);
    assert_eq!(audit.duplicate_guids, vec![guid_for(100)]);
    assert_eq!(audit.orphan_elements, vec![guid_for(100)]);
    assert_eq!(audit.invalid_bboxes, vec![guid_for(100)]);
    assert_eq!(audit.invalid_lods, vec![guid_for(100)]);
}

#[test]
fn clash_detector_finds_hard_and_clearance_cross_discipline_only() {
    let model = base_model(vec![
        make_el(
            100,
            BimLayer::Structure,
            300,
            "L1",
            [0.0, 0.0, 0.0, 1000.0, 500.0, 400.0],
            0.2,
            2.2,
        ),
        make_el(
            101,
            BimLayer::Mechanical,
            300,
            "L1",
            [800.0, 100.0, 100.0, 1400.0, 300.0, 300.0],
            0.024,
            0.56,
        ),
        make_el(
            102,
            BimLayer::Structure,
            300,
            "L1",
            [100.0, 0.0, 0.0, 500.0, 500.0, 400.0],
            0.08,
            1.1,
        ),
        make_el(
            103,
            BimLayer::Plumbing,
            300,
            "L1",
            [1020.0, 100.0, 100.0, 1200.0, 300.0, 300.0],
            0.008,
            0.24,
        ),
    ]);

    let hard = detect_bim_clashes(&model, 0.0);
    assert_eq!(hard.len(), 2);
    let beam_duct = hard
        .iter()
        .find(|c| c.guid_a == guid_for(100) && c.guid_b == guid_for(101));
    assert!(beam_duct.is_some());
    if let Some(c) = beam_duct {
        assert_eq!(c.kind, BimClashKind::Hard);
        assert_eq!(c.scope, BimClashScope::MepVsStructure);
        approx(c.penetration_mm, 200.0, 1e-9);
        approx(c.clash_volume_mm3, 8_000_000.0, 1e-6);
        approx(c.clash_volume_m3, 0.008, 1e-12);
    }

    let with_clearance = detect_bim_clashes(&model, 30.0);
    let beam_pipe = with_clearance
        .iter()
        .find(|c| c.guid_a == guid_for(100) && c.guid_b == guid_for(103));
    assert!(beam_pipe.is_some());
    if let Some(c) = beam_pipe {
        assert_eq!(c.kind, BimClashKind::Clearance);
        assert_eq!(c.scope, BimClashScope::MepVsStructure);
        let [ox, ..] = c.overlap_mm;
        approx(ox, 10.0, 1e-9);
    }
}

#[test]
fn clash_detector_handles_5000_elements_cleanly() {
    let mut elements = Vec::with_capacity(5000);
    for i in 0..5000usize {
        let x = f64::from(u32::try_from(i).unwrap_or(0)) * 500.0;
        let layer = if i % 2 == 0 {
            BimLayer::Structure
        } else {
            BimLayer::Mechanical
        };
        let x0 = if i == 4999 { 50.0 } else { x };
        elements.push(make_el(
            1000 + i,
            layer,
            300,
            "L1",
            [x0, 0.0, 0.0, x0 + 200.0, 200.0, 200.0],
            0.008,
            0.24,
        ));
    }
    let model = base_model(elements);
    let clashes = detect_bim_clashes(&model, 0.0);
    assert_eq!(clashes.len(), 1);
    if let Some(first) = clashes.first() {
        assert_eq!(first.guid_a, guid_for(1000));
        assert_eq!(first.guid_b, guid_for(5999));
        approx(first.penetration_mm, 150.0, 1e-9);
    }
}

#[test]
fn qto_rollup_and_lod_audit() {
    let model = base_model(vec![
        make_el(
            200,
            BimLayer::Structure,
            300,
            "L1",
            [0.0, 0.0, 0.0, 100.0, 100.0, 100.0],
            1.5,
            10.0,
        ),
        make_el(
            201,
            BimLayer::Structure,
            350,
            "L2",
            [0.0, 0.0, 4000.0, 100.0, 100.0, 4100.0],
            2.5,
            14.0,
        ),
        make_el(
            202,
            BimLayer::Fire,
            200,
            "L1",
            [0.0, 0.0, 0.0, 50.0, 50.0, 50.0],
            0.25,
            1.0,
        ),
    ]);
    let qto = rollup_qto(&model);
    assert_eq!(qto.total.element_count, 3);
    approx(qto.total.total_volume_m3, 4.25, 1e-9);
    approx(qto.total.total_area_m2, 25.0, 1e-9);
    let struct_row = qto.by_layer.get(&BimLayer::Structure);
    assert!(struct_row.is_some());
    if let Some(row) = struct_row {
        assert_eq!(row.element_count, 2);
        approx(row.total_volume_m3, 4.0, 1e-9);
    }
    let l1 = qto.by_storey.get("L1");
    assert!(l1.is_some());
    if let Some(row) = l1 {
        assert_eq!(row.element_count, 2);
    }

    let lod = audit_lod(&model, 300).ok();
    assert!(lod.is_some());
    if let Some(res) = lod {
        assert!(!res.pass);
        assert_eq!(res.compliant_elements, 2);
        assert_eq!(res.below_target.len(), 1);
        approx(res.compliance_ratio, 2.0 / 3.0, 1e-9);
    }
    assert!(audit_lod(&model, 600).is_err());
}

fn num(v: f64) -> Value {
    Value::Number(Quantity {
        base: v,
        dims: [0; 5],
        unit: None,
        fit: None,
        worked: false,
    })
}

fn design_with(root: Node) -> Design {
    Design {
        arc: "0.1.0".to_owned(),
        file: "test.arc".to_owned(),
        root,
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    }
}

fn rec(fields: Vec<(&str, Value)>) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

#[test]
fn engine_audits_bim_fact_on_design_node() {
    let el_val = |id: usize, layer: &str, lod: f64, bbox: [f64; 6]| {
        rec(vec![
            ("guid", Value::Text(guid_for(id))),
            ("name", Value::Text(format!("el_{id}"))),
            ("ifc_class", Value::Text("IfcFlowSegment".to_owned())),
            ("layer", Value::Text(layer.to_owned())),
            ("lod", num(lod)),
            ("storey", Value::Text("L1".to_owned())),
            ("bbox", Value::List(bbox.into_iter().map(num).collect())),
            ("volume_m3", num(0.5)),
            ("area_m2", num(3.0)),
        ])
    };
    let model_val = rec(vec![
        ("project_guid", Value::Text(guid_for(1))),
        ("project_name", Value::Text("Demo".to_owned())),
        ("site_guid", Value::Text(guid_for(2))),
        ("site_name", Value::Text("Plot".to_owned())),
        ("building_guid", Value::Text(guid_for(3))),
        ("building_name", Value::Text("B1".to_owned())),
        (
            "storeys",
            Value::List(vec![rec(vec![
                ("guid", Value::Text(guid_for(10))),
                ("name", Value::Text("L1".to_owned())),
                ("elevation_m", num(0.0)),
            ])]),
        ),
        (
            "elements",
            Value::List(vec![
                el_val(50, "structure", 300.0, [0.0, 0.0, 0.0, 500.0, 500.0, 500.0]),
                el_val(
                    51,
                    "mechanical",
                    200.0,
                    [400.0, 0.0, 0.0, 800.0, 200.0, 200.0],
                ),
            ]),
        ),
    ]);
    let bim_fact = rec(vec![
        ("model", model_val),
        ("clearance_m", num(0.0)),
        ("target_lod", num(300.0)),
        ("max_clashes", num(0.0)),
    ]);
    let root = Node::told("site", "campus".to_owned(), vec![("bim", bim_fact)]);
    let design = design_with(root);
    assert_eq!(ENGINE.hint, "bim");
    assert!(ENGINE.asked(&design));
    let answer = (ENGINE.check)(&design).ok();
    assert!(answer.is_some());
    if let Some(ans) = answer {
        assert_eq!(ans.findings.len(), 3);
        let failed: Vec<&str> = ans
            .findings
            .iter()
            .filter(|f| !f.pass)
            .map(|f| f.check.as_str())
            .collect();
        assert_eq!(failed, vec!["bim_clashes", "bim_lod"]);
    }
}
