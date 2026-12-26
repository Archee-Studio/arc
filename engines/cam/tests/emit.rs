use std::fs;
use std::path::Path;

use arc_cam::cnc::geom::{Circle, Hole, Region};
use arc_cam::cnc::pocket::PocketParams;
use arc_cam::geom::Point2;
use arc_cam::{
    BottomForm, CatalogueRef, DepthRef, ENGINE, Hand, HoleForm, Lead, Placement, PlanFeature,
    PlanOp, PocketCheck, ShopLimits, StepKind, StockEnvelope, Tables, TapMethod, ThreadInput,
    ToolpathError, Workingstep, check_stock_against_shop, default_target, gcode, plan,
    plan_feature, verify, verify_all, verify_pocket,
};
use arc_design::{Library, design};
use proptest::prelude::{ProptestConfig, prop_assert, proptest};

fn host_stock() -> StockEnvelope {
    StockEnvelope {
        part: "host".to_owned(),
        x_min: 0.0,
        x_max: 40.0,
        y_min: 0.0,
        y_max: 40.0,
        top: 40.0,
        thickness: 40.0,
        exit_clearance: 0.0,
    }
}

#[expect(clippy::unwrap_used, reason = "test fixture helper")]
fn plan_tapped() -> (Vec<Workingstep>, StockEnvelope) {
    let text = include_str!("fixtures/tapped.arcl");
    let library = Library::load("host.arcl", &|_| Some(text.to_owned())).unwrap();
    let (design, _) = design(&library, None).unwrap();
    let stock = host_stock();
    let target = default_target().unwrap();
    let tables = Tables::shipped().unwrap();
    let steps = plan(&design.root, &stock, &target, tables).unwrap();
    (steps, stock)
}

#[test]
fn record_to_toolpath() {
    let (steps, stock) = plan_tapped();
    let target = default_target().unwrap();
    let kinds: Vec<StepKind> = steps.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        vec![StepKind::Drill, StepKind::Chamfer, StepKind::Tap]
    );
    assert!((steps[0].depth - 26.453_738_6).abs() < 1e-6);
    assert_eq!(steps[2].pitch, Some(1.5));
    verify(&steps, &stock, &target).unwrap();
    let program = gcode(&steps, &stock, &target);
    assert!(program.contains("G84 Z17.500000 R42.000000 F300.000000"));
    assert!(program.contains("M29 S200"));
    assert!(program.contains("G43 H1 Z46.000000"));
    assert!(program.ends_with("M30\n"));

    let mut reversed = steps.clone();
    reversed.reverse();
    let err = verify(&reversed, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("start with drill"), "{err}");

    let mut deep_steps = steps;
    deep_steps[0].depth = 32.0;
    let mut thin_stock = stock;
    thin_stock.thickness = 31.0;
    let err = verify(&deep_steps, &thin_stock, &target).unwrap_err();
    assert!(err.to_string().contains("exceeds the stock depth"), "{err}");
}

#[test]
fn emitter_does_not_import_verify() {
    let emit_src =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/emit.rs")).unwrap();
    assert!(!emit_src.contains("crate::verify"));
    assert!(!emit_src.contains("verify("));
}

