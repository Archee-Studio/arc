use arc_cam::PartId;
use arc_cam::Toolpath;
use arc_cam::cnc::{
    AnalyzeParams, Circle, CncError, GougeKind, GrblPost, Hole, PocketParams, Region,
    VerifyProgram, VerifyReport, analyze, pocket_passes, pocket_toolpath, post_grbl,
    rough_toolpath, verify_gcode,
};
use arc_cam::geom::{Bounds2, Point2};
use arc_cam::{Fixture, FixtureBlock, FixtureKind, Stock};

const TOLERANCE: f64 = 1e-6;
const POST_TOLERANCE: f64 = 2e-3;

#[expect(
    clippy::unwrap_used,
    reason = "the proof builds ids from non-empty literals"
)]
fn id(value: &str) -> PartId {
    PartId::new(value).unwrap()
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point2> {
    vec![
        Point2::new(x0, y0),
        Point2::new(x1, y0),
        Point2::new(x1, y1),
        Point2::new(x0, y1),
    ]
}

fn stock() -> Stock {
    Stock {
        id: id("stock"),
        footprint: Bounds2::new(Point2::new(-60.0, -60.0), Point2::new(60.0, 60.0)),
        top: 0.0,
        thickness: 20.0,
        material: Some("mild steel".to_string()),
    }
}

fn region_with_boss(radius: f64) -> Region {
    Region {
        outer: rectangle(-50.0, -40.0, 50.0, 40.0),
        holes: vec![Hole::Circle(Circle::new(Point2::new(0.0, 0.0), radius))],
    }
}

fn params() -> PocketParams {
    PocketParams {
        tool_radius: 2.0,
        stepover: 3.0,
        stepdown: 2.0,
        depth: 6.0,
        top: 0.0,
        clearance: 5.0,
        feed: 600.0,
        plunge_feed: 200.0,
        lead_in: 1.0,
        max_engagement: std::f64::consts::PI,
        cleanup_step: None,
    }
}

fn post() -> GrblPost {
    GrblPost {
        spindle_rpm: Some(12000),
        feed: None,
        plunge_feed: None,
    }
}

fn program(region: &Region) -> Result<(Toolpath, String), CncError> {
    let toolpath = pocket_toolpath(region, &params(), id("tp"), id("op"))?;
    let text = post_grbl(&toolpath, &post())?;
    Ok((toolpath, text))
}

fn rough(region: &Region) -> Result<(Toolpath, String), CncError> {
    let toolpath = rough_toolpath(region, &params(), id("tp"), id("op"))?;
    let text = post_grbl(&toolpath, &post())?;
    Ok((toolpath, text))
}

fn analysis_params() -> AnalyzeParams {
    AnalyzeParams {
        tool_radius: params().tool_radius,
        cell: params().tool_radius / 4.0,
        max_engagement: params().max_engagement,
    }
}

fn report(region: &Region, text: &str) -> Result<VerifyReport, CncError> {
    report_with(region, text, &[])
}

fn report_with(
    region: &Region,
    text: &str,
    fixtures: &[Fixture],
) -> Result<VerifyReport, CncError> {
    let stock = stock();
    verify_gcode(&VerifyProgram {
        gcode: text,
        stock: &stock,
        pocket: region,
        tool_radius: params().tool_radius,
        rapid_feed: 3000.0,
        z_max: params().top + params().clearance,
        tolerance: POST_TOLERANCE,
        fixtures,
    })
}

fn check_kernel(region: &Region, toolpath: &Toolpath) {
    let stock = stock();
    for mov in &toolpath.moves {
        if mov.kind.is_cut() {
            let xy = mov.to.xy();
            assert!(region.contains(xy), "{xy:?}");
            assert!(region.boundary_distance(xy) >= params().tool_radius - TOLERANCE);
        }
        assert!(stock.footprint.contains(mov.to.xy(), 0.0), "{:?}", mov.to);
        assert!(mov.to.z >= stock.bottom() - TOLERANCE);
        assert!(mov.to.z <= params().top + params().clearance + TOLERANCE);
        if mov.kind.is_rapid() {
            assert!(
                mov.to.z >= params().top,
                "rapid below the top: {:?}",
                mov.to
            );
        }
    }
}

fn check_report(report: &VerifyReport) {
    let stock = stock();
    assert!(report.is_clear(), "{report:?}");
    assert!(report.gouges.is_empty());
    assert!(report.stock_violations.is_empty());
    assert!(report.arcs > 0, "the proof posts no arcs");
    assert!(report.max_arc_radius_error <= POST_TOLERANCE);
    assert!(report.min.x >= stock.footprint.min.x - TOLERANCE);
    assert!(report.max.x <= stock.footprint.max.x + TOLERANCE);
    assert_eq!(report.levels.len(), 3);
    let mut level_time = 0.0;
    for level in &report.levels {
        assert!(level.is_clear(), "level {}: {level:?}", level.z);
        assert!(level.moves > 0);
        level_time += level.cut_time;
    }
    assert!((level_time - report.cut_time).abs() <= 1e-9);
}

#[expect(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "the proof is a test body built from literals and prints its time"
)]
fn prove(region: &Region) {
    let (before_path, before_text) = rough(region).unwrap();
    let (after_path, after_text) = program(region).unwrap();
    assert!(!before_path.moves.is_empty());
    check_kernel(region, &before_path);
    check_kernel(region, &after_path);

    let before = analyze(region, &before_path, &analysis_params()).unwrap();
    let after = analyze(region, &after_path, &analysis_params()).unwrap();
    assert!(after.coverage.uncut_area <= before.coverage.uncut_area + 1e-9);
    assert!(
        after.coverage.uncut_area <= 200.0,
        "uncut {:.1} mm2",
        after.coverage.uncut_area
    );

    let before_report = report(region, &before_text).unwrap();
    let first = report(region, &after_text).unwrap();
    assert!(before_report.is_clear(), "{before_report:?}");
    check_report(&first);

    let (_, again) = program(region).unwrap();
    assert_eq!(after_text, again);
    let second = report(region, &again).unwrap();
    assert_eq!(first.cycle_time.to_bits(), second.cycle_time.to_bits());
    assert!(first.cycle_time > 0.0);
    assert!(first.cut_time > 0.0);
    assert!(first.rapid_time > 0.0);
    assert!(first.cycle_time >= before_report.cycle_time);

    let vise = |bounds: Bounds2| Fixture {
        id: id("vise"),
        kind: FixtureKind::Vise,
        blocks: vec![FixtureBlock {
            name: "fixed jaw".to_string(),
            bounds,
            top: 10.0,
        }],
        clearance: 1.0,
    };
    let at_edge = vise(Bounds2::new(
        Point2::new(60.0, -60.0),
        Point2::new(75.0, 60.0),
    ));
    let clean = report_with(region, &after_text, std::slice::from_ref(&at_edge)).unwrap();
    assert!(
        clean.is_clear(),
        "a vise outside the stock edge gouged: {clean:?}"
    );
    let in_path = vise(Bounds2::new(
        Point2::new(30.0, -10.0),
        Point2::new(40.0, 10.0),
    ));
    let refused = report_with(region, &after_text, std::slice::from_ref(&in_path)).unwrap();
    assert!(!refused.is_clear(), "a vise in the path was accepted");
    let hit = refused
        .gouges
        .iter()
        .find(|g| g.kind == GougeKind::Fixture)
        .unwrap();
    assert_eq!(hit.fixture, Some(id("vise")));
    println!(
        "uncut {:.3} -> {:.3} mm2 ({} -> {} patches); engagement worst {:.3} -> {:.3} rad, over {:.3} rad {} -> {} moves; cycle {:.3} -> {:.3} s over {} -> {} moves",
        before.coverage.uncut_area,
        after.coverage.uncut_area,
        before.coverage.patches.len(),
        after.coverage.patches.len(),
        before.engagement.worst,
        after.engagement.worst,
        params().max_engagement,
        before.engagement.over_allowance,
        after.engagement.over_allowance,
        before_report.cycle_time,
        first.cycle_time,
        before_path.moves.len(),
        after_path.moves.len(),
    );
}

