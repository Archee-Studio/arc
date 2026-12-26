use arc_cam::CamError;
use arc_cam::PartId;
use arc_cam::geom::{Bounds2, Point2, Point3};
use arc_cam::{Arc, Move, MoveKind, Toolpath, Turn};
use arc_cam::{Operation, OperationKind, Part, PartKind, Setup, Stock, Tool, ToolKind};

#[expect(
    clippy::unwrap_used,
    reason = "the contract test builds ids from non-empty literals"
)]
fn id(value: &str) -> PartId {
    PartId::new(value).unwrap()
}

fn square() -> Bounds2 {
    Bounds2::new(Point2::new(0.0, 0.0), Point2::new(100.0, 80.0))
}

fn part_texts() -> [&'static str; 6] {
    [
        r#"{"kind":"stock","data":{"id":"stock-1","footprint":{"min":{"x":0.0,"y":0.0},"max":{"x":100.0,"y":80.0}},"top":0.0,"thickness":20.0}}"#,
        r#"{"kind":"setup","data":{"id":"setup-1","stock":"stock-1","work_offset":{"x":0.0,"y":0.0,"z":0.0},"clearance":10.0,"retract":5.0}}"#,
        r#"{"kind":"tool","data":{"id":"tool-1","number":1,"kind":"flat_end_mill","diameter":6.0,"spindle_rpm":12000,"feed":600.0,"plunge_feed":200.0}}"#,
        r#"{"kind":"operation","data":{"id":"op-1","kind":"pocket","tool":"tool-1","depth":5.0,"stepdown":2.0,"stepover":3.0,"feed":600.0,"spindle_rpm":12000}}"#,
        r#"{"kind":"toolpath","data":{"id":"tp-1","operation":"op-1","moves":[{"kind":"rapid","to":{"x":0.0,"y":0.0,"z":5.0}},{"kind":"plunge","to":{"x":10.0,"y":10.0,"z":-2.0},"feed":200.0}]}}"#,
        r#"{"kind":"fixture","data":{"id":"vise-1","kind":"vise","blocks":[{"name":"fixed jaw","bounds":{"min":{"x":60.0,"y":-60.0},"max":{"x":75.0,"y":60.0}},"top":10.0}],"clearance":1.0}}"#,
    ]
}

#[test]
fn every_part_kind_round_trips_and_validates() {
    let expected = [
        PartKind::Stock,
        PartKind::Setup,
        PartKind::Tool,
        PartKind::Operation,
        PartKind::Toolpath,
        PartKind::Fixture,
    ];
    for (text, kind) in part_texts().into_iter().zip(expected) {
        let part: Part = serde_json::from_str(text).unwrap();
        assert_eq!(part.kind(), kind);
        part.validate().unwrap();
        let encoded = serde_json::to_string(&part).unwrap();
        let decoded: Part = serde_json::from_str(&encoded).unwrap();
        assert_eq!(part, decoded);
        assert_eq!(serde_json::to_string(&decoded).unwrap(), encoded);
    }
}

#[test]
fn an_unstated_fact_is_none_and_stays_off_the_wire() {
    let stock = Stock {
        id: id("s"),
        footprint: square(),
        top: 0.0,
        thickness: 10.0,
        material: None,
    };
    let encoded = serde_json::to_string(&stock).unwrap();
    assert!(!encoded.contains("material"), "{encoded}");
    let decoded: Stock = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.material, None);
}

#[test]
fn unknown_fields_and_kinds_are_rejected() {
    let extra = r#"{"kind":"stock","data":{"id":"s","footprint":{"min":{"x":0,"y":0},"max":{"x":1,"y":1}},"top":0,"thickness":1,"extra":1}}"#;
    assert!(serde_json::from_str::<Part>(extra).is_err());
    let unknown = r#"{"kind":"fixture","data":{}}"#;
    assert!(serde_json::from_str::<Part>(unknown).is_err());
}

#[test]
fn an_empty_part_id_is_rejected_at_the_edge() {
    let empty = r#"{"kind":"tool","data":{"id":"  ","number":1,"kind":"drill","diameter":1.0}}"#;
    assert!(serde_json::from_str::<Part>(empty).is_err());
    assert_eq!(PartId::new(""), Err(CamError::EmptyId));
}

