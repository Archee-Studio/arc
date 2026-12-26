use super::{
    ArcTurn, CoolantMode, ProgramOptions, WorkOffset, default_target, format_arc_ij, gcode,
    gcode_program, sanitize_comment,
};
use crate::steps::{
    CellTool, DepthRef, Lead, StepKind, StepOp, StockEnvelope, StockState, TapMethod, Workingstep,
};

fn stock() -> StockEnvelope {
    StockEnvelope {
        part: "plate".to_owned(),
        x_min: 0.0,
        x_max: 100.0,
        y_min: 0.0,
        y_max: 80.0,
        top: 20.0,
        thickness: 20.0,
        exit_clearance: 0.0,
    }
}

fn drill_step(tool_num: u32, rpm: u32, x: f64, y: f64) -> Workingstep {
    Workingstep {
        feature: "h1".to_owned(),
        operation: StepOp::Drill {
            diameter: 8.5,
            depth: 10.0,
            depth_ref: DepthRef::Cylinder,
            point_angle: 118.0,
            wall_taper: 0.0,
        },
        kind: StepKind::Drill,
        x,
        y,
        depth: 10.0,
        swept_diameter: 8.5,
        pitch: None,
        through: false,
        tool: CellTool {
            kind: StepKind::Drill,
            number: tool_num,
            diameter: 8.5,
            reach: 30.0,
            rpm,
            feed: 90.0,
            angle: None,
            pitch: None,
        },
        feed: 90.0,
        before: StockState::default(),
        after: StockState::default(),
    }
}

fn tap_step(tool_num: u32, rpm: u32, x: f64, y: f64) -> Workingstep {
    Workingstep {
        feature: "h1".to_owned(),
        operation: StepOp::Tap {
            method: TapMethod::Cut,
            lead: Lead::C,
            full_depth: 8.0,
        },
        kind: StepKind::Tap,
        x,
        y,
        depth: 8.0,
        swept_diameter: 10.0,
        pitch: Some(1.5),
        through: false,
        tool: CellTool {
            kind: StepKind::Tap,
            number: tool_num,
            diameter: 10.0,
            reach: 30.0,
            rpm,
            feed: 300.0,
            angle: None,
            pitch: Some(1.5),
        },
        feed: 300.0,
        before: StockState::default(),
        after: StockState::default(),
    }
}

#[test]
fn sanitize_comment_blocks_injection() {
    assert_eq!(
        sanitize_comment("plate\nG0 Z-100; (bad)%"),
        "plate G0 Z-100 bad"
    );
    assert_eq!(sanitize_comment("  a\t\tb\r\nc  "), "a b c");
    assert_eq!(sanitize_comment("()%;"), "");
}

#[test]
fn gcode_normalizes_negative_zero() {
    let target = default_target().unwrap();
    let steps = vec![drill_step(1, 800, -0.0, -0.0)];
    let out = gcode(&steps, &stock(), &target);
    assert!(out.contains("G0 X0.000000 Y0.000000\n"));
    assert!(!out.contains("-0.000000"));
}

#[test]
fn gcode_program_handles_offsets_coolant_numbering_and_dedup() {
    let target = default_target().unwrap();
    let steps = vec![
        drill_step(1, 800, 10.0, 20.0),
        drill_step(1, 800, 30.0, 20.0),
        tap_step(3, 200, 10.0, 20.0),
    ];
    let opts = ProgramOptions {
        program_number: Some(1001),
        title: Some("BRACKET (REV A)\nM30".to_owned()),
        work_offset: Some(WorkOffset::G54),
        coolant: CoolantMode::Flood,
        line_numbers: true,
        optional_stop: true,
        suppress_redundant_tool_change: true,
    };
    let out = gcode_program(&steps, &stock(), &target, &opts);
    assert!(out.starts_with("%\nO1001 (BRACKET REV A M30)\n"));
    assert!(out.contains("N10 G21 G17 G90 G94 G40 G49 G80 G54\n"));
    assert_eq!(out.matches("T1 M6").count(), 1);
    assert_eq!(out.matches("T3 M6").count(), 1);
    assert_eq!(out.matches("G43 H1").count(), 1);
    assert!(out.contains("M8\n"));
    assert!(out.contains("M9\n"));
    assert!(out.contains("M01\n"));
    assert!(out.contains("M29 S200\n"));
    assert!(out.contains("G40 G49 G80\n"));
    assert!(out.ends_with("M30\n%\n"));
    let m9_pos = out.find("M9\n");
    let m5_pos = out.find("M5\n");
    assert!(m9_pos.is_some() && m5_pos.is_some() && m9_pos < m5_pos);
}

