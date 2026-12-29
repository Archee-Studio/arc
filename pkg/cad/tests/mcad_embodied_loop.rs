use arc_kernel::geom::analytic_curves::AnalyticSolid;
use arc_kernel::geom::{TopoId, Vec3};
use arc_cad::mcad::embodied_loop::{
    Callout2D, CalloutKind, FeatureCandidate3D, compute_2d_view_chamfer, map_2d_annotations_to_3d,
    refine_solid_to_2d_views,
};
use arc_cad::mcad::lift_verify::{DrawingFeature2D, InputDrawingView, OrthoViewId};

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

fn topo(op: &str, tag: &str) -> Result<TopoId, String> {
    TopoId::derive(op, tag, "0").map_err(|e| e.to_string())
}

#[test]
fn driven_helical_gear_closed_loop_lift_converges() -> Result<(), String> {
    let target_views = make_gear_views(0.235, 0.060, 0.080);
    let initial = [0.2075, 0.052, 0.070];
    let bounds = [(0.12, 0.35), (0.02, 0.10), (0.03, 0.15)];
    let report = refine_solid_to_2d_views(
        &initial,
        &bounds,
        |p| {
            let outer_r = p.first().copied().unwrap_or(0.2);
            let inner_r = p.get(1).copied().unwrap_or(0.05);
            let face_w = p.get(2).copied().unwrap_or(0.07);
            vec![make_gear_solid(outer_r, inner_r, face_w)]
        },
        &target_views,
        0.0005,
        200,
    )
    .map_err(|e| e.to_string())?;

    let outer_r = report.params.first().copied().unwrap_or(0.0);
    let inner_r = report.params.get(1).copied().unwrap_or(0.0);
    let face_w = report.params.get(2).copied().unwrap_or(0.0);
    ensure(report.final_chamfer_m < report.initial_chamfer_m, "chamfer must decrease")?;
    ensure(report.final_chamfer_m < 0.0005, "final chamfer must be < 0.5 mm")?;
    ensure(report.final_iou > 0.99, "final iou must be > 0.99")?;
    ensure(report.initial_iou < report.final_iou, "iou must improve")?;
    ensure(report.final_verify.verified, "final verify must pass")?;
    ensure((outer_r - 0.235).abs() < 0.0005, "outer_r convergence")?;
    ensure((inner_r - 0.060).abs() < 0.0005, "inner_r convergence")?;
    ensure((face_w - 0.080).abs() < 0.0005, "face_w convergence")?;
    Ok(())
}

#[test]
fn chamfer_zero_for_exact_solid_and_positive_for_perturbed() -> Result<(), String> {
    let target_views = make_gear_views(0.235, 0.060, 0.080);
    let exact = compute_2d_view_chamfer(&[make_gear_solid(0.235, 0.060, 0.080)], &target_views, 32)
        .map_err(|e| e.to_string())?;
    let rough = compute_2d_view_chamfer(&[make_gear_solid(0.2075, 0.052, 0.070)], &target_views, 32)
        .map_err(|e| e.to_string())?;
    ensure(exact.mean_chamfer_m < 1e-12, "exact mean chamfer")?;
    ensure(exact.hausdorff_m < 1e-12, "exact hausdorff")?;
    ensure((exact.iou_approx - 1.0).abs() < 1e-9, "exact iou")?;
    ensure(rough.mean_chamfer_m > 0.005, "rough mean chamfer")?;
    ensure(rough.hausdorff_m > 0.02, "rough hausdorff")?;
    ensure(rough.iou_approx < 0.5, "rough iou")?;
    Ok(())
}

