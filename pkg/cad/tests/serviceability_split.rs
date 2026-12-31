#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::f64::consts::PI;
use std::path::{Path, PathBuf};

use arc_cad::mcad::serviceability::{
    audit_hand_access, audit_lifting_cog, audit_wrench_swing, AccessEnvelopeKind, DinWrenchSpec,
    HandAccessQuery, LiftingEye, MassBody, WrenchEnd, WrenchProfile, WrenchSwingQuery,
    DEFAULT_MAX_LIFT_TILT_DEG, DIN_WRENCH_CATALOG, ISO_15534_FLAT_HAND_DEPTH_MM,
    ISO_15534_INDEX_FINGER_DEPTH_MM, ISO_2860_BARE_HAND_DIA_MM, ISO_2860_GLOVED_HAND_DIA_MM,
    ISO_2860_SINGLE_ARM_DIA_MM,
};
use arc_cad::mcad::skin_to_trimesh;
use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{skin_of, tessellate_solid, MeshError, TessOptions, TriMesh};
use arc_machine::machine;

type Failure = Box<dyn std::error::Error>;

fn make_box(name: &str, size: Vec3, center: Vec3) -> Result<TriMesh, MeshError> {
    let mut arena = BrepArena::new();
    let solid = arena.make_box(name, size, Transform3::from_translation(center)?)?;
    tessellate_solid(&arena, solid, TessOptions { chord_tol: 5e-5, angular_tol_rad: PI / 24.0 })
}

#[test]
fn din_wrench_catalog_covers_m6_to_m24_monotonically() {
    assert_eq!(DIN_WRENCH_CATALOG.len(), 8);
    let threads = [6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 20.0, 24.0];
    let (mut ps, mut pl, mut po, mut pr, mut pd) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (spec, &t) in DinWrenchSpec::catalog().iter().zip(&threads) {
        assert!((spec.thread_mm - t).abs() < 1e-9);
        assert!(spec.across_flats_mm > ps && spec.wrench_len_mm > pl);
        assert!(spec.open_head_width_mm > po && spec.ring_head_od_mm > pr && spec.socket_d1_mm > pd);
        assert!(spec.socket_len_mm >= 38.0);
        (ps, pl, po, pr, pd) = (spec.across_flats_mm, spec.wrench_len_mm, spec.open_head_width_mm, spec.ring_head_od_mm, spec.socket_d1_mm);
    }
    let m14 = DinWrenchSpec::lookup(14.0);
    assert!(m14.is_some_and(|s| (s.across_flats_mm - 21.0).abs() < 1e-9 && (s.open_head_width_mm - 44.5).abs() < 1e-9));
    assert!(m14.is_some_and(|s| (s.ring_head_od_mm - 30.7).abs() < 1e-9 && (s.socket_d1_mm - 29.2).abs() < 1e-9));
    assert!(m14.is_some_and(|s| (s.socket_len_mm - 41.5).abs() < 1e-9));
    assert!(DinWrenchSpec::lookup(99.0).is_none());
}

#[test]
fn m14_wrench_swing_distinguishes_open_air_60deg_block_and_30deg_pass() -> Result<(), Failure> {
    let q = |profile, end, knuckle| WrenchSwingQuery {
        fastener_id: "bolt.m14_flange".to_owned(),
        thread_mm: 14.0,
        head_origin: [0.0, 0.0, 0.0],
        axis_dir: [0.0, 0.0, 1.0],
        start_dir: Some([1.0, 0.0, 0.0]),
        start_angle_deg: 0.0,
        profile,
        end,
        exposed_bolt_mm: 6.0,
        include_knuckle_margin: knuckle,
    };
    let open = audit_wrench_swing(&q(WrenchProfile::SixPoint, WrenchEnd::OpenEnd, false), &[])?;
    assert!(open.pass && open.min_clearance_mm.is_infinite() && open.colliding_obstacle.is_none());
    assert!((open.swing_arc_deg - 60.0).abs() < 1e-9);

    let a = 45.0_f64.to_radians();
    let rib = make_box("housing.rib_45deg", Vec3::new(0.020, 0.020, 0.080), Vec3::new(0.140 * a.cos(), 0.140 * a.sin(), 0.020))?;
    let r60 = audit_wrench_swing(&q(WrenchProfile::SixPoint, WrenchEnd::OpenEnd, false), &[("housing_rib", &rib)])?;
    assert!(!r60.pass && !r60.wrench_pass && r60.socket_pass);
    assert_eq!(r60.colliding_obstacle.as_deref(), Some("housing_rib"));
    assert_eq!(r60.wrench_blockers, vec!["housing_rib".to_owned()]);

    let r30 = audit_wrench_swing(&q(WrenchProfile::TwelvePoint, WrenchEnd::RingEnd, false), &[("housing_rib", &rib)])?;
    assert!(r30.pass && r30.min_wrench_clearance_mm > 20.0 && r30.min_socket_clearance_mm > 100.0, "{r30:?}");

    let r30_gloved = audit_wrench_swing(&q(WrenchProfile::TwelvePoint, WrenchEnd::RingEnd, true), &[("housing_rib", &rib)])?;
    assert!(!r30_gloved.wrench_pass && r30_gloved.min_wrench_clearance_mm < 0.0, "{r30_gloved:?}");

    let close = make_box("housing.close_boss", Vec3::new(0.010, 0.020, 0.060), Vec3::new(-0.0205, 0.0, 0.030))?;
    let sb = audit_wrench_swing(&q(WrenchProfile::TwelvePoint, WrenchEnd::RingEnd, false), &[("close_boss", &close)])?;
    assert!(!sb.socket_pass && sb.wrench_pass && !sb.pass, "{sb:?}");
    assert_eq!(sb.socket_blockers, vec!["close_boss".to_owned()]);
    Ok(())
}