#[test]
fn validation_holds_each_range() {
    let stock = Stock {
        id: id("s"),
        footprint: square(),
        top: 0.0,
        thickness: 0.0,
        material: None,
    };
    assert!(matches!(
        Part::Stock(stock).validate(),
        Err(CamError::NotPositive { .. })
    ));

    let inverted = Stock {
        id: id("s"),
        footprint: Bounds2::new(Point2::new(10.0, 0.0), Point2::new(0.0, 10.0)),
        top: 0.0,
        thickness: 5.0,
        material: None,
    };
    assert_eq!(
        Part::Stock(inverted).validate(),
        Err(CamError::StockEnvelope)
    );

    let setup = Setup {
        id: id("setup"),
        stock: id("s"),
        work_offset: Point3::new(0.0, 0.0, 0.0),
        clearance: 1.0,
        retract: 5.0,
        fixture: None,
    };
    assert!(matches!(
        Part::Setup(setup).validate(),
        Err(CamError::ClearanceBelowRetract { .. })
    ));

    let tool = Tool {
        id: id("t"),
        number: 1,
        kind: ToolKind::Drill,
        diameter: 0.0,
        flute_length: None,
        reach: None,
        spindle_rpm: None,
        feed: None,
        plunge_feed: None,
    };
    assert!(matches!(
        Part::Tool(tool).validate(),
        Err(CamError::NotPositive { .. })
    ));

    let operation = Operation {
        id: id("op"),
        kind: OperationKind::Contour,
        tool: id("t"),
        depth: -1.0,
        stepdown: None,
        stepover: None,
        feed: None,
        spindle_rpm: None,
    };
    assert!(matches!(
        Part::Operation(operation).validate(),
        Err(CamError::NotPositive { .. })
    ));
}

#[test]
fn an_arc_move_round_trips_and_checks_its_radius() {
    let toolpath = Toolpath {
        id: id("tp"),
        operation: id("op"),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, -1.0), None),
            Move::circular(
                MoveKind::Feed,
                Point3::new(10.0, 0.0, -1.0),
                Some(600.0),
                Arc::new(5.0, 0.0, Turn::CounterClockwise),
            ),
        ],
    };
    toolpath.validate().unwrap();
    let text = serde_json::to_string(&toolpath).unwrap();
    let back: Toolpath = serde_json::from_str(&text).unwrap();
    assert_eq!(toolpath, back);

    let changing = Toolpath {
        id: id("tp"),
        operation: id("op"),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, -1.0), None),
            Move::circular(
                MoveKind::Feed,
                Point3::new(12.0, 0.0, -1.0),
                Some(600.0),
                Arc::new(5.0, 0.0, Turn::CounterClockwise),
            ),
        ],
    };
    assert!(matches!(
        changing.validate(),
        Err(CamError::ArcRadius { .. })
    ));

    let helical = Toolpath {
        id: id("tp"),
        operation: id("op"),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, 5.0), None),
            Move::circular(
                MoveKind::Feed,
                Point3::new(10.0, 0.0, -1.0),
                Some(600.0),
                Arc::new(5.0, 0.0, Turn::CounterClockwise),
            ),
        ],
    };
    assert_eq!(helical.validate(), Err(CamError::ArcNotPlanar));
}

#[test]
fn a_cutting_move_needs_a_feed_and_a_finite_point() {
    let without_feed = Toolpath {
        id: id("tp"),
        operation: id("op"),
        moves: vec![Move::new(MoveKind::Feed, Point3::new(1.0, 1.0, -1.0), None)],
    };
    assert_eq!(without_feed.validate(), Err(CamError::MissingFeed));

    let non_finite = Toolpath {
        id: id("tp"),
        operation: id("op"),
        moves: vec![Move::new(
            MoveKind::Rapid,
            Point3::new(f64::NAN, 0.0, 0.0),
            None,
        )],
    };
    assert_eq!(non_finite.validate(), Err(CamError::NonFiniteMove));
}
