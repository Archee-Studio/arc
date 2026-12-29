use std::f64::consts::PI;

use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_kernel::mesh::{
    brep, ray_triangle, skin, tessellate_solid, triangle_unit_normal, validate_watertight, Detail,
    Lbvh, MeshError, TessOptions, TriMesh, WatertightReport,
};
use arc_kernel::solid::{Leaf, Outline, Pose, Shape, V3};

fn default_opts() -> TessOptions {
    TessOptions { chord_tol: 5e-5, angular_tol_rad: PI / 24.0 }
}

#[derive(Debug)]
struct SolidMeshCheck {
    label: &'static str,
    expected_euler: i64,
    report: WatertightReport,
    analytic_volume: f64,
    mesh_volume: f64,
}

fn run_primitive_checks() -> Result<Vec<SolidMeshCheck>, MeshError> {
    let mut arena = BrepArena::new();
    let shaft = arena.make_cylinder("turbopump.shaft", 0.018, 0.220, Transform3::IDENTITY)?;
    let hub = arena.make_tube("turbopump.rotor_hub", 0.018, 0.046, 0.085, Transform3::IDENTITY)?;
    let diffuser =
        arena.make_frustum("turbopump.diffuser", 0.072, 0.036, 0.095, Transform3::IDENTITY)?;
    let sharp_cone =
        arena.make_frustum("injector.pintle_tip", 0.012, 0.0, 0.035, Transform3::IDENTITY)?;
    let housing = arena.make_box(
        "actuator.housing",
        Vec3::new(0.120, 0.080, 0.060),
        Transform3::IDENTITY,
    )?;

    let mut out = Vec::with_capacity(5);
    for (solid, expected_euler, label) in [
        (shaft, 2_i64, "shaft"),
        (hub, 0_i64, "hub"),
        (diffuser, 2_i64, "diffuser"),
        (sharp_cone, 2_i64, "pintle_tip"),
        (housing, 2_i64, "housing"),
    ] {
        let mesh = tessellate_solid(&arena, solid, default_opts())?;
        let report = validate_watertight(&mesh)?;
        let mp = arena.mass_properties(solid)?;
        let mesh_volume = mesh.signed_volume()?;
        out.push(SolidMeshCheck {
            label,
            expected_euler,
            report,
            analytic_volume: mp.volume,
            mesh_volume,
        });
    }
    Ok(out)
}

#[test]
fn turbopump_primitives_tessellate_watertight_with_exact_euler() {
    let outcome = run_primitive_checks();
    assert!(outcome.is_ok(), "{outcome:?}");
    if let Ok(checks) = outcome {
        for c in checks {
            assert!(c.report.is_watertight, "{} not watertight: {:?}", c.label, c.report);
            assert!(c.report.is_oriented_manifold, "{} bad orientation: {:?}", c.label, c.report);
            assert_eq!(c.report.euler_characteristic, c.expected_euler, "{} euler", c.label);
            assert!(c.mesh_volume > 0.0, "{} negative volume {}", c.label, c.mesh_volume);
            let rel_err = (c.mesh_volume - c.analytic_volume).abs() / c.analytic_volume;
            assert!(rel_err < 0.01, "{} vol rel err {rel_err}", c.label);
        }
    }
}

#[derive(Debug)]
struct ClashCheck {
    broad_clashes: Vec<(usize, usize)>,
    narrow_clash_count: usize,
    clear_clash_count: usize,
    nearest: Option<(usize, f64)>,
}

fn run_clash_check() -> Result<ClashCheck, MeshError> {
    let mut arena = BrepArena::new();
    let housing_a = arena.make_box(
        "actuator.housing_a",
        Vec3::new(0.120, 0.080, 0.060),
        Transform3::IDENTITY,
    )?;
    let manifold_clash = arena.make_tube(
        "injector.manifold_clash",
        0.015,
        0.030,
        0.100,
        Transform3::from_translation(Vec3::new(0.050, 0.0, -0.050))?,
    )?;
    let manifold_clear = arena.make_tube(
        "injector.manifold_clear",
        0.015,
        0.030,
        0.100,
        Transform3::from_translation(Vec3::new(0.180, 0.0, -0.050))?,
    )?;

    let aabb_a = arena.solid(housing_a)?.aabb;
    let aabb_b = arena.solid(manifold_clash)?.aabb;
    let aabb_c = arena.solid(manifold_clear)?.aabb;

    let broad_bvh = Lbvh::from_aabbs(&[aabb_a, aabb_b, aabb_c])?;
    let broad_clashes = broad_bvh.find_clashes();

    let mesh_a = tessellate_solid(&arena, housing_a, default_opts())?;
    let mesh_b = tessellate_solid(&arena, manifold_clash, default_opts())?;
    let mesh_c = tessellate_solid(&arena, manifold_clear, default_opts())?;
    let bvh_a = Lbvh::from_mesh(&mesh_a)?;
    let bvh_b = Lbvh::from_mesh(&mesh_b)?;
    let bvh_c = Lbvh::from_mesh(&mesh_c)?;

    let clashes = bvh_a.find_mesh_clashes(&mesh_a, &bvh_b, &mesh_b)?;
    let clear = bvh_a.find_mesh_clashes(&mesh_a, &bvh_c, &mesh_c)?;
    let nearest = broad_bvh.min_distance_to_aabb(aabb_c);

    Ok(ClashCheck {
        broad_clashes,
        narrow_clash_count: clashes.len(),
        clear_clash_count: clear.len(),
        nearest,
    })
}

