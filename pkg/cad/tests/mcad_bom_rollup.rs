use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_cad::mcad::{
    format_bom_csv, rollup_bom, BomError, BomPart, InertiaTensor, MaterialSpec,
};

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn check(cond: bool, msg: &str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
}

#[test]
fn turbopump_bom_rollup_and_parallel_axis_theorem() -> Result<(), String> {
    let mut arena = BrepArena::new();
    let inconel = MaterialSpec::new("Inconel 718", Some("AMS 5666".to_owned()), 8190.0)
        .map_err(|err| err.to_string())?;
    let ti64 = MaterialSpec::new("Ti-6Al-4V", Some("AMS 4911".to_owned()), 4430.0)
        .map_err(|err| err.to_string())?;

    let hub_pose = Transform3::from_translation(Vec3::new(0.0, 0.0, 0.0))
        .map_err(|err| err.to_string())?;
    let hub_solid = arena
        .make_tube("turbopump.hub", 0.020, 0.050, 0.080, hub_pose)
        .map_err(|err| err.to_string())?;
    let hub = BomPart::from_solid(
        "TP-100",
        "Rotor Hub",
        "A",
        1,
        inconel,
        &arena,
        hub_solid,
    )
    .map_err(|err| err.to_string())?;

    let cap_a_pose = Transform3::from_translation(Vec3::new(0.100, 0.0, 0.040))
        .map_err(|err| err.to_string())?;
    let cap_a_solid = arena
        .make_box("turbopump.cap_a", Vec3::new(0.020, 0.040, 0.040), cap_a_pose)
        .map_err(|err| err.to_string())?;
    let cap_a = BomPart::from_solid(
        "TP-200",
        "Bearing Cap",
        "B",
        1,
        ti64.clone(),
        &arena,
        cap_a_solid,
    )
    .map_err(|err| err.to_string())?;

    let cap_b_pose = Transform3::from_translation(Vec3::new(-0.100, 0.0, 0.040))
        .map_err(|err| err.to_string())?;
    let cap_b_solid = arena
        .make_box("turbopump.cap_b", Vec3::new(0.020, 0.040, 0.040), cap_b_pose)
        .map_err(|err| err.to_string())?;
    let cap_b = BomPart::from_solid(
        "TP-200",
        "Bearing Cap",
        "B",
        1,
        ti64,
        &arena,
        cap_b_solid,
    )
    .map_err(|err| err.to_string())?;

    let rollup_a = rollup_bom("Turbopump Rotor Assy", &[cap_b.clone(), hub.clone(), cap_a.clone()])
        .map_err(|err| err.to_string())?;
    let rollup_b = rollup_bom("Turbopump Rotor Assy", &[hub.clone(), cap_a.clone(), cap_b.clone()])
        .map_err(|err| err.to_string())?;

    check(rollup_a.blake3_digest == rollup_b.blake3_digest, "digest must be order-independent")?;
    check(rollup_a.lines.len() == 2, "identical part/rev lines must merge")?;
    check(rollup_a.total_part_count == 3, "total part count must equal 3")?;

    let expected_mass = hub.total_mass_kg().map_err(|err| err.to_string())?
        + cap_a.total_mass_kg().map_err(|err| err.to_string())?
        + cap_b.total_mass_kg().map_err(|err| err.to_string())?;
    check(approx_eq(rollup_a.total_mass_kg, expected_mass, 1e-12), "total mass mismatch")?;
    check(approx_eq(rollup_a.center_of_mass_m.x, 0.0, 1e-12), "symmetric COM x must be 0")?;
    check(approx_eq(rollup_a.center_of_mass_m.y, 0.0, 1e-12), "symmetric COM y must be 0")?;
    check(approx_eq(rollup_a.center_of_mass_m.z, 0.040, 1e-12), "COM z must be 0.040")?;

    let cap_line = rollup_a.lines.get(1).ok_or("missing cap BOM line")?;
    check(cap_line.part_number == "TP-200", "lines must be sorted by part_number")?;
    check(cap_line.quantity == 2, "merged cap quantity must be 2")?;
    check(cap_line.topo_ids.len() == 2, "both TopoId provenance tags must be retained")?;

    let p = rollup_a.principal_inertia_kg_m2;
    check(p.x <= p.y && p.y <= p.z, "principal moments must be sorted ascending")?;
    check(p.x > 0.0, "principal moments must be strictly positive")?;

    let csv = format_bom_csv(&rollup_a).map_err(|err| err.to_string())?;
    check(csv.starts_with("part_number,revision,name,quantity,material,"), "csv header missing")?;
    check(csv.contains("TP-100,A,Rotor Hub,1,Inconel 718,AMS 5666,"), "csv missing hub row")?;
    check(csv.contains("TP-200,B,Bearing Cap,2,Ti-6Al-4V,AMS 4911,"), "csv missing cap row")?;

    Ok(())
}

