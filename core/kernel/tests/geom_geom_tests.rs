use std::f64::consts::PI;

use arc_kernel::geom::{
    Aabb3, BrepArena, GeomError, MassProperties, SolidId, SplitAxis, SplitResult, TopoId,
    Transform3, Vec3, TOPO_DOMAIN,
};

fn build_rotor_assembly(
    shaft_r: f64,
    shaft_len: f64,
) -> Result<(BrepArena, [SolidId; 4]), GeomError> {
    let mut arena = BrepArena::new();
    let shaft = arena.make_cylinder("turbopump.shaft", shaft_r, shaft_len, Transform3::IDENTITY)?;
    let hub = arena.make_tube(
        "turbopump.rotor_hub",
        shaft_r,
        shaft_r * 2.4,
        0.085,
        Transform3::from_translation(Vec3::new(0.0, 0.0, 0.06))?,
    )?;
    let housing = arena.make_tube(
        "turbopump.housing",
        shaft_r * 2.6,
        shaft_r * 3.1,
        0.14,
        Transform3::from_translation(Vec3::new(0.0, 0.0, 0.03))?,
    )?;
    let diffuser = arena.make_frustum(
        "turbopump.diffuser_cone",
        0.072,
        0.038,
        0.095,
        Transform3::from_translation(Vec3::new(0.0, 0.0, shaft_len))?,
    )?;
    Ok((arena, [shaft, hub, housing, diffuser]))
}

type TopoPair = (Vec<TopoId>, Vec<TopoId>);

fn collect_face_topos(
    arena_a: &BrepArena,
    solids_a: [SolidId; 4],
    arena_b: &BrepArena,
    solids_b: [SolidId; 4],
) -> Result<Vec<TopoPair>, GeomError> {
    let mut pairs = Vec::with_capacity(4);
    for (sa, sb) in solids_a.iter().zip(solids_b.iter()) {
        let fa = arena_a.active_faces(*sa)?.into_iter().map(|f| f.topo.id).collect();
        let fb = arena_b.active_faces(*sb)?.into_iter().map(|f| f.topo.id).collect();
        pairs.push((fa, fb));
    }
    Ok(pairs)
}

#[test]
fn topo_ids_survive_diameter_and_length_edits() {
    let outcome = (|| -> Result<(Vec<TopoPair>, bool, bool), GeomError> {
        let (arena_a, solids_a) = build_rotor_assembly(0.018, 0.220)?;
        let (arena_b, solids_b) = build_rotor_assembly(0.024, 0.295)?;
        let pairs = collect_face_topos(&arena_a, solids_a, &arena_b, solids_b)?;
        let side_id = TopoId::derive("turbopump.shaft", "cylinder.side", "outer")?;
        Ok((
            pairs,
            arena_a.find_face_by_topo(side_id).is_some(),
            arena_b.find_face_by_topo(side_id).is_some(),
        ))
    })();

    assert_eq!(TOPO_DOMAIN, "arc.geom.topo.0.1.0");
    assert!(outcome.is_ok(), "{outcome:?}");
    if let Ok((pairs, found_a, found_b)) = outcome {
        for (fa, fb) in pairs {
            assert_eq!(fa, fb);
        }
        assert!(found_a);
        assert!(found_b);
    }
}

#[derive(Debug)]
struct SplitCheck {
    side_id: TopoId,
    split_sa: SplitResult,
    split_sb: SplitResult,
    child0_parent: Option<TopoId>,
    child0_gen: u32,
    split_ha: SplitResult,
    split_hb: SplitResult,
    shaft_area_diff: f64,
    hub_area_diff: f64,
    shaft_vol_a: f64,
    shaft_vol_b: f64,
    double_split_superseded: bool,
}