#[test]
fn annotation_mapper_binds_bore_uniquely_and_flags_ambiguous_holes() -> Result<(), String> {
    let bore_id = topo("gear_op", "bore_120")?;
    let od_id = topo("gear_op", "od_470")?;
    let hole_a_id = topo("plate_op", "hole_left_20")?;
    let hole_b_id = topo("plate_op", "hole_right_20")?;

    let gear_candidates = vec![
        FeatureCandidate3D {
            part_id: "driven_gear".to_owned(),
            face_label: "bore_120".to_owned(),
            topo_id: bore_id,
            axis_radius_m: Some(0.060),
            projected_center_2d: [0.0, 0.0],
        },
        FeatureCandidate3D {
            part_id: "driven_gear".to_owned(),
            face_label: "od_470".to_owned(),
            topo_id: od_id,
            axis_radius_m: Some(0.235),
            projected_center_2d: [0.0, 0.0],
        },
    ];
    let gear_callouts = vec![Callout2D {
        text: "Ø120 H7/k6".to_owned(),
        view: OrthoViewId::Front,
        nominal_d_m: Some(0.120),
        anchor_2d: [0.06, 0.06],
        kind: CalloutKind::DiameterFit,
    }];
    let gear_bindings = map_2d_annotations_to_3d(&gear_callouts, &gear_candidates);
    let first = gear_bindings.first().ok_or_else(|| "missing gear binding".to_owned())?;
    ensure(
        first.bound_face == Some(("driven_gear".to_owned(), bore_id)),
        "expected bore_120 binding",
    )?;
    ensure(first.confidence > 0.95, "expected confidence > 0.95")?;
    ensure(first.ambiguous_candidates.is_empty(), "expected no ambiguities")?;

    let plate_candidates = vec![
        FeatureCandidate3D {
            part_id: "plate".to_owned(),
            face_label: "hole_left_20".to_owned(),
            topo_id: hole_a_id,
            axis_radius_m: Some(0.010),
            projected_center_2d: [-0.05, 0.0],
        },
        FeatureCandidate3D {
            part_id: "plate".to_owned(),
            face_label: "hole_right_20".to_owned(),
            topo_id: hole_b_id,
            axis_radius_m: Some(0.010),
            projected_center_2d: [0.05, 0.0],
        },
    ];
    let plate_callouts = vec![Callout2D {
        text: "Ø20 H7".to_owned(),
        view: OrthoViewId::Front,
        nominal_d_m: Some(0.020),
        anchor_2d: [0.0, 0.04],
        kind: CalloutKind::DiameterFit,
    }];
    let plate_bindings = map_2d_annotations_to_3d(&plate_callouts, &plate_candidates);
    let amb = plate_bindings.first().ok_or_else(|| "missing plate binding".to_owned())?;
    ensure(amb.bound_face.is_none(), "ambiguous callout must not bind")?;
    ensure(amb.confidence < 0.85, "ambiguous confidence must be < 0.85")?;
    ensure(
        amb.ambiguous_candidates.contains(&"hole_left_20".to_owned())
            && amb.ambiguous_candidates.contains(&"hole_right_20".to_owned()),
        "both equidistant holes must be listed",
    )?;
    Ok(())
}

#[test]
fn annotation_mapper_parses_diameter_text_and_respects_proximity() -> Result<(), String> {
    let hole_a_id = topo("plate_op", "hole_left_20")?;
    let hole_b_id = topo("plate_op", "hole_right_20")?;
    let candidates = vec![
        FeatureCandidate3D {
            part_id: "plate".to_owned(),
            face_label: "hole_left_20".to_owned(),
            topo_id: hole_a_id,
            axis_radius_m: Some(0.010),
            projected_center_2d: [-0.05, 0.0],
        },
        FeatureCandidate3D {
            part_id: "plate".to_owned(),
            face_label: "hole_right_20".to_owned(),
            topo_id: hole_b_id,
            axis_radius_m: Some(0.010),
            projected_center_2d: [0.05, 0.0],
        },
    ];
    let callouts = vec![Callout2D {
        text: "Ø20 H7".to_owned(),
        view: OrthoViewId::Front,
        nominal_d_m: None,
        anchor_2d: [-0.05, 0.0],
        kind: CalloutKind::DiameterFit,
    }];
    let bindings = map_2d_annotations_to_3d(&callouts, &candidates);
    let b = bindings.first().ok_or_else(|| "missing binding".to_owned())?;
    ensure(
        b.bound_face == Some(("plate".to_owned(), hole_a_id)),
        "expected hole_left_20 binding by proximity",
    )?;
    ensure(b.confidence >= 0.85, "expected confidence >= 0.85")?;
    Ok(())
}
