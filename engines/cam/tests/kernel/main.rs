use arc_cam::PartId;
use arc_cam::Stock;
use arc_cam::cnc::{
    AnalyzeParams, Circle, CncError, FanucPost, GougeKind, GrblPost, Hole, IsoPost, PocketParams,
    Region, VerifyProgram, VerifyReport, analyze, offset_ring, pocket_passes, pocket_toolpath,
    point_in_ring, post_fanuc, post_grbl, post_iso, read_moves, signed_area, verify_gcode,
};
use arc_cam::geom::{Point2, Point3};
use arc_cam::{Arc, Move, MoveKind, Toolpath, Turn};

const TOLERANCE: f64 = 1e-9;
const PROGRAM_TOLERANCE: f64 = 1e-3;

fn square(min: f64, max: f64) -> Vec<Point2> {
    vec![
        Point2::new(min, min),
        Point2::new(max, min),
        Point2::new(max, max),
        Point2::new(min, max),
    ]
}

fn pocket() -> Region {
    Region {
        outer: square(-10.0, 10.0),
        holes: Vec::new(),
    }
}

fn holed_pocket() -> Region {
    Region {
        outer: square(-30.0, 30.0),
        holes: vec![Hole::Circle(Circle::new(Point2::new(0.0, 0.0), 6.0))],
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "the kernel test builds the stock id from a literal"
)]
fn stock() -> Stock {
    Stock {
        id: PartId::new("stock").unwrap(),
        footprint: arc_cam::geom::Bounds2::new(Point2::new(-50.0, -50.0), Point2::new(50.0, 50.0)),
        top: 0.0,
        thickness: 20.0,
        material: None,
    }
}

fn params() -> PocketParams {
    PocketParams {
        tool_radius: 2.0,
        stepover: 4.0,
        stepdown: 2.0,
        depth: 4.0,
        top: 0.0,
        clearance: 5.0,
        feed: 600.0,
        plunge_feed: 200.0,
        lead_in: 1.0,
        max_engagement: std::f64::consts::PI,
        cleanup_step: None,
    }
}

#[test]
fn rings_measure_and_offset() {
    let ring = square(0.0, 10.0);
    assert!((signed_area(&ring) - 100.0).abs() < TOLERANCE);
    assert!(point_in_ring(Point2::new(5.0, 5.0), &ring));
    assert!(!point_in_ring(Point2::new(-1.0, 5.0), &ring));

    let inner = offset_ring(&ring, 1.0).unwrap();
    assert!((signed_area(&inner) - 64.0).abs() < TOLERANCE);
    for point in &inner {
        let on_edge = (point.x - 1.0).abs() < TOLERANCE
            || (point.x - 9.0).abs() < TOLERANCE
            || (point.y - 1.0).abs() < TOLERANCE
            || (point.y - 9.0).abs() < TOLERANCE;
        assert!(on_edge, "{point:?}");
    }

    assert!(offset_ring(&ring, 6.0).is_none());
}

#[test]
fn a_region_holds_its_holes() {
    let region = holed_pocket();
    region.validate().unwrap();
    assert!(!region.contains(Point2::new(0.0, 0.0)));
    assert!(region.contains(Point2::new(20.0, 0.0)));
    assert!((region.boundary_distance(Point2::new(20.0, 0.0)) - 10.0).abs() < TOLERANCE);
}

#[test]
fn a_clockwise_outer_ring_is_rejected() {
    let region = Region {
        outer: square(0.0, 10.0).into_iter().rev().collect(),
        holes: Vec::new(),
    };
    assert!(matches!(region.validate(), Err(CncError::Region { .. })));
}

#[test]
fn passes_step_over_until_the_offset_folds() {
    let region = Region {
        outer: square(0.0, 20.0),
        holes: Vec::new(),
    };
    let mut params = params();
    params.tool_radius = 2.0;
    params.stepover = 4.0;
    let passes = pocket_passes(&region, &params).unwrap();
    assert!(passes.len() >= 2);
    let first = passes.first().unwrap();
    let Some(second) = passes.get(1) else {
        panic!("the square has more than one pass");
    };
    assert!((first.offset - 2.0).abs() < TOLERANCE);
    assert!((second.offset - 6.0).abs() < TOLERANCE);
}