fn run_split_check() -> Result<SplitCheck, GeomError> {
    let (mut arena_a, [shaft_a, hub_a, _, _]) = build_rotor_assembly(0.018, 0.220)?;
    let (mut arena_b, [shaft_b, hub_b, _, _]) = build_rotor_assembly(0.025, 0.310)?;

    let side_id = TopoId::derive("turbopump.shaft", "cylinder.side", "outer")?;
    let bore_id = TopoId::derive("turbopump.rotor_hub", "tube.wall.inner", "bore")?;

    let fa_side = arena_a
        .find_face_by_topo(side_id)
        .ok_or(GeomError::EmptyTopoField { field: "fa_side" })?
        .id;
    let fb_side = arena_b
        .find_face_by_topo(side_id)
        .ok_or(GeomError::EmptyTopoField { field: "fb_side" })?
        .id;
    let fa_bore = arena_a
        .find_face_by_topo(bore_id)
        .ok_or(GeomError::EmptyTopoField { field: "fa_bore" })?
        .id;
    let fb_bore = arena_b
        .find_face_by_topo(bore_id)
        .ok_or(GeomError::EmptyTopoField { field: "fb_bore" })?
        .id;

    let split_sa = arena_a.split_face("op.split_bearing_journal", fa_side, SplitAxis::Axial(0.4))?;
    let split_sb = arena_b.split_face("op.split_bearing_journal", fb_side, SplitAxis::Axial(0.4))?;
    let (child0_parent, child0_gen) = {
        let child0 = arena_a.face(split_sa.children[0])?;
        (child0.topo.parent, child0.topo.generation)
    };

    let split_ha = arena_a.split_face("op.split_keyway", fa_bore, SplitAxis::Azimuthal(0.25))?;
    let split_hb = arena_b.split_face("op.split_keyway", fb_bore, SplitAxis::Azimuthal(0.25))?;

    let mp_shaft = arena_a.mass_properties(shaft_a)?;
    let area_sum_shaft = arena_a.face_area_sum(shaft_a)?;
    let mp_hub = arena_a.mass_properties(hub_a)?;
    let area_sum_hub = arena_a.face_area_sum(hub_a)?;
    let mp_shaft_b = arena_b.mass_properties(shaft_b)?;
    let double_split = arena_a.split_face("op.resplit", fa_side, SplitAxis::Axial(0.5));
    let _hub_b_ref = hub_b;

    Ok(SplitCheck {
        side_id,
        split_sa,
        split_sb,
        child0_parent,
        child0_gen,
        split_ha,
        split_hb,
        shaft_area_diff: (mp_shaft.surface_area - area_sum_shaft).abs(),
        hub_area_diff: (mp_hub.surface_area - area_sum_hub).abs(),
        shaft_vol_a: mp_shaft.volume,
        shaft_vol_b: mp_shaft_b.volume,
        double_split_superseded: matches!(double_split, Err(GeomError::FaceAlreadySuperseded { .. })),
    })
}

#[test]
fn split_face_is_deterministic_and_conserves_area() {
    let outcome = run_split_check();
    assert!(outcome.is_ok(), "{outcome:?}");
    if let Ok(check) = outcome {
        assert_eq!(check.split_sa.parent_topo_id, check.side_id);
        assert_eq!(check.split_sa.child_topo_ids, check.split_sb.child_topo_ids);
        assert_ne!(check.split_sa.child_topo_ids[0], check.split_sa.child_topo_ids[1]);
        assert_eq!(check.child0_parent, Some(check.side_id));
        assert_eq!(check.child0_gen, 1);
        assert_eq!(check.split_ha.child_topo_ids, check.split_hb.child_topo_ids);
        assert!(check.shaft_area_diff < 1e-12);
        assert!(check.hub_area_diff < 1e-12);
        assert!(check.shaft_vol_b > check.shaft_vol_a);
        assert!(check.double_split_superseded);
    }
}

#[derive(Debug)]
struct MassCheck {
    cyl: MassProperties,
    housing: MassProperties,
    housing_area_sum: f64,
    frustum: MassProperties,
    frustum_area_sum: f64,
}

fn run_mass_check(r: f64, h: f64, r1: f64, r2: f64, fh: f64) -> Result<MassCheck, GeomError> {
    let mut arena = BrepArena::new();
    let rot = Transform3::from_axis_angle(Vec3::UNIT_Y, PI * 0.5, Vec3::new(0.1, 0.2, 0.3))?;
    let cyl = arena.make_cylinder("injector.manifold_pin", r, h, rot)?;
    let cyl_mp = arena.mass_properties(cyl)?;

    let housing = arena.make_box(
        "actuator.housing",
        Vec3::new(0.120, 0.080, 0.060),
        Transform3::IDENTITY,
    )?;
    let housing_mp = arena.mass_properties(housing)?;
    let housing_area_sum = arena.face_area_sum(housing)?;

    let frustum = arena.make_frustum("nozzle.adapter", r1, r2, fh, Transform3::IDENTITY)?;
    let frustum_mp = arena.mass_properties(frustum)?;
    let frustum_area_sum = arena.face_area_sum(frustum)?;

    Ok(MassCheck {
        cyl: cyl_mp,
        housing: housing_mp,
        housing_area_sum,
        frustum: frustum_mp,
        frustum_area_sum,
    })
}