#[test]
fn iso_15534_and_2860_hand_access_checks_bare_gloved_and_flat_hand() -> Result<(), Failure> {
    assert!((ISO_2860_BARE_HAND_DIA_MM - 110.0).abs() < 1e-9);
    assert!((ISO_2860_GLOVED_HAND_DIA_MM - 150.0).abs() < 1e-9);
    assert!((ISO_2860_SINGLE_ARM_DIA_MM - 200.0).abs() < 1e-9);

    let left = make_box("hatch.left_wall", Vec3::new(0.020, 0.300, 0.200), Vec3::new(-0.075, 0.0, 0.060))?;
    let right = make_box("hatch.right_wall", Vec3::new(0.020, 0.300, 0.200), Vec3::new(0.075, 0.0, 0.060))?;
    let obs = [("hatch_left", &left), ("hatch_right", &right)];
    let mk = |id: &str, depth_mm, envelope| HandAccessQuery {
        port_id: id.to_owned(), port_origin: [0.0, 0.0, 0.0], approach_dir: [0.0, 0.0, 1.0],
        width_axis: Some([1.0, 0.0, 0.0]), depth_mm, envelope,
    };

    let bare = audit_hand_access(&mk("hatch", 100.0, AccessEnvelopeKind::BareHandOpening), &obs)?;
    assert!(bare.pass && (bare.min_clearance_mm - 10.0).abs() < 0.5, "{bare:?}");

    let gloved = audit_hand_access(&mk("hatch", 100.0, AccessEnvelopeKind::GlovedHandOpening), &obs)?;
    assert!(!gloved.pass && !gloved.corridor_pass && gloved.blocking_obstacles.contains(&"hatch_left".to_owned()));

    let flat_ok = audit_hand_access(&mk("slot", ISO_15534_FLAT_HAND_DEPTH_MM - 8.0, AccessEnvelopeKind::FlatHandFourFinger), &obs)?;
    assert!(flat_ok.pass, "{flat_ok:?}");

    let flat_deep = audit_hand_access(&mk("slot", ISO_15534_FLAT_HAND_DEPTH_MM + 12.0, AccessEnvelopeKind::FlatHandFourFinger), &obs)?;
    assert!(!flat_deep.depth_pass && !flat_deep.pass);

    let finger = audit_hand_access(&mk("breather", ISO_15534_INDEX_FINGER_DEPTH_MM - 4.0, AccessEnvelopeKind::IndexFinger), &obs)?;
    assert!(finger.pass, "{finger:?}");
    Ok(())
}