#[test]
fn pockets_with_an_island_and_a_circular_boss_are_cut_cleanly() {
    for radius in [10.0, 15.0] {
        prove(&region_with_boss(radius));
    }
}

#[test]
fn the_cleanup_trade_off() {
    for radius in [10.0, 15.0] {
        let region = region_with_boss(radius);
        let (rough_path, rough_text) = rough(&region).unwrap();
        let rough_analysis = analyze(&region, &rough_path, &analysis_params()).unwrap();
        let rough_report = report(&region, &rough_text).unwrap();
        println!(
            "boss {radius}: rough uncut {:.1} mm2, cycle {:.1} s, {} moves",
            rough_analysis.coverage.uncut_area,
            rough_report.cycle_time,
            rough_path.moves.len()
        );
        for step in [None, Some(3.6), Some(2.6), Some(2.0)] {
            let mut params = params();
            params.cleanup_step = step;
            let toolpath = pocket_toolpath(&region, &params, id("tp"), id("op")).unwrap();
            let text = post_grbl(&toolpath, &post()).unwrap();
            let analysis = analyze(&region, &toolpath, &analysis_params()).unwrap();
            let verified = report(&region, &text).unwrap();
            assert!(verified.is_clear());
            println!(
                "  step {}: uncut {:.1} mm2, cycle {:.1} s ({:+.1}%), {} moves, worst {:.3} rad",
                step.unwrap_or_else(|| arc_cam::cnc::finish_step(&params)),
                analysis.coverage.uncut_area,
                verified.cycle_time,
                (verified.cycle_time / rough_report.cycle_time - 1.0) * 100.0,
                toolpath.moves.len(),
                analysis.engagement.worst
            );
        }
    }
}