#[test]
fn analytic_mass_properties_and_se3_rotation() {
    let r = 0.025;
    let h = 0.160;
    let r1 = 0.072;
    let r2 = 0.036;
    let fh = 0.090;
    let outcome = run_mass_check(r, h, r1, r2, fh);
    assert!(outcome.is_ok(), "{outcome:?}");
    if let Ok(check) = outcome {
        let expected_v = PI * r * r * h;
        let expected_a = 2.0 * PI * r * r + 2.0 * PI * r * h;
        let expected_ixy = expected_v * (3.0 * r * r + h * h) / 12.0;
        let expected_izz = 0.5 * expected_v * r * r;
        assert!((check.cyl.volume - expected_v).abs() < 1e-12);
        assert!((check.cyl.surface_area - expected_a).abs() < 1e-12);
        assert!(check.cyl.centroid.distance(Vec3::new(0.1 + 0.5 * h, 0.2, 0.3)) < 1e-12);
        assert!((check.cyl.inertia_diag.x - expected_izz).abs() < 1e-12);
        assert!((check.cyl.inertia_diag.y - expected_ixy).abs() < 1e-12);
        assert!((check.cyl.inertia_diag.z - expected_ixy).abs() < 1e-12);

        assert!((check.housing.volume - 0.120 * 0.080 * 0.060).abs() < 1e-12);
        assert!((check.housing.surface_area - check.housing_area_sum).abs() < 1e-12);

        let exp_fv = PI * fh * (r1 * r1 + r1 * r2 + r2 * r2) / 3.0;
        let exp_fzc =
            0.25 * fh * (r1 * r1 + 2.0 * r1 * r2 + 3.0 * r2 * r2) / (r1 * r1 + r1 * r2 + r2 * r2);
        assert!((check.frustum.volume - exp_fv).abs() < 1e-12);
        assert!((check.frustum.surface_area - check.frustum_area_sum).abs() < 1e-12);
        assert!((check.frustum.centroid.z - exp_fzc).abs() < 1e-12);
    }
}

#[test]
fn rejects_invalid_inputs_and_preserves_aabb_queries() {
    let mut arena = BrepArena::new();
    assert!(matches!(
        arena.make_tube("bad.tube", 0.04, 0.02, 0.1, Transform3::IDENTITY),
        Err(GeomError::InvalidTubeRadii { .. })
    ));
    assert!(matches!(
        arena.make_cylinder("bad.cyl", 0.0, 0.1, Transform3::IDENTITY),
        Err(GeomError::NonPositiveDimension { .. })
    ));
    assert!(matches!(
        Transform3::try_new([Vec3::UNIT_X, Vec3::UNIT_Y, -Vec3::UNIT_Z], Vec3::ZERO),
        Err(GeomError::InvalidTransform)
    ));
    let boxes = (|| -> Result<(Aabb3, Aabb3, Aabb3), GeomError> {
        Ok((
            Aabb3::try_new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1, 0.1, 0.1))?,
            Aabb3::try_new(Vec3::new(0.09, 0.05, 0.05), Vec3::new(0.2, 0.15, 0.15))?,
            Aabb3::try_new(Vec3::new(0.3, 0.0, 0.0), Vec3::new(0.4, 0.1, 0.1))?,
        ))
    })();
    assert!(boxes.is_ok(), "{boxes:?}");
    if let Ok((a, b, c)) = boxes {
        assert!(a.intersects(b));
        assert!(!a.intersects(c));
        assert!((a.distance_sq_to_aabb(c) - 0.04).abs() < 1e-12);
        assert!(a.ray_intersect(Vec3::new(0.05, 0.05, 0.05), Vec3::UNIT_X, f64::NAN).is_none());
        assert!(a.ray_intersect(Vec3::new(f64::NAN, 0.05, 0.05), Vec3::UNIT_X, 10.0).is_none());
        assert!(a.ray_intersect(Vec3::new(0.05, 0.05, 0.05), Vec3::new(f64::NAN, 0.0, 0.0), 10.0).is_none());
    }

    let huge_dir = Vec3::new(1.0e200, 0.0, 0.0).try_normalize();
    assert_eq!(huge_dir, Ok(Vec3::UNIT_X));

    let extreme_box = Aabb3::try_new(
        Vec3::new(1.0e308, 0.0, 0.0),
        Vec3::new(1.5e308, 2.0, 4.0),
    );
    assert!(extreme_box.is_ok());
    if let Ok(b) = extreme_box {
        let c = b.center();
        assert!(c.is_finite());
        assert!((c.x - 1.25e308).abs() <= 1.0e293);
        assert!((c.y - 1.0).abs() < 1e-12);
        assert!((c.z - 2.0).abs() < 1e-12);
    }
}