#[test]
fn lifting_cog_checks_balanced_tipped_overhanging_and_polygon_eyes() -> Result<(), Failure> {
    let body = make_box("main", Vec3::new(0.400, 0.200, 0.200), Vec3::ZERO)?;
    let pair = [
        LiftingEye { name: "eye_l".to_owned(), position_m: [-0.150, 0.0, 0.200] },
        LiftingEye { name: "eye_r".to_owned(), position_m: [0.150, 0.0, 0.200] },
    ];
    let ok = audit_lifting_cog(&[MassBody { name: "main", mesh: &body, density_kg_m3: 7850.0 }], &pair, [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG)?;
    assert!(ok.pass && ok.cog_inside_span && ok.tilt_deg < 1e-6, "{ok:?}");
    assert!((ok.total_mass_kg - 0.016 * 7850.0).abs() < 1e-3);
    if let (Some(a), Some(b)) = (ok.load_shares.first(), ok.load_shares.get(1)) {
        assert!((a.fraction - 0.5).abs() < 1e-6 && (b.fraction - 0.5).abs() < 1e-6);
    }

    let side = make_box("motor", Vec3::new(0.150, 0.150, 0.150), Vec3::new(0.0, 0.120, 0.0))?;
    let tipped = audit_lifting_cog(
        &[MassBody { name: "main", mesh: &body, density_kg_m3: 7200.0 }, MassBody { name: "motor", mesh: &side, density_kg_m3: 7850.0 }],
        &pair, [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG,
    )?;
    assert!(!tipped.pass && tipped.cog_inside_span && tipped.tilt_deg > DEFAULT_MAX_LIFT_TILT_DEG, "{tipped:?}");

    let overhang = audit_lifting_cog(
        &[MassBody { name: "main", mesh: &body, density_kg_m3: 7850.0 }],
        &[LiftingEye { name: "l".to_owned(), position_m: [-0.3, 0.0, 0.2] }, LiftingEye { name: "r".to_owned(), position_m: [-0.1, 0.0, 0.2] }],
        [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG,
    )?;
    assert!(!overhang.pass && !overhang.cog_inside_span, "{overhang:?}");

    let low = audit_lifting_cog(
        &[MassBody { name: "main", mesh: &body, density_kg_m3: 7850.0 }],
        &[LiftingEye { name: "l".to_owned(), position_m: [-0.15, 0.0, -0.05] }, LiftingEye { name: "r".to_owned(), position_m: [0.15, 0.0, -0.05] }],
        [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG,
    )?;
    assert!(!low.pass && low.vertical_drop_mm < 0.0, "{low:?}");

    let tri = audit_lifting_cog(
        &[MassBody { name: "main", mesh: &body, density_kg_m3: 7850.0 }],
        &[
            LiftingEye { name: "a".to_owned(), position_m: [-0.2, -0.1, 0.2] },
            LiftingEye { name: "b".to_owned(), position_m: [0.2, -0.1, 0.2] },
            LiftingEye { name: "c".to_owned(), position_m: [0.0, 0.2, 0.2] },
        ],
        [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG,
    )?;
    assert!(tri.pass && tri.cog_inside_span && (tri.load_shares.iter().map(|s| s.fraction).sum::<f64>() - 1.0).abs() < 1e-6);

    let quad = audit_lifting_cog(
        &[MassBody { name: "main", mesh: &body, density_kg_m3: 7850.0 }],
        &[
            LiftingEye { name: "fl".to_owned(), position_m: [-0.2, -0.1, 0.2] },
            LiftingEye { name: "fr".to_owned(), position_m: [0.2, -0.1, 0.2] },
            LiftingEye { name: "rl".to_owned(), position_m: [-0.2, 0.1, 0.2] },
            LiftingEye { name: "rr".to_owned(), position_m: [0.2, 0.1, 0.2] },
        ],
        [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG,
    )?;
    assert!(quad.pass && quad.tilt_deg < 1e-6 && quad.load_shares.iter().all(|s| (s.fraction - 0.25).abs() < 1e-6));
    Ok(())
}

fn read_arcl_from_root(root: &Path, req: &str) -> Option<String> {
    [PathBuf::from(req), root.join(req), root.join("split").join(req)]
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| std::fs::read_to_string(p).ok())
}

fn body_density_kg_m3(path: &str) -> f64 {
    if path.starts_with("base") || path.starts_with("lid") || path.starts_with("insp_cover") {
        7200.0
    } else if path.contains("gasket") {
        1100.0
    } else {
        7850.0
    }
}

#[test]
fn optional_real_split_gearbox_serviceability_and_cog_audit() -> Result<(), Failure> {
    let Some(dir_os) = std::env::var_os("ARC_GEARBOX_DIR") else { return Ok(()); };
    let root = PathBuf::from(dir_os);
    let golden = root.join("split").join("golden.arcl");
    if !golden.is_file() { return Ok(()); }
    let built = machine(&golden.to_string_lossy(), &|req| read_arcl_from_root(&root, req), None)?;

    let mut named: Vec<(String, TriMesh, f64)> = Vec::new();
    let mut skipped_zero = 0_usize;
    for body in &built.bodies {
        if let Ok(skin) = skin_of(body)
            && let Ok(mesh) = skin_to_trimesh(&body.path, &skin, 1e-3)
            && mesh.triangle_count() > 0
        {
            if mesh.signed_volume().is_ok_and(|v| v.abs() > 1e-12) {
                named.push((body.path.clone(), mesh, body_density_kg_m3(&body.path)));
            } else {
                skipped_zero += 1;
            }
        }
    }
    println!("REAL_SPLIT_MESH | bodies_total={} | solid_meshed={} | skipped_tiny={skipped_zero}", built.bodies.len(), named.len());
    assert!(!named.is_empty());
    let mass_bodies: Vec<MassBody<'_>> = named.iter().map(|(n, m, d)| MassBody { name: n, mesh: m, density_kg_m3: *d }).collect();

    let mut eyes = Vec::new();
    for (name, mesh, _) in &named {
        if name.contains("eye_left") || name.contains("eye_right") {
            let c = mesh.aabb()?.center();
            eyes.push(LiftingEye { name: name.clone(), position_m: [c.x, c.y, c.z] });
        }
    }
    if eyes.len() < 2
        && let Some((lid_name, mesh, _)) = named.iter().find(|(n, _, _)| n.contains("lid"))
    {
        let b = mesh.aabb()?;
        let (c, ex) = (b.center(), b.extents().x * 0.35);
        println!("REAL_SPLIT_EYES_FALLBACK | from={lid_name} | span_x_mm={:.1}", b.extents().x * 1e3);
        eyes = vec![
            LiftingEye { name: "lid_eye_left".to_owned(), position_m: [c.x - ex, c.y, b.max.z] },
            LiftingEye { name: "lid_eye_right".to_owned(), position_m: [c.x + ex, c.y, b.max.z] },
        ];
    }
    println!("REAL_SPLIT_EYES | count={} | names={:?}", eyes.len(), eyes.iter().map(|e| e.name.as_str()).collect::<Vec<_>>());

    let cog = audit_lifting_cog(&mass_bodies, &eyes, [0.0, 0.0, 1.0], DEFAULT_MAX_LIFT_TILT_DEG)?;
    println!(
        "REAL_SPLIT_COG | bodies={} | mass_kg={:.2} | cog_mm=({:.1},{:.1},{:.1}) | lat_off_mm={:.2} | drop_mm={:.1} | tilt_deg={:.2} | inside_span={} | pass={} | shares={:?}",
        mass_bodies.len(), cog.total_mass_kg, cog.cog_m[0] * 1e3, cog.cog_m[1] * 1e3, cog.cog_m[2] * 1e3,
        cog.lateral_offset_mm, cog.vertical_drop_mm, cog.tilt_deg, cog.cog_inside_span, cog.pass,
        cog.load_shares.iter().map(|s| format!("{}:{:.3}", s.name, s.fraction)).collect::<Vec<_>>(),
    );

    let housing: Vec<(&str, &TriMesh)> = named.iter()
        .filter(|(n, _, _)| n.contains("base") || n.contains("lid") || n.contains("insp_cover"))
        .map(|(n, m, _)| (n.as_str(), m))
        .collect();

    for (prefix, thread_mm, exposed_mm) in [("lug_bolt", 14.0, 6.0), ("rim_bolt", 12.0, 4.0), ("insp_bolt", 8.0, 3.0)] {
        if let Some((name, mesh, _)) = named.iter().find(|(n, _, _)| n.contains(prefix)) {
            let b = mesh.aabb()?;
            let c = b.center();
            let rep = audit_wrench_swing(&WrenchSwingQuery {
                fastener_id: name.clone(), thread_mm, head_origin: [c.x, c.y, b.max.z],
                axis_dir: [0.0, 0.0, 1.0], start_dir: Some([0.0, 1.0, 0.0]), start_angle_deg: 0.0,
                profile: WrenchProfile::TwelvePoint, end: WrenchEnd::RingEnd,
                exposed_bolt_mm: exposed_mm, include_knuckle_margin: false,
            }, &housing)?;
            println!(
                "REAL_SPLIT_WRENCH | {} | M{:.0} | w_pass={} ({:.2} mm) | s_pass={} ({:.2} mm) | blocker={:?}",
                rep.fastener_id, rep.thread_mm, rep.wrench_pass, rep.min_wrench_clearance_mm,
                rep.socket_pass, rep.min_socket_clearance_mm, rep.colliding_obstacle,
            );
        }
    }

    for (prefix, env, depth_mm, dir) in [
        ("breather", AccessEnvelopeKind::BareHandOpening, 120.0, [0.0, 0.0, 1.0]),
        ("insp_cover", AccessEnvelopeKind::GlovedHandOpening, 120.0, [0.0, 0.0, 1.0]),
        ("dipstick", AccessEnvelopeKind::IndexFinger, 50.0, [0.0, -0.5, 0.866]),
    ] {
        if let Some((name, mesh, _)) = named.iter().find(|(n, _, _)| n.contains(prefix)) {
            let b = mesh.aabb()?;
            let c = b.center();
            let rep = audit_hand_access(&HandAccessQuery {
                port_id: name.clone(), port_origin: [c.x, c.y, b.max.z + 0.002],
                approach_dir: dir, width_axis: Some([1.0, 0.0, 0.0]), depth_mm, envelope: env,
            }, &housing)?;
            println!(
                "REAL_SPLIT_HAND | {} | {:?} | depth={:.0}/{:.0} mm | pass={} | clr={:.2} mm | blocker={:?}",
                rep.port_id, rep.envelope, rep.depth_mm, rep.max_depth_mm, rep.pass, rep.min_clearance_mm, rep.colliding_obstacle,
            );
        }
    }
    Ok(())
}