#[test]
fn actuator_housing_and_manifold_clash_detection() {
    let outcome = run_clash_check();
    assert!(outcome.is_ok(), "{outcome:?}");
    if let Ok(check) = outcome {
        assert_eq!(check.broad_clashes, vec![(0, 1)]);
        assert!(check.narrow_clash_count > 0);
        assert_eq!(check.clear_clash_count, 0);
        assert!(check.nearest.is_some());
        if let Some((idx, dist)) = check.nearest {
            assert_eq!(idx, 2);
            assert!(dist.abs() < 1e-12);
        }
    }
}

fn run_concentric_check() -> Result<(Vec<(usize, usize)>, WatertightReport), MeshError> {
    let mut arena = BrepArena::new();
    let shaft = arena.make_cylinder("rotor.shaft", 0.018, 0.120, Transform3::IDENTITY)?;
    let hub = arena.make_tube("rotor.hub", 0.020, 0.044, 0.120, Transform3::IDENTITY)?;
    let housing = arena.make_tube("rotor.housing", 0.048, 0.062, 0.120, Transform3::IDENTITY)?;

    let boxes = [
        arena.solid(shaft)?.aabb,
        arena.solid(hub)?.aabb,
        arena.solid(housing)?.aabb,
    ];
    let bvh = Lbvh::from_aabbs(&boxes)?;
    let clashes = bvh.find_clashes();

    let mesh = tessellate_solid(&arena, shaft, default_opts())?;
    let rep = validate_watertight(&mesh)?;
    Ok((clashes, rep))
}

#[test]
fn concentric_rotor_aabbs_stay_consistent() {
    let outcome = run_concentric_check();
    assert!(outcome.is_ok(), "{outcome:?}");
    if let Ok((clashes, rep)) = outcome {
        assert_eq!(clashes, vec![(0, 1), (0, 2), (1, 2)]);
        assert!(rep.is_oriented_manifold, "{rep:?}");
        assert_eq!(rep.euler_characteristic, 2);
    }
}

#[test]
fn ray_triangle_and_clash_handle_micro_scale_triangles() -> Result<(), String> {
    let micro = [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1e-6, 0.0, 0.0),
        Vec3::new(0.0, 1e-6, 0.0),
    ];
    let hit = ray_triangle(
        Vec3::new(2e-7, 2e-7, 1e-6),
        Vec3::new(0.0, 0.0, -1.0),
        micro,
        1.0,
    );
    let Some(t) = hit else {
        return Err("expected ray hit on micro-scale triangle".to_owned());
    };
    if (t - 1e-6).abs() >= 1e-18 {
        return Err(format!("unexpected ray hit distance: {t}"));
    }
    let micro_n = triangle_unit_normal(micro);
    if micro_n != Some(Vec3::UNIT_Z) {
        return Err(format!("unexpected micro normal: {micro_n:?}"));
    }

    let tag_a = TopoId::derive("mems.a", "face", "0").map_err(|e| e.to_string())?;
    let tag_b = TopoId::derive("mems.b", "face", "0").map_err(|e| e.to_string())?;
    let mut mesh_a = TriMesh::default();
    let a0 = mesh_a.push_vertex(Vec3::new(0.0, 0.0, 0.0)).map_err(|e| e.to_string())?;
    let a1 = mesh_a.push_vertex(Vec3::new(5e-5, 0.0, 0.0)).map_err(|e| e.to_string())?;
    let a2 = mesh_a.push_vertex(Vec3::new(0.0, 5e-5, 0.0)).map_err(|e| e.to_string())?;
    mesh_a.push_triangle([a0, a1, a2], tag_a).map_err(|e| e.to_string())?;

    let mut mesh_b = TriMesh::default();
    let b0 = mesh_b
        .push_vertex(Vec3::new(1.5e-5, 1.5e-5, -2.5e-5))
        .map_err(|e| e.to_string())?;
    let b1 = mesh_b
        .push_vertex(Vec3::new(1.5e-5, 1.5e-5, 2.5e-5))
        .map_err(|e| e.to_string())?;
    let b2 = mesh_b
        .push_vertex(Vec3::new(1.5e-5, -2.5e-5, 0.0))
        .map_err(|e| e.to_string())?;
    mesh_b.push_triangle([b0, b1, b2], tag_b).map_err(|e| e.to_string())?;

    let bvh_a = Lbvh::from_mesh(&mesh_a).map_err(|e| e.to_string())?;
    let bvh_b = Lbvh::from_mesh(&mesh_b).map_err(|e| e.to_string())?;
    let clashes = bvh_a
        .find_mesh_clashes(&mesh_a, &bvh_b, &mesh_b)
        .map_err(|e| e.to_string())?;
    if clashes.len() != 1 {
        return Err(format!("expected 1 clash, got {}", clashes.len()));
    }
    Ok(())
}

#[test]
fn brep_shell_volume_accurate_far_from_origin() {
    let outline = Outline::polygon(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
    let shape = Shape::Extrude {
        outline,
        length: 1.0,
    };
    let leaf = Leaf::new("far.box", shape, Pose::shift(V3::new(1.0e6, 1.0e6, 1.0e6)));
    let s = skin(&leaf, 1.0, Detail { sag: 0.1, fair: false });
    let b = brep(&s);
    assert_eq!(b.shells.len(), 1);
    if let Some(shell) = b.shells.first() {
        assert!((shell.volume - 1.0).abs() < 1e-9, "vol {}", shell.volume);
    }
}
