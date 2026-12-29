use std::f64::consts::{PI, TAU};

use arc_kernel::geom::analytic_curves::{
    extract_analytic_curves, project_curve_ortho, AnalyticSolid, Curve3D, CurveKind,
    ProjectedCurve2D,
};
use arc_kernel::geom::{GeomError, Profile2, ProfilePt, Vec3};

fn ensure(cond: bool, msg: &str) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.to_owned()) }
}

fn err_str(e: GeomError) -> String {
    e.to_string()
}

#[test]
fn cylinder_axial_and_side_projections_are_exact() -> Result<(), String> {
    let cyl = AnalyticSolid::Cylinder {
        center: Vec3::ZERO,
        axis: Vec3::UNIT_Z,
        radius: 0.025,
        height: 0.100,
    };

    let axial_curves = extract_analytic_curves(&cyl, Vec3::UNIT_Z, 5.0).map_err(err_str)?;
    let mut axial_arcs = 0_usize;
    let mut axial_silhouettes = 0_usize;
    for curve in &axial_curves {
        match curve {
            Curve3D::Arc { kind: CurveKind::Outline, .. } => {
                let proj = project_curve_ortho(curve, Vec3::UNIT_X, Vec3::UNIT_Y, Vec3::UNIT_Z);
                match proj {
                    ProjectedCurve2D::Arc2D { center, radius, sweep_rad, .. } => {
                        ensure(center.0.abs() < 1e-12 && center.1.abs() < 1e-12, "center mismatch")?;
                        ensure((radius - 0.025).abs() < 1e-12, "radius mismatch")?;
                        ensure((sweep_rad - TAU).abs() < 1e-9, "must be full circle TAU")?;
                        axial_arcs += 1;
                    }
                    _ => return Err("axial cylinder rim must project as Arc2D".to_owned()),
                }
            }
            Curve3D::Line { kind: CurveKind::Silhouette, .. } => {
                axial_silhouettes += 1;
            }
            _ => {}
        }
    }
    ensure(axial_arcs == 2, "expected top and bottom exact full circles")?;
    ensure(axial_silhouettes == 0, "axial view should have zero lateral silhouette lines")?;

    let side_curves = extract_analytic_curves(&cyl, Vec3::UNIT_Y, 5.0).map_err(err_str)?;
    let mut side_lines = 0_usize;
    let mut side_silhouettes = 0_usize;
    for curve in &side_curves {
        let proj = project_curve_ortho(curve, Vec3::UNIT_X, Vec3::UNIT_Z, Vec3::UNIT_Y);
        match (curve, proj) {
            (Curve3D::Arc { kind: CurveKind::Outline, .. }, ProjectedCurve2D::Line2D { start, end, .. }) => {
                ensure((start.1 - end.1).abs() < 1e-12, "end rim must project horizontally")?;
                ensure(((end.0 - start.0).abs() - 0.050).abs() < 1e-9, "end rim width must be 2R")?;
                side_lines += 1;
            }
            (Curve3D::Line { kind: CurveKind::Silhouette, .. }, ProjectedCurve2D::Line2D { start, end, .. }) => {
                ensure((start.0.abs() - 0.025).abs() < 1e-9, "silhouette x must be ±R")?;
                ensure(((end.1 - start.1).abs() - 0.100).abs() < 1e-9, "silhouette height mismatch")?;
                side_silhouettes += 1;
            }
            _ => {}
        }
    }
    ensure(side_lines == 2, "expected two projected end lines")?;
    ensure(side_silhouettes == 2, "expected two exact silhouette generator lines")?;

    let oblique_dir = Vec3::new(0.0, 1.0, 1.0);
    let oblique_curves = extract_analytic_curves(&cyl, oblique_dir, 5.0).map_err(err_str)?;
    let u = Vec3::UNIT_X;
    let n = oblique_dir.try_normalize().map_err(err_str)?;
    let v = n.cross(u);
    let mut ellipses = 0_usize;
    for curve in &oblique_curves {
        if matches!(curve, Curve3D::Arc { .. }) {
            let proj = project_curve_ortho(curve, u, v, n);
            if let ProjectedCurve2D::Ellipse2D { semi_major, semi_minor, sweep_rad, .. } = proj {
                ensure((semi_major - 0.025).abs() < 1e-9, "ellipse semi-major mismatch")?;
                ensure((semi_minor - 0.025 * (PI / 4.0).cos()).abs() < 1e-9, "ellipse semi-minor mismatch")?;
                ensure((sweep_rad - TAU).abs() < 1e-9, "ellipse must be full TAU")?;
                ellipses += 1;
            }
        }
    }
    ensure(ellipses == 2, "expected two exact projected ellipses")?;
    Ok(())
}

