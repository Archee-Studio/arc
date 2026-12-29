use arc_kernel::geom::analytic_curves::AnalyticSolid;
use arc_kernel::geom::Vec3;
use arc_cad::mcad::lift_verify::{
    detect_drawing_ambiguities, verify_lifted_solid_against_views, DrawingFeature2D,
    InputDrawingView, MismatchKind, OrthoViewId,
};

fn make_gear_solid(outer_r: f64, inner_r: f64, face_w: f64) -> AnalyticSolid {
    AnalyticSolid::Tube {
        center: Vec3::ZERO,
        axis: Vec3::UNIT_Z,
        outer_r,
        inner_r,
        height: face_w,
    }
}

fn make_gear_views(outer_r: f64, inner_r: f64, face_w: f64) -> Vec<InputDrawingView> {
    let front = InputDrawingView {
        view: OrthoViewId::Front,
        features: vec![
            DrawingFeature2D::Circle {
                center: [0.0, 0.0],
                radius: outer_r,
                hidden: false,
                label: "gear_od".to_owned(),
            },
            DrawingFeature2D::Circle {
                center: [0.0, 0.0],
                radius: inner_r,
                hidden: false,
                label: "gear_bore".to_owned(),
            },
        ],
        notes: vec!["BREAK EDGES 0.5x45 DEG".to_owned()],
    };
    let section = InputDrawingView {
        view: OrthoViewId::Section,
        features: vec![
            DrawingFeature2D::LineSeg {
                a: [0.0, -outer_r],
                b: [0.0, outer_r],
                hidden: false,
                label: "left_outer_rim".to_owned(),
            },
            DrawingFeature2D::LineSeg {
                a: [face_w, -outer_r],
                b: [face_w, outer_r],
                hidden: false,
                label: "right_outer_rim".to_owned(),
            },
            DrawingFeature2D::LineSeg {
                a: [0.0, -inner_r],
                b: [0.0, inner_r],
                hidden: false,
                label: "left_bore_rim".to_owned(),
            },
            DrawingFeature2D::LineSeg {
                a: [face_w, -inner_r],
                b: [face_w, inner_r],
                hidden: false,
                label: "right_bore_rim".to_owned(),
            },
            DrawingFeature2D::LineSeg {
                a: [0.0, outer_r],
                b: [face_w, outer_r],
                hidden: false,
                label: "top_od_edge".to_owned(),
            },
            DrawingFeature2D::LineSeg {
                a: [0.0, -outer_r],
                b: [face_w, -outer_r],
                hidden: false,
                label: "bot_od_edge".to_owned(),
            },
        ],
        notes: vec!["FACE WIDTH 80 MM".to_owned()],
    };
    vec![front, section]
}

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

#[test]
fn driven_helical_gear_round_trip_verified() -> Result<(), String> {
    let solid = make_gear_solid(0.235, 0.06, 0.08);
    let views = make_gear_views(0.235, 0.06, 0.08);
    let report = verify_lifted_solid_against_views(&[solid], &views, 1e-4)
        .map_err(|e| e.to_string())?;
    ensure(report.verified, &format!("expected verified, got {:?}", report.mismatches))?;
    ensure((report.match_score_pct - 100.0).abs() < 1e-9, "expected 100% score")?;
    ensure(report.mismatches.is_empty(), "expected empty mismatches")?;
    ensure(report.matched_count == 8, "expected 8 matched")?;
    ensure(report.missing_count == 0, "expected 0 missing")?;
    ensure(report.extra_count == 0, "expected 0 extra")?;
    Ok(())
}

#[test]
fn wrong_bore_diameter_reports_exact_radius_mismatch() -> Result<(), String> {
    let wrong_solid = make_gear_solid(0.235, 0.05, 0.08);
    let views = make_gear_views(0.235, 0.06, 0.08);
    let report = verify_lifted_solid_against_views(&[wrong_solid], &views, 1e-4)
        .map_err(|e| e.to_string())?;
    ensure(!report.verified, "expected unverified")?;
    let bore_err = report.mismatches.iter().find(|m| {
        m.view == OrthoViewId::Front
            && m.feature_label == "gear_bore"
            && matches!(
                m.kind,
                MismatchKind::RadiusMismatch { expected_m, actual_m }
                if (expected_m - 0.06).abs() < 1e-9 && (actual_m - 0.05).abs() < 1e-9
            )
    });
    ensure(bore_err.is_some(), &format!("expected exact RadiusMismatch, got {:?}", report.mismatches))?;
    Ok(())
}

#[test]
fn under_specified_single_view_plate_emits_and_resolves_ambiguities() {
    let single_view = vec![InputDrawingView {
        view: OrthoViewId::Front,
        features: vec![DrawingFeature2D::Circle {
            center: [0.05, 0.04],
            radius: 0.016,
            hidden: false,
            label: "bolt_hole".to_owned(),
        }],
        notes: vec!["SHARP CORNERS".to_owned()],
    }];

    let qs = detect_drawing_ambiguities(&single_view);
    let has_hole_q = qs.iter().any(|q| {
        q.feature_label == "bolt_hole"
            && q.question.contains("Ø32 mm")
            && q.question.contains("through hole")
            && q.candidates == vec!["through_hole", "blind_hole", "raised_boss"]
    });
    let has_thick_q = qs.iter().any(|q| {
        q.question.contains("Part thickness / extrusion depth is unspecified")
    });
    assert!(has_hole_q, "missing hole ambiguity question: {qs:?}");
    assert!(has_thick_q, "missing thickness ambiguity question: {qs:?}");
    assert_eq!(qs.len(), 2);

    let resolved_views = vec![
        InputDrawingView {
            view: OrthoViewId::Front,
            features: vec![DrawingFeature2D::Circle {
                center: [0.05, 0.04],
                radius: 0.016,
                hidden: false,
                label: "bolt_hole".to_owned(),
            }],
            notes: vec!["SHARP CORNERS".to_owned()],
        },
        InputDrawingView {
            view: OrthoViewId::Right,
            features: vec![
                DrawingFeature2D::LineSeg {
                    a: [0.0, 0.024],
                    b: [-0.012, 0.024],
                    hidden: true,
                    label: "hole_bot".to_owned(),
                },
                DrawingFeature2D::LineSeg {
                    a: [0.0, 0.056],
                    b: [-0.012, 0.056],
                    hidden: true,
                    label: "hole_top".to_owned(),
                },
            ],
            notes: vec!["THICKNESS 12 MM".to_owned()],
        },
    ];
    let resolved_qs = detect_drawing_ambiguities(&resolved_views);
    assert!(resolved_qs.is_empty(), "expected resolved, got {resolved_qs:?}");
}

#[test]
fn unannotated_sharp_corner_emits_edge_break_question() {
    let views = vec![
        InputDrawingView {
            view: OrthoViewId::Front,
            features: vec![
                DrawingFeature2D::LineSeg {
                    a: [0.0, 0.0],
                    b: [0.1, 0.0],
                    hidden: false,
                    label: "bottom_edge".to_owned(),
                },
                DrawingFeature2D::LineSeg {
                    a: [0.1, 0.0],
                    b: [0.1, 0.05],
                    hidden: false,
                    label: "right_edge".to_owned(),
                },
            ],
            notes: vec!["THICKNESS 10 MM".to_owned()],
        },
        InputDrawingView {
            view: OrthoViewId::Top,
            features: vec![],
            notes: vec![],
        },
    ];
    let qs = detect_drawing_ambiguities(&views);
    assert!(qs.iter().any(|q| q.question.contains("Unspecified edge break")));
}