#[test]
fn format_arc_ij_validates_planar_and_helical_arcs() {
    let planar = format_arc_ij(
        ArcTurn::Cw,
        [10.0, 0.0, 0.0],
        [0.0, -10.0, 0.0],
        [-10.0, -0.0],
        250.0,
        1e-4,
    )
    .unwrap();
    assert_eq!(
        planar,
        "G2 X0.000000 Y-10.000000 I-10.000000 J0.000000 F250.000000"
    );

    let helical = format_arc_ij(
        ArcTurn::Ccw,
        [5.0, 0.0, 2.0],
        [-5.0, 0.0, 0.0],
        [-5.0, 0.0],
        180.0,
        1e-4,
    )
    .unwrap();
    assert_eq!(
        helical,
        "G3 X-5.000000 Y0.000000 Z0.000000 I-5.000000 J0.000000 F180.000000"
    );

    assert!(
        format_arc_ij(
            ArcTurn::Cw,
            [10.0, 0.0, 0.0],
            [0.0, -9.5, 0.0],
            [-10.0, 0.0],
            250.0,
            1e-4
        )
        .is_err()
    );
    assert!(
        format_arc_ij(
            ArcTurn::Cw,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0],
            250.0,
            1e-4
        )
        .is_err()
    );
    assert!(
        format_arc_ij(
            ArcTurn::Cw,
            [10.0, 0.0, 0.0],
            [0.0, -10.0, 0.0],
            [-10.0, 0.0],
            0.0,
            1e-4
        )
        .is_err()
    );
    assert!(
        format_arc_ij(
            ArcTurn::Cw,
            [f64::NAN, 0.0, 0.0],
            [0.0, -10.0, 0.0],
            [-10.0, 0.0],
            250.0,
            1e-4
        )
        .is_err()
    );
}

#[test]
fn push_fixed6_matches_std_fmt_on_edge_cases() {
    let values = [
        -0.0,
        0.0,
        1.000_000_5,
        1.000_001_5,
        -1.000_000_5,
        2.5,
        13.546_261_355_944_09,
        -99_999.999_999,
        1e-12,
        1e15,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for value in values {
        let mut got = String::new();
        assert!(super::push_fixed6(&mut got, value).is_ok());
        assert_eq!(got, format!("{:.6}", value + 0.0), "mismatch for {value:?}");
    }
}

#[test]
fn gcode_matches_tapped_emit_golden() {
    #[derive(serde::Deserialize)]
    struct Golden {
        gcode: String,
    }
    let raw = include_str!("../tests/fixtures/tapped_emit.json");
    let golden: Golden = serde_json::from_str(raw).unwrap();
    let target = default_target().unwrap();
    let mut s1 = drill_step(1, 800, 20.0, 20.0);
    s1.depth = 26.453_738_644_055_91;
    let mut s2 = drill_step(2, 450, 20.0, 20.0);
    s2.kind = StepKind::Chamfer;
    s2.depth = 5.250_000_000_000_001;
    s2.feed = 60.0;
    let mut s3 = tap_step(3, 200, 20.0, 20.0);
    s3.depth = 22.5;
    let mut st = stock();
    st.top = 40.0;
    st.thickness = 40.0;
    let out = gcode(&[s1, s2, s3], &st, &target);
    assert_eq!(out, golden.gcode);
}