#[test]
fn a_stepover_wider_than_the_tool_is_rejected() {
    let mut params = params();
    params.stepover = 5.0;
    assert!(matches!(
        pocket_passes(&pocket(), &params),
        Err(CncError::StepoverTooLarge { .. })
    ));
}

#[test]
fn a_tool_larger_than_the_pocket_has_no_pass() {
    let mut params = params();
    params.tool_radius = 50.0;
    assert_eq!(pocket_passes(&pocket(), &params), Err(CncError::NoPass));
}

#[test]
fn the_kernel_cuts_only_where_the_tool_fits() {
    let region = holed_pocket();
    let params = params();
    let toolpath = pocket_toolpath(
        &region,
        &params,
        PartId::new("tp").unwrap(),
        PartId::new("op").unwrap(),
    )
    .unwrap();
    assert!(!toolpath.moves.is_empty());
    for mov in &toolpath.moves {
        if !mov.kind.is_cut() {
            continue;
        }
        let xy = mov.to.xy();
        assert!(region.contains(xy), "{xy:?}");
        assert!(region.boundary_distance(xy) >= params.tool_radius - TOLERANCE);
    }
}

#[test]
fn the_grbl_post_is_stable_and_posts_a_program() {
    let toolpath = Toolpath {
        id: PartId::new("tp").unwrap(),
        operation: PartId::new("op").unwrap(),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, 5.0), None),
            Move::new(MoveKind::Plunge, Point3::new(0.0, 0.0, -1.0), Some(200.0)),
            Move::new(MoveKind::Feed, Point3::new(10.0, 0.0, -1.0), Some(600.0)),
            Move::new(MoveKind::Retract, Point3::new(10.0, 0.0, 5.0), None),
        ],
    };
    let post = GrblPost {
        spindle_rpm: Some(12000),
        feed: None,
        plunge_feed: None,
    };
    let text = post_grbl(&toolpath, &post).unwrap();
    assert!(text.starts_with("(ARC GRBL)\nG21\nG90\nG17\nG94\nM3 S12000\n"));
    assert!(text.contains("G1 X10.0000 Y0.0000 Z-1.0000 F600.0000"));
    assert!(text.ends_with("M5\nM30\n"));
    assert_eq!(text, post_grbl(&toolpath, &post).unwrap());

    let without_feed = GrblPost {
        spindle_rpm: None,
        feed: None,
        plunge_feed: None,
    };
    let cut = Toolpath {
        id: PartId::new("tp").unwrap(),
        operation: PartId::new("op").unwrap(),
        moves: vec![Move::new(MoveKind::Feed, Point3::new(1.0, 1.0, 0.0), None)],
    };
    assert_eq!(post_grbl(&cut, &without_feed), Err(CncError::MissingFeed));
}

#[expect(
    clippy::unwrap_used,
    reason = "the test helper verifies a program built from literals"
)]
fn verify(gcode: &str) -> arc_cam::cnc::VerifyReport {
    let stock = stock();
    let pocket = pocket();
    verify_gcode(&VerifyProgram {
        gcode,
        stock: &stock,
        pocket: &pocket,
        tool_radius: 1.0,
        rapid_feed: 1000.0,
        z_max: 5.0,
        tolerance: PROGRAM_TOLERANCE,
        fixtures: &[],
    })
    .unwrap()
}

#[test]
fn coverage_and_engagement_read_a_single_pass() {
    let region = pocket();
    let toolpath = Toolpath {
        id: PartId::new("tp").unwrap(),
        operation: PartId::new("op").unwrap(),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, 5.0), None),
            Move::new(MoveKind::Plunge, Point3::new(0.0, 0.0, -1.0), Some(200.0)),
            Move::new(MoveKind::Feed, Point3::new(0.0, 9.0, -1.0), Some(600.0)),
            Move::new(MoveKind::Retract, Point3::new(0.0, 9.0, 5.0), None),
        ],
    };
    let analysis = analyze(
        &region,
        &toolpath,
        &AnalyzeParams {
            tool_radius: 2.0,
            cell: 0.5,
            max_engagement: std::f64::consts::PI,
        },
    )
    .unwrap();
    assert!(analysis.coverage.pocket_area > 0.0);
    assert!(analysis.coverage.machined_area > 0.0);
    assert!(analysis.coverage.uncut_area > 0.0);
    assert!(analysis.coverage.uncut_area < analysis.coverage.pocket_area);
    assert!(!analysis.coverage.patches.is_empty());
    assert!(analysis.engagement.worst > 0.0);
}