#[test]
fn verifier_catches_every_safety_violation() {
    let (steps, stock) = plan_tapped();
    let target = default_target().unwrap();

    assert!(verify(&[], &stock, &target).is_err());

    let mut bad_plane = target.clone();
    bad_plane.clearance = 1.0;
    bad_plane.retract = 2.0;
    let err = verify(&steps, &stock, &bad_plane).unwrap_err();
    assert!(err.to_string().contains("safety plane"), "{err}");

    let mut short_reach = steps.clone();
    short_reach[0].depth = 36.0;
    let err = verify(&short_reach, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("reach"), "{err}");

    let mut fast_feed = steps.clone();
    fast_feed[0].feed = target.max_feed + 10.0;
    let err = verify(&fast_feed, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("feed or spindle"), "{err}");

    let mut bad_pitch = steps.clone();
    bad_pitch[2].feed = 123.0;
    let err = verify(&bad_pitch, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("thread pitch"), "{err}");

    let mut bottomed = steps.clone();
    bottomed[2].depth = bottomed[2].before.pilot_depth + 1.0;
    let err = verify(&bottomed, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("bottom in the pilot"), "{err}");

    let mut off_edge = steps.clone();
    off_edge[0].x = 2.0;
    let err = verify(&off_edge, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("side envelope"), "{err}");

    let mut non_finite = steps;
    non_finite[0].x = f64::NAN;
    let err = verify(&non_finite, &stock, &target).unwrap_err();
    assert!(err.to_string().contains("non-finite"), "{err}");
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x6361_6d31),
        ..ProptestConfig::default()
    })]

    #[test]
    fn planned_steps_satisfy_positivity_and_stock_bounds(
        x in 10.0_f64..30.0,
        y in 10.0_f64..30.0,
        top in 35.0_f64..60.0,
        thickness in 36.0_f64..50.0,
        chamfer_size in 0.2_f64..1.5,
        full_depth in 8.0_f64..18.0,
    ) {
        let tables = Tables::shipped().unwrap();
        let target = default_target().unwrap();
        let stock = StockEnvelope {
            part: "host".to_owned(),
            x_min: 0.0,
            x_max: 40.0,
            y_min: 0.0,
            y_max: 40.0,
            top,
            thickness,
            exit_clearance: 0.0,
        };
        let series_ref = tables.table("threads/metric_series").unwrap().labelled("M10 x 1.5").unwrap().source.clone();
        let drill_depth = full_depth + 6.0;
        let feature = PlanFeature {
            id: "pilot".to_owned(),
            part: "host".to_owned(),
            placement: Some(Placement {
                origin: [x, y, top],
                axis: [0.0, 0.0, -1.0],
            }),
            hole: Some(HoleForm::Blind {
                bottom: BottomForm::Cone { tip_angle: 120.0 },
            }),
            thread: Some(ThreadInput {
                designation: CatalogueRef {
                    table: "threads/metric_series".to_owned(),
                    key: "M10 x 1.5".to_owned(),
                },
                internal: true,
                hand: Hand::Right,
                full_length: full_depth,
            }),
            operations: vec![
                PlanOp::Drill {
                    diameter: 8.5,
                    depth: drill_depth,
                    depth_ref: DepthRef::Cylinder,
                    point_angle: 120.0,
                    wall_taper: 0.0,
                },
                PlanOp::Chamfer {
                    size: chamfer_size,
                    angle: 45.0,
                },
                PlanOp::Tap {
                    method: TapMethod::Cut,
                    lead: Lead::C,
                    full_depth,
                },
            ],
            sources: vec![series_ref],
        };
        let steps = plan_feature(&feature, &stock, &target, tables).unwrap();
        verify(&steps, &stock, &target).unwrap();
        for step in &steps {
            prop_assert!(step.feed > 0.0 && step.feed <= target.max_feed);
            prop_assert!(step.tool.rpm > 0 && step.tool.rpm <= target.max_rpm);
            prop_assert!(step.depth > 0.0 && step.depth < stock.thickness);
            let r = step.swept_diameter / 2.0;
            prop_assert!(stock.x_min <= step.x - r && step.x + r <= stock.x_max);
            prop_assert!(stock.y_min <= step.y - r && step.y + r <= stock.y_max);
        }
        let code = gcode(&steps, &stock, &target);
        prop_assert!(code.starts_with("G21 G17 G90 G94 G40 G49 G80\n"));
        prop_assert!(code.ends_with("M30\n"));
    }
}

#[derive(serde::Deserialize)]
struct GoldenCamStep {
    kind: StepKind,
    depth: f64,
    swept_diameter: f64,
    pitch: Option<f64>,
    feed: f64,
    tool_number: u32,
}

#[derive(serde::Deserialize)]
struct GoldenCamOut {
    steps: Vec<GoldenCamStep>,
    gcode: String,
}