#[test]
fn the_passes_step_down_and_over() {
    let passes = pocket_passes(&region_with_boss(10.0), &params()).unwrap();
    assert!(passes.len() >= 12, "{} passes", passes.len());
    let mut levels: Vec<f64> = Vec::new();
    for pass in &passes {
        if !levels.iter().any(|z| (*z - pass.z).abs() < TOLERANCE) {
            levels.push(pass.z);
        }
    }
    assert_eq!(levels.len(), 3);
    let mut previous: Option<&arc_cam::cnc::PocketPass> = None;
    for pass in &passes {
        if let Some(before) = previous
            && (before.z - pass.z).abs() < TOLERANCE
        {
            assert!((pass.offset - before.offset - params().stepover).abs() < TOLERANCE);
        }
        previous = Some(pass);
    }
}

#[test]
fn rings_cross_checks_closing_edges_and_validate_rejects_nan() {
    let outer = rectangle(0.0, 0.0, 20.0, 20.0);
    let crossing_closing_edge = vec![
        Point2::new(10.0, 10.0),
        Point2::new(25.0, 5.0),
        Point2::new(10.0, 5.0),
    ];
    let bad_region = Region {
        outer: outer.clone(),
        holes: vec![Hole::Ring(crossing_closing_edge)],
    };
    assert!(bad_region.validate().is_err());

    let nan_region = Region {
        outer: vec![
            Point2::new(0.0, 0.0),
            Point2::new(f64::NAN, 0.0),
            Point2::new(10.0, 10.0),
        ],
        holes: vec![],
    };
    assert!(nan_region.validate().is_err());

    let crossing = arc_cam::cnc::geom::rings_cross(
        &outer,
        &[
            Point2::new(5.0, 10.0),
            Point2::new(15.0, 10.0),
            Point2::new(-5.0, 10.0),
        ],
    );
    assert!(crossing);
}

#[test]
fn gcode_parser_rejects_non_finite_and_negative_g_codes() {
    let stock = Stock {
        id: id("stock"),
        footprint: Bounds2::new(Point2::new(-20.0, -20.0), Point2::new(20.0, 20.0)),
        top: 0.0,
        thickness: 10.0,
        material: None,
    };
    let region = Region {
        outer: rectangle(-10.0, -10.0, 10.0, 10.0),
        holes: vec![],
    };
    for bad in [
        "G0 XNaN Y0 Z5\nM30\n",
        "G1 X1 Y0 FInf\nM30\n",
        "G-1 X0 Y0\nM30\n",
    ] {
        let res = verify_gcode(&VerifyProgram {
            gcode: bad,
            stock: &stock,
            pocket: &region,
            tool_radius: 1.0,
            rapid_feed: 1000.0,
            z_max: 10.0,
            tolerance: 1e-3,
            fixtures: &[],
        });
        assert!(res.is_err(), "expected error for: {bad}");
    }
}

#[test]
fn analysis_marks_tool_disc_straddling_grid_origin() {
    let region = Region {
        outer: rectangle(0.0, 0.0, 20.0, 20.0),
        holes: vec![],
    };
    let tp = Toolpath {
        id: id("tp"),
        operation: id("op"),
        moves: vec![
            arc_cam::Move::new(
                arc_cam::MoveKind::Rapid,
                arc_cam::geom::Point3::new(-0.5, 5.0, 5.0),
                None,
            ),
            arc_cam::Move::new(
                arc_cam::MoveKind::Plunge,
                arc_cam::geom::Point3::new(-0.5, 5.0, -1.0),
                Some(100.0),
            ),
            arc_cam::Move::new(
                arc_cam::MoveKind::Feed,
                arc_cam::geom::Point3::new(-0.5, 15.0, -1.0),
                Some(300.0),
            ),
        ],
    };
    let out = analyze(
        &region,
        &tp,
        &AnalyzeParams {
            tool_radius: 2.0,
            cell: 0.5,
            max_engagement: std::f64::consts::PI,
        },
    )
    .unwrap();
    assert!(
        out.coverage.machined_area > 0.0,
        "expected boundary-straddling tool disc to cut inside pocket"
    );
}