#[test]
fn an_arc_is_posted_and_verified_as_an_arc() {
    let toolpath = Toolpath {
        id: PartId::new("tp").unwrap(),
        operation: PartId::new("op").unwrap(),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(5.0, 0.0, 5.0), None),
            Move::new(MoveKind::Plunge, Point3::new(5.0, 0.0, -1.0), Some(200.0)),
            Move::circular(
                MoveKind::Feed,
                Point3::new(-5.0, 0.0, -1.0),
                Some(600.0),
                Arc::new(-5.0, 0.0, Turn::CounterClockwise),
            ),
            Move::new(MoveKind::Retract, Point3::new(-5.0, 0.0, 5.0), None),
        ],
    };
    toolpath.validate().unwrap();
    let post = GrblPost {
        spindle_rpm: Some(12000),
        feed: None,
        plunge_feed: None,
    };
    let text = post_grbl(&toolpath, &post).unwrap();
    assert!(
        text.contains("G3 X-5.0000 Y0.0000 Z-1.0000 I-5.0000 J0.0000 F600.0000"),
        "{text}"
    );
    let report = verify(&text);
    assert_eq!(report.arcs, 1);
    assert!(report.max_arc_radius_error <= PROGRAM_TOLERANCE);
    assert!(report.is_clear(), "{report:?}");
}

#[test]
fn arc_directions_and_r_forms_are_read() {
    for program in [
        "G21 G90\nG2 X8 Y0 I4 J0 F100\n",
        "G21 G90\nG3 X8 Y0 R4 F100\n",
    ] {
        let report = verify(program);
        assert_eq!(report.arcs, 1);
        assert!(report.is_clear(), "{report:?}");
    }
}

#[test]
fn an_arc_with_a_changing_radius_or_a_helix_is_rejected() {
    let stock = stock();
    let pocket = pocket();
    for gcode in [
        "G21 G90\nG3 X12 Y0 I5 J0\n",
        "G21 G90\nG3 X10 Y0 Z-1 I5 J0\n",
    ] {
        let result = verify_gcode(&VerifyProgram {
            gcode,
            stock: &stock,
            pocket: &pocket,
            tool_radius: 1.0,
            rapid_feed: 1000.0,
            z_max: 5.0,
            tolerance: PROGRAM_TOLERANCE,
            fixtures: &[],
        });
        assert!(matches!(result, Err(CncError::Program { .. })));
    }
}

#[test]
fn a_clean_program_has_exact_cycle_time() {
    let report = verify("G21 G90\nG0 X0 Y0 Z5\nG1 X10 Y0 Z5 F600\n");
    assert!(report.is_clear(), "{report:?}");
    assert!((report.cycle_time - 1.3).abs() < 1e-12);
    let again = verify("G21 G90\nG0 X0 Y0 Z5\nG1 X10 Y0 Z5 F600\n");
    assert_eq!(report.cycle_time.to_bits(), again.cycle_time.to_bits());
}

#[test]
fn a_rapid_below_the_top_is_a_gouge_and_a_retract_is_not() {
    let below = verify("G21 G90\nG0 X0 Y0 Z-1\n");
    assert!(
        below
            .gouges
            .iter()
            .any(|g| g.kind == GougeKind::RapidBelowTop)
    );
    let retract = verify("G21 G90\nG0 X0 Y0 Z-5\nG0 Z5\n");
    assert_eq!(retract.gouges.len(), 1);
    assert_eq!(
        retract.gouges.first().unwrap().kind,
        GougeKind::RapidBelowTop
    );
}

#[test]
fn cutting_outside_the_pocket_is_a_gouge() {
    let report = verify("G21 G90\nG1 X50 Y0 Z-1 F100\n");
    assert!(!report.gouges.is_empty());
    assert!(
        report
            .gouges
            .iter()
            .any(|g| matches!(g.kind, GougeKind::TooCloseToWall | GougeKind::OutsidePocket))
    );
}

#[test]
fn leaving_the_stock_is_reported() {
    let report = verify("G21 G90\nG0 X1000 Y0 Z5\n");
    assert!(!report.stock_violations.is_empty());
}

