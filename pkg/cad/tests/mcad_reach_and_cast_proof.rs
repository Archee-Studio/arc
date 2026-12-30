use std::f64::consts::PI;

use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_cad::mcad::cast_proof::{
    audit_wall_thickness, compute_volume_below_plane, CastProcess, WallThicknessSpec,
};
use arc_cad::mcad::reach::{check_tool_reach, FastenerSize, ToolAccessQuery, ToolKind};
use arc_kernel::mesh::{tessellate_solid, MeshError, TessOptions, TriMesh};

fn tess_opts() -> TessOptions {
    TessOptions { chord_tol: 5e-5, angular_tol_rad: PI / 24.0 }
}

fn make_box(name: &str, size: Vec3, center: Vec3) -> Result<TriMesh, MeshError> {
    let mut arena = BrepArena::new();
    let solid = arena.make_box(name, size, Transform3::from_translation(center)?)?;
    tessellate_solid(&arena, solid, tess_opts())
}

fn make_hollow_box(outer: Vec3, wall_m: f64) -> Result<TriMesh, MeshError> {
    let inner = Vec3::new(
        outer.x - 2.0 * wall_m,
        outer.y - 2.0 * wall_m,
        outer.z - 2.0 * wall_m,
    );
    let outer_mesh = make_box("cast.outer", outer, Vec3::ZERO)?;
    let inner_mesh = make_box("cast.inner", inner, Vec3::ZERO)?;
    let mut hollow = outer_mesh;
    for index in 0..inner_mesh.triangle_count() {
        let ([a, b, c], topo) = inner_mesh.triangle(index)?;
        let a = hollow.push_vertex(a)?;
        let b = hollow.push_vertex(b)?;
        let c = hollow.push_vertex(c)?;
        hollow.push_triangle([a, c, b], topo)?;
    }
    Ok(hollow)
}