#[test]
fn cone_tube_and_extrude_preserve_exact_analytic_features() -> Result<(), String> {
    let tube = AnalyticSolid::Tube {
        center: Vec3::ZERO,
        axis: Vec3::UNIT_Z,
        outer_r: 0.040,
        inner_r: 0.020,
        height: 0.080,
    };
    let tube_curves = extract_analytic_curves(&tube, Vec3::UNIT_X, 5.0).map_err(err_str)?;
    let tube_arcs = tube_curves.iter().filter(|c| matches!(c, Curve3D::Arc { .. })).count();
    let tube_sils = tube_curves
        .iter()
        .filter(|c| matches!(c, Curve3D::Line { kind: CurveKind::Silhouette, .. }))
        .count();
    ensure(tube_arcs == 4, "tube must emit 4 exact rim circles")?;
    ensure(tube_sils == 2, "tube must emit 2 outer silhouette lines")?;

    let cone = AnalyticSolid::Cone {
        center: Vec3::ZERO,
        axis: Vec3::UNIT_Z,
        r_bottom: 0.050,
        r_top: 0.020,
        height: 0.100,
    };
    let cone_curves = extract_analytic_curves(&cone, Vec3::UNIT_X, 5.0).map_err(err_str)?;
    let cone_sils = cone_curves
        .iter()
        .filter(|c| matches!(c, Curve3D::Line { kind: CurveKind::Silhouette, .. }))
        .count();
    ensure(cone_sils == 2, "cone viewed sideways must emit 2 exact silhouettes")?;

    let rect = Profile2::new(
        vec![
            ProfilePt::fillet(0.0, 0.0, 0.010),
            ProfilePt::fillet(0.080, 0.0, 0.010),
            ProfilePt::fillet(0.080, 0.050, 0.010),
            ProfilePt::fillet(0.0, 0.050, 0.010),
        ],
        true,
    );
    let extrude = AnalyticSolid::ExtrudeProfile { profile: rect, depth: 0.020, draft_deg: 2.0 };
    let ext_curves = extract_analytic_curves(&extrude, Vec3::UNIT_Z, 5.0).map_err(err_str)?;
    let ext_arcs = ext_curves.iter().filter(|c| matches!(c, Curve3D::Arc { .. })).count();
    let ext_creases = ext_curves
        .iter()
        .filter(|c| matches!(c, Curve3D::Line { kind: CurveKind::Crease, .. }))
        .count();
    ensure(ext_arcs == 8, "extruded rounded rect must preserve 8 exact corner arcs")?;
    ensure(ext_creases == 0, "tangent corner fillet seams must be suppressed")?;
    Ok(())
}

#[test]
fn revolved_casting_suppresses_r8_tangent_fillet_seam() -> Result<(), String> {
    let profile = Profile2::new(
        vec![
            ProfilePt::sharp(0.020, 0.000),
            ProfilePt::sharp(0.060, 0.000),
            ProfilePt::fillet(0.060, 0.020, 0.008),
            ProfilePt::sharp(0.035, 0.020),
            ProfilePt::sharp(0.035, 0.050),
            ProfilePt::sharp(0.020, 0.050),
        ],
        true,
    );
    let solid = AnalyticSolid::RevolveProfile { profile, sweep_rad: TAU };
    let suppressed = extract_analytic_curves(&solid, Vec3::UNIT_Y, 5.0).map_err(err_str)?;
    let unsuppressed = extract_analytic_curves(&solid, Vec3::UNIT_Y, 0.0).map_err(err_str)?;

    let sup_hoops = suppressed
        .iter()
        .filter(|c| matches!(c, Curve3D::Arc { kind: CurveKind::Crease, .. }))
        .count();
    let unsup_hoops = unsuppressed
        .iter()
        .filter(|c| matches!(c, Curve3D::Arc { kind: CurveKind::Crease, .. }))
        .count();
    ensure(unsup_hoops == 7, &format!("expected 7 crease hoops at 0 deg, got {unsup_hoops}"))?;
    ensure(sup_hoops == 5, &format!("expected 5 crease hoops at 5 deg, got {sup_hoops}"))?;
    ensure(sup_hoops < unsup_hoops, "R8 tangent fillet seams must be suppressed")?;

    let sil_arcs = suppressed
        .iter()
        .filter(|c| matches!(c, Curve3D::Arc { kind: CurveKind::Silhouette, .. }))
        .count();
    ensure(sil_arcs == 2, "revolved fillet must emit 2 exact silhouette meridian arcs")?;
    Ok(())
}