#[test]
fn an_unknown_word_is_rejected_not_ignored() {
    let stock = stock();
    let pocket = pocket();
    let result = verify_gcode(&VerifyProgram {
        gcode: "G21 G90\nG4 P1\n",
        stock: &stock,
        pocket: &pocket,
        tool_radius: 1.0,
        rapid_feed: 1000.0,
        z_max: 5.0,
        tolerance: TOLERANCE,
        fixtures: &[],
    });
    assert!(matches!(result, Err(CncError::Unsupported(_))));
}

#[expect(
    clippy::unwrap_used,
    reason = "the test builds the toolpath ids from literals"
)]
fn golden_toolpath() -> Toolpath {
    Toolpath {
        id: PartId::new("tp").unwrap(),
        operation: PartId::new("op").unwrap(),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, 5.0), None),
            Move::new(MoveKind::Plunge, Point3::new(0.0, 0.0, -1.0), Some(200.0)),
            Move::new(MoveKind::Feed, Point3::new(8.0, 0.0, -1.0), Some(600.0)),
            Move::circular(
                MoveKind::Feed,
                Point3::new(0.0, 8.0, -1.0),
                Some(600.0),
                Arc::new(-8.0, 0.0, Turn::CounterClockwise),
            ),
            Move::new(MoveKind::Feed, Point3::new(0.0, 0.0, -1.0), Some(600.0)),
            Move::new(MoveKind::Retract, Point3::new(0.0, 0.0, 5.0), None),
        ],
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "the test builds the toolpath ids from literals"
)]
fn gouging_toolpath() -> Toolpath {
    Toolpath {
        id: PartId::new("tp").unwrap(),
        operation: PartId::new("op").unwrap(),
        moves: vec![
            Move::new(MoveKind::Rapid, Point3::new(0.0, 0.0, 5.0), None),
            Move::new(MoveKind::Plunge, Point3::new(0.0, 0.0, -1.0), Some(200.0)),
            Move::new(MoveKind::Feed, Point3::new(9.5, 0.0, -1.0), Some(600.0)),
            Move::new(MoveKind::Retract, Point3::new(9.5, 0.0, 5.0), None),
        ],
    }
}

fn grbl_settings() -> GrblPost {
    GrblPost {
        spindle_rpm: Some(12000),
        feed: None,
        plunge_feed: None,
    }
}

fn iso_settings() -> IsoPost {
    IsoPost {
        spindle_rpm: Some(12000),
        feed: None,
        plunge_feed: None,
    }
}

fn fanuc_settings() -> FanucPost {
    FanucPost {
        spindle_rpm: Some(12000),
        feed: None,
        plunge_feed: None,
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "the test posts a program it built from literals"
)]
fn programs(toolpath: &Toolpath) -> Vec<(&'static str, String)> {
    vec![
        ("grbl", post_grbl(toolpath, &grbl_settings()).unwrap()),
        ("iso", post_iso(toolpath, &iso_settings()).unwrap()),
        ("fanuc", post_fanuc(toolpath, &fanuc_settings()).unwrap()),
    ]
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= PROGRAM_TOLERANCE
}

fn canonical(moves: &[Move]) -> Vec<Move> {
    moves
        .iter()
        .map(|mov| {
            let mut mov = *mov;
            if mov.kind == MoveKind::Retract {
                mov.kind = MoveKind::Rapid;
            }
            mov
        })
        .collect()
}

fn assert_moves_match(expected: &[Move], actual: &[Move], label: &str) {
    assert_eq!(expected.len(), actual.len(), "{label}: {actual:?}");
    for (want, got) in expected.iter().zip(actual) {
        assert_eq!(want.kind, got.kind, "{label}");
        assert!(close(want.to.x, got.to.x), "{label}: x {want:?} {got:?}");
        assert!(close(want.to.y, got.to.y), "{label}: y {want:?} {got:?}");
        assert!(close(want.to.z, got.to.z), "{label}: z {want:?} {got:?}");
        assert_eq!(want.feed.is_some(), got.feed.is_some(), "{label}");
        if let (Some(a), Some(b)) = (want.feed, got.feed) {
            assert!(close(a, b), "{label}: feed {a} != {b}");
        }
        assert_eq!(want.arc.is_some(), got.arc.is_some(), "{label}");
        if let (Some(a), Some(b)) = (want.arc, got.arc) {
            assert_eq!(a.turn, b.turn, "{label}");
            assert!(close(a.i, b.i), "{label}: i {a:?} != {b:?}");
            assert!(close(a.j, b.j), "{label}: j {a:?} != {b:?}");
        }
    }
}