#[test]
fn tapped_emit_matches_golden() {
    let (rs_steps, stock) = plan_tapped();
    let target = default_target().unwrap();
    verify(&rs_steps, &stock, &target).unwrap();
    let rs_gcode = gcode(&rs_steps, &stock, &target);

    let golden: GoldenCamOut =
        serde_json::from_str(include_str!("fixtures/tapped_emit.json")).unwrap();
    assert_eq!(rs_steps.len(), golden.steps.len());
    for (rs, expected) in rs_steps.iter().zip(&golden.steps) {
        assert_eq!(rs.kind, expected.kind);
        assert_eq!(rs.tool.number, expected.tool_number);
        assert!((rs.depth - expected.depth).abs() < 1e-9);
        assert!((rs.swept_diameter - expected.swept_diameter).abs() < 1e-9);
        assert_eq!(rs.pitch, expected.pitch);
        assert!((rs.feed - expected.feed).abs() < 1e-9);
    }
    assert_eq!(rs_gcode, golden.gcode);

    let bad: Result<(), ToolpathError> = verify(&[], &stock, &target);
    assert!(bad.is_err());
}

#[test]
fn a_tap_cannot_move_off_its_pilot() {
    let (mut steps, stock) = plan_tapped();
    steps[2].x += 1.0;
    assert!(verify(&steps, &stock, &default_target().unwrap()).is_err());
}

#[test]
fn a_drill_cannot_understate_its_cutting_width() {
    let (mut steps, stock) = plan_tapped();
    steps.truncate(1);
    steps[0].x = 2.0;
    steps[0].swept_diameter = 1.0;
    assert!(verify(&steps, &stock, &default_target().unwrap()).is_err());
}

#[test]
fn verify_all_collects_multiple_findings() {
    let (mut steps, stock) = plan_tapped();
    let mut target = default_target().unwrap();
    target.clearance = 1.0;
    target.retract = 2.0;
    steps[0].depth = 36.0;
    steps[0].feed = target.max_feed + 50.0;
    steps[0].x = 2.0;
    steps[2].feed = 123.0;
    steps[2].depth = steps[2].before.pilot_depth + 2.0;

    let errors = verify_all(&steps, &stock, &target);
    let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert!(messages.len() >= 6, "{messages:?}");
    assert!(messages.iter().any(|m| m.contains("safety plane")));
    assert!(messages.iter().any(|m| m.contains("reach")));
    assert!(messages.iter().any(|m| m.contains("feed or spindle")));
    assert!(messages.iter().any(|m| m.contains("side envelope")));
    assert!(messages.iter().any(|m| m.contains("thread pitch")));
    assert!(messages.iter().any(|m| m.contains("bottom in the pilot")));
}

#[test]
fn verify_pocket_checks_corners_ratio_and_islands() {
    let outer = vec![
        Point2::new(0.0, 0.0),
        Point2::new(40.0, 0.0),
        Point2::new(40.0, 30.0),
        Point2::new(0.0, 30.0),
    ];
    let bad_region = Region {
        outer: outer.clone(),
        holes: vec![
            Hole::Circle(Circle::new(Point2::new(8.0, 15.0), 4.0)),
            Hole::Circle(Circle::new(Point2::new(18.0, 15.0), 4.0)),
        ],
    };
    let params = PocketParams {
        tool_radius: 3.0,
        stepover: 2.5,
        stepdown: 5.0,
        depth: 120.0,
        top: 20.0,
        clearance: 5.0,
        feed: 120.0,
        plunge_feed: 60.0,
        lead_in: 1.0,
        max_engagement: std::f64::consts::FRAC_PI_2,
        cleanup_step: None,
    };
    let check = PocketCheck {
        corner_radius: Some(1.5),
        max_depth_ratio: Some(3.0),
        width: None,
    };
    let errors = verify_pocket("pocket_a", &bad_region, &params, &check);
    let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
    assert!(
        messages.iter().any(|m| m.contains("corner radius")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("depth-to-width ratio")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("outer wall")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("island 1 to island 2")),
        "{messages:?}"
    );

    let good_region = Region {
        outer,
        holes: vec![Hole::Circle(Circle::new(Point2::new(20.0, 15.0), 3.0))],
    };
    let good_params = PocketParams {
        tool_radius: 2.0,
        depth: 10.0,
        ..params
    };
    let good_check = PocketCheck {
        corner_radius: Some(2.5),
        max_depth_ratio: Some(3.0),
        width: None,
    };
    let ok = verify_pocket("pocket_ok", &good_region, &good_params, &good_check);
    assert!(ok.is_empty(), "{ok:?}");
}