#[test]
fn jacobi_principal_moments_handle_off_diagonal_tensor() -> Result<(), String> {
    let m = 3.0_f64;
    let tensor = InertiaTensor::from_components(m, m, 2.0 * m, -m, 0.0, 0.0)
        .map_err(|err| err.to_string())?;
    let principal = tensor.principal_moments().map_err(|err| err.to_string())?;
    check(approx_eq(principal.x, 0.0, 1e-12), "i1 must be 0")?;
    check(approx_eq(principal.y, 2.0 * m, 1e-12), "i2 must be 2m")?;
    check(approx_eq(principal.z, 2.0 * m, 1e-12), "i3 must be 2m")?;

    let shifted = InertiaTensor::ZERO
        .shifted_by_parallel_axis(m, Vec3::new(1.0, 1.0, 0.0))
        .map_err(|err| err.to_string())?;
    check(approx_eq(shifted.xx, m, 1e-12), "shifted xx")?;
    check(approx_eq(shifted.yy, m, 1e-12), "shifted yy")?;
    check(approx_eq(shifted.zz, 2.0 * m, 1e-12), "shifted zz")?;
    check(approx_eq(shifted.xy, -m, 1e-12), "shifted xy")?;
    Ok(())
}

#[test]
fn bom_rejects_invalid_and_conflicting_inputs() -> Result<(), String> {
    check(
        matches!(rollup_bom("Empty", &[]), Err(BomError::EmptyAssembly)),
        "expected EmptyAssembly",
    )?;
    check(
        matches!(MaterialSpec::new("Al", None, 0.0), Err(BomError::NonPositiveValue { .. })),
        "expected NonPositiveValue for density",
    )?;
    check(
        matches!(MaterialSpec::new("Al", None, f64::NAN), Err(BomError::NonFiniteValue { .. })),
        "expected NonFiniteValue for density",
    )?;

    let topo_a = TopoId::derive("bom.test", "part", "a").map_err(|err| err.to_string())?;
    let topo_b = TopoId::derive("bom.test", "part", "b").map_err(|err| err.to_string())?;
    let steel = MaterialSpec::new("4140", None, 7850.0).map_err(|err| err.to_string())?;
    let al = MaterialSpec::new("7075-T6", None, 2810.0).map_err(|err| err.to_string())?;
    let p1 = BomPart {
        part_number: "SH-01".to_owned(),
        name: "Drive Shaft".to_owned(),
        revision: "A".to_owned(),
        quantity: 1,
        material: steel,
        volume_m3: 1e-4,
        surface_area_m2: 0.02,
        centroid_m: Vec3::ZERO,
        inertia_about_centroid: InertiaTensor::from_diagonal(Vec3::new(1e-4, 1e-4, 5e-5))
            .map_err(|err| err.to_string())?,
        topo_id: topo_a,
    };
    let mut p2 = p1.clone();
    p2.material = al;
    p2.topo_id = topo_b;
    check(
        matches!(rollup_bom("Gearbox", &[p1, p2]), Err(BomError::ConflictingPart { .. })),
        "expected ConflictingPart",
    )?;
    Ok(())
}