fn assert_same_findings(left: &VerifyReport, right: &VerifyReport, label: &str) {
    assert_eq!(left.moves, right.moves, "{label}");
    assert_eq!(left.arcs, right.arcs, "{label}");
    assert_eq!(left.gouges.len(), right.gouges.len(), "{label}");
    for (a, b) in left.gouges.iter().zip(&right.gouges) {
        assert_eq!(a.kind, b.kind, "{label}");
        assert!(close(a.at.x, b.at.x) && close(a.at.y, b.at.y) && close(a.at.z, b.at.z));
        assert!(close(a.clearance, b.clearance), "{label}");
    }
    assert_eq!(left.stock_violations.len(), right.stock_violations.len());
    for (a, b) in left.stock_violations.iter().zip(&right.stock_violations) {
        assert!(close(a.at.x, b.at.x) && close(a.at.y, b.at.y) && close(a.at.z, b.at.z));
    }
    assert!(
        (left.cycle_time - right.cycle_time).abs() <= 1e-9,
        "{label}"
    );
    assert_eq!(left.levels.len(), right.levels.len(), "{label}");
    for (a, b) in left.levels.iter().zip(&right.levels) {
        assert!(close(a.z, b.z), "{label}");
        assert_eq!(a.moves, b.moves, "{label}");
        assert!((a.cut_time - b.cut_time).abs() <= 1e-9, "{label}");
    }
}

#[test]
fn the_iso_post_is_stable_and_modal() {
    let text = post_iso(&golden_toolpath(), &iso_settings()).unwrap();
    assert!(
        text.starts_with(
            "%\nO1001 (ARC ISO POST)\nG21 G90 G17 G94\nM3 S12000\nG0 Z5.\nG1 Z-1. F200.\n"
        ),
        "{text}"
    );
    assert!(text.contains("G3 X0. Y8. I-8. J0."), "{text}");
    assert!(text.ends_with("M5\nM30\n%\n"), "{text}");
    assert_eq!(text, post_iso(&golden_toolpath(), &iso_settings()).unwrap());
}

#[test]
fn the_fanuc_post_is_numbered_and_offset() {
    let text = post_fanuc(&golden_toolpath(), &fanuc_settings()).unwrap();
    assert!(
        text.starts_with(
            "%\nO2002 (ARC FANUC POST)\nN10 G21 G90 G17 G94\nN20 G54\nN30 M3 S12000\nN40 G0 Z5.\n"
        ),
        "{text}"
    );
    assert!(text.contains("N70 G3 X0. Y8. I-8. J0."), "{text}");
    assert!(text.ends_with("N100 M5\nN110 M30\n%\n"), "{text}");
    assert_eq!(
        text,
        post_fanuc(&golden_toolpath(), &fanuc_settings()).unwrap()
    );
}

#[test]
fn every_dialect_round_trips_the_golden_toolpath() {
    let toolpath = golden_toolpath();
    let expected = canonical(&toolpath.moves);
    for (label, program) in programs(&toolpath) {
        let moves = read_moves(&program, PROGRAM_TOLERANCE).unwrap();
        assert_moves_match(&expected, &moves, label);
    }
}

#[test]
fn every_dialect_verifies_the_same() {
    let toolpath = golden_toolpath();
    let mut reports = Vec::new();
    for (label, program) in programs(&toolpath) {
        let report = verify(&program);
        assert!(report.is_clear(), "{label}: {report:?}");
        reports.push((label, report));
    }
    let first = reports.first().unwrap().1.clone();
    for (label, report) in reports.iter().skip(1) {
        assert_same_findings(&first, report, label);
    }
}

#[test]
fn a_gouge_is_caught_in_every_dialect() {
    let toolpath = gouging_toolpath();
    let mut reports = Vec::new();
    for (label, program) in programs(&toolpath) {
        let report = verify(&program);
        assert!(!report.gouges.is_empty(), "{label} caught no gouge");
        reports.push((label, report));
    }
    let first = reports.first().unwrap().1.clone();
    assert!(
        first
            .gouges
            .iter()
            .any(|gouge| gouge.kind == GougeKind::TooCloseToWall),
        "{:?}",
        first.gouges
    );
    for (label, report) in reports.iter().skip(1) {
        assert_same_findings(&first, report, label);
    }
}