#[test]
fn open_air_m16_passes_socket_and_spanner_and_hex_key() {
    let res: Result<(), MeshError> = (|| {
        let spec = FastenerSize::lookup(16.0).ok_or(MeshError::EmptyMesh)?;
        assert!((spec.s_mm - 24.0).abs() < 1e-9);
        assert!(spec.spanner_swing_mm > spec.socket_od_mm * 0.5);

        for tool in [ToolKind::DeepSocket, ToolKind::OpenSpanner, ToolKind::HexKey] {
            let query = ToolAccessQuery {
                fastener_id: "bolt.m16_flange".to_owned(),
                size_mm: 16.0,
                head_origin: [0.0, 0.0, 0.0],
                axis_dir: [0.0, 0.0, 1.0],
                tool,
            };
            let report = check_tool_reach(&query, &[])?;
            assert!(report.accessible, "{tool:?} should pass in open air: {report:?}");
            assert!(report.blocking_obstacles.is_empty());
            assert!(report.min_radial_clearance_mm.is_infinite());
            assert_eq!(report.fastener_id, "bolt.m16_flange");
        }
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn wall_15mm_from_m16_axis_blocks_spanner_and_socket_with_exact_obstacle_name() {
    let res: Result<(), MeshError> = (|| {
        let wall = make_box(
            "housing.rib",
            Vec3::new(0.010, 0.120, 0.120),
            Vec3::new(0.020, 0.0, 0.060),
        )?;
        let spanner_query = ToolAccessQuery {
            fastener_id: "bolt.m16_case".to_owned(),
            size_mm: 16.0,
            head_origin: [0.0, 0.0, 0.0],
            axis_dir: [0.0, 0.0, 1.0],
            tool: ToolKind::OpenSpanner,
        };
        let spanner_rep = check_tool_reach(&spanner_query, &[("housing_rib", &wall)])?;
        assert!(!spanner_rep.accessible, "{spanner_rep:?}");
        assert_eq!(spanner_rep.blocking_obstacles, vec!["housing_rib".to_owned()]);
        let expected_spanner_clr = 15.0 - spanner_rep.required_radius_mm;
        assert!(
            (spanner_rep.min_radial_clearance_mm - expected_spanner_clr).abs() < 1e-3,
            "got {}, expected {expected_spanner_clr}",
            spanner_rep.min_radial_clearance_mm
        );

        let far_wall = make_box(
            "housing.rib_far",
            Vec3::new(0.010, 0.120, 0.120),
            Vec3::new(0.025, 0.0, 0.060),
        )?;
        let socket_query = ToolAccessQuery {
            fastener_id: "bolt.m16_case".to_owned(),
            size_mm: 16.0,
            head_origin: [0.0, 0.0, 0.0],
            axis_dir: [0.0, 0.0, 1.0],
            tool: ToolKind::DeepSocket,
        };
        let socket_ok = check_tool_reach(&socket_query, &[("housing_rib_far", &far_wall)])?;
        assert!(socket_ok.accessible, "{socket_ok:?}");
        assert!(socket_ok.min_radial_clearance_mm > 3.0);

        let spanner_fail = check_tool_reach(&spanner_query, &[("housing_rib_far", &far_wall)])?;
        assert!(!spanner_fail.accessible, "{spanner_fail:?}");
        assert_eq!(spanner_fail.blocking_obstacles, vec!["housing_rib_far".to_owned()]);
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn iso_catalog_spans_m3_to_m36_with_monotonic_envelopes() {
    let cat = FastenerSize::catalog();
    assert_eq!(cat.first().map(|e| e.size_mm), Some(3.0));
    assert_eq!(cat.last().map(|e| e.size_mm), Some(36.0));
    let mut prev_s = 0.0;
    let mut prev_sock = 0.0;
    let mut prev_swing = 0.0;
    let mut prev_axial = 0.0;
    for entry in cat {
        assert!(entry.s_mm > prev_s);
        assert!(entry.socket_od_mm > prev_sock);
        assert!(entry.spanner_swing_mm > prev_swing);
        assert!(entry.axial_clearance_mm > prev_axial);
        prev_s = entry.s_mm;
        prev_sock = entry.socket_od_mm;
        prev_swing = entry.spanner_swing_mm;
        prev_axial = entry.axial_clearance_mm;
    }
}

#[test]
fn casting_wall_thickness_passes_10mm_and_flags_3mm_sand_cast_iron() {
    let res: Result<(), MeshError> = (|| {
        let spec = WallThicknessSpec::for_process(CastProcess::SandCastIron);
        assert!((spec.min_wall_mm - 6.0).abs() < 1e-9);
        assert!((spec.max_hotspot_ratio - 2.5).abs() < 1e-9);

        let good = make_hollow_box(Vec3::new(0.120, 0.120, 0.120), 0.010)?;
        let good_rep = audit_wall_thickness(&good, &spec)?;
        assert!(good_rep.pass, "{good_rep:?}");
        assert!(good_rep.sample_count >= 12);
        assert!((good_rep.min_measured_mm - 10.0).abs() < 0.05, "{good_rep:?}");
        assert!((good_rep.max_measured_mm - 10.0).abs() < 0.05, "{good_rep:?}");
        assert!(good_rep.hotspot_ratio <= 1.05, "{good_rep:?}");
        assert!(good_rep.thin_locations.is_empty());

        let thin = make_hollow_box(Vec3::new(0.120, 0.120, 0.120), 0.003)?;
        let thin_rep = audit_wall_thickness(&thin, &spec)?;
        assert!(!thin_rep.pass, "{thin_rep:?}");
        assert!((thin_rep.min_measured_mm - 3.0).abs() < 0.05, "{thin_rep:?}");
        assert!(!thin_rep.thin_locations.is_empty());

        let die_cast = WallThicknessSpec::for_process(CastProcess::DieCastAluminum);
        assert!((die_cast.min_wall_mm - 2.5).abs() < 1e-9);
        let die_rep = audit_wall_thickness(&thin, &die_cast)?;
        assert!(die_rep.pass, "{die_rep:?}");

        let inj = WallThicknessSpec::for_process(CastProcess::InjectionMold);
        assert!((inj.min_wall_mm - 1.0).abs() < 1e-9);
        assert!((inj.max_hotspot_ratio - 2.0).abs() < 1e-9);

        let cnc = WallThicknessSpec::for_process(CastProcess::CncMachined);
        assert!((cnc.min_wall_mm - 1.0).abs() < 1e-9);
        assert!((cnc.max_hotspot_ratio - 10.0).abs() < 1e-9);
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn sump_volume_below_plane_matches_exact_20_liters_and_wetted_area() {
    let res: Result<(), MeshError> = (|| {
        let sump = make_box(
            "sump.cavity",
            Vec3::new(0.5, 0.4, 0.3),
            Vec3::new(0.25, 0.2, 0.15),
        )?;
        let rep = compute_volume_below_plane(&sump, 0.10)?;
        assert!((rep.z_floor_m - 0.0).abs() < 1e-9, "{rep:?}");
        assert!((rep.z_level_m - 0.10).abs() < 1e-9, "{rep:?}");
        assert!((rep.volume_m3 - 0.020).abs() < 1e-6, "{rep:?}");
        assert!((rep.volume_liters - 20.0).abs() < 1e-3, "{rep:?}");
        let expected_wetted = 0.5 * 0.4 + 2.0 * (0.5 + 0.4) * 0.10;
        assert!((rep.wetted_area_m2 - expected_wetted).abs() < 1e-6, "{rep:?}");

        let empty_rep = compute_volume_below_plane(&sump, 0.0)?;
        assert_eq!(empty_rep.volume_liters, 0.0);
        assert_eq!(empty_rep.wetted_area_m2, 0.0);

        let full_rep = compute_volume_below_plane(&sump, 0.50)?;
        assert!((full_rep.volume_liters - 60.0).abs() < 1e-3, "{full_rep:?}");
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}