#[test]
fn shop_limits_are_enforced_from_dfm_shop() {
    let stock = host_stock();
    let shop = ShopLimits {
        name: Some("small mill".to_owned()),
        size: Some([30.0, 30.0, 20.0]),
        material: Some("Ti6Al4V".to_owned()),
        materials: vec!["6061".to_owned()],
        ..ShopLimits::default()
    };
    let stock_errors = check_stock_against_shop(&stock, &shop);
    let stock_msgs: Vec<String> = stock_errors.iter().map(ToString::to_string).collect();
    assert!(
        stock_msgs.iter().any(|m| m.contains("exceeds small mill")),
        "{stock_msgs:?}"
    );
    assert!(
        stock_msgs.iter().any(|m| m.contains("not stocked")),
        "{stock_msgs:?}"
    );

    let arcl = "arc 0.1.0

part pkt {
  cam = {
    form = \"blind\"
    operations = [
      { kind = \"pocket\", width = 20 mm, length = 30 mm, depth = 50 mm, tool_radius = 3 mm, corner_radius = 1 mm, source = \"machining/edges#pocket_demo\" }
    ]
  }
  cavity = block { length = 30 mm, width = 20 mm, height = 10 mm, cut = true }
}

part host {
  body = extrude { outline = [[0 mm, 0 mm], [40 mm, 0 mm], [40 mm, 40 mm], [0 mm, 40 mm]], length = 40 mm }
  dfm = {
    shop = {
      name = \"mini cnc\"
      size = [30 mm, 30 mm, 20 mm]
      material = \"Ti6Al4V\"
      materials = [\"6061\"]
      tool_radius = 5 mm
      depth_ratio = 2.0
    }
  }
  cam = {
    stock = {
      x_min = 0 mm
      x_max = 40 mm
      y_min = 0 mm
      y_max = 40 mm
      top = 40 mm
      thickness = 40 mm
    }
  }
  pkt = pkt {}
  join pkt in body.side3 { at = 20 mm, across = 20 mm }
}
";
    let library = Library::load("host.arcl", &|_| Some(arcl.to_owned())).unwrap();
    let (design, _) = design(&library, None).unwrap();
    let answer = (ENGINE.check)(&design).unwrap();
    let failed: Vec<String> = answer
        .findings
        .iter()
        .filter(|f| !f.pass)
        .map(|f| f.say.clone())
        .collect();
    assert!(failed.len() >= 4, "{failed:?}");
    assert!(
        failed.iter().any(|m| m.contains("exceeds mini cnc")),
        "{failed:?}"
    );
    assert!(
        failed.iter().any(|m| m.contains("not stocked")),
        "{failed:?}"
    );
    assert!(
        failed.iter().any(|m| m.contains("corner radius")),
        "{failed:?}"
    );
    assert!(
        failed.iter().any(|m| m.contains("depth-to-width ratio")),
        "{failed:?}"
    );
    assert!(
        failed.iter().any(|m| m.contains("tool_radius")),
        "{failed:?}"
    );
}

#[test]
fn plan_feature_rejects_nan_axis() {
    let stock = host_stock();
    let target = default_target().unwrap();
    let tables = Tables::shipped().unwrap();
    let feature = PlanFeature {
        id: "h1".to_owned(),
        part: stock.part.clone(),
        placement: Some(Placement {
            origin: [20.0, 20.0, stock.top],
            axis: [0.0, 0.0, f64::NAN],
        }),
        hole: Some(HoleForm::Through),
        thread: None,
        operations: vec![PlanOp::Drill {
            diameter: 8.5,
            depth: 40.0,
            depth_ref: DepthRef::Cylinder,
            point_angle: 118.0,
            wall_taper: 0.0,
        }],
        sources: vec![],
    };
    assert!(plan_feature(&feature, &stock, &target, tables).is_err());
    let mut with_source = feature;
    let row = tables
        .table("threads/metric_series")
        .unwrap()
        .rows
        .first()
        .unwrap();
    with_source.sources.push(row.source.clone());
    assert!(plan_feature(&with_source, &stock, &target, tables).is_err());
}
