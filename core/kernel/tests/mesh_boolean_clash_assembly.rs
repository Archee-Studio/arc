use std::collections::BTreeSet;
use std::f64::consts::PI;

use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_kernel::mesh::{
    boolean_meshes, check_assembly_clashes, check_motion_clashes, fibonacci_sphere_directions,
    solve_assembly_order, tessellate_solid, AssemblyBody, BoolOp, MeshError, MotionStep,
    TessOptions,
};

fn opts() -> TessOptions {
    TessOptions { chord_tol: 5e-5, angular_tol_rad: PI / 24.0 }
}

fn make_box_mesh(name: &str, size: Vec3, pose: Transform3) -> Result<(arc_kernel::mesh::TriMesh, BTreeSet<TopoId>), MeshError> {
    let mut arena = BrepArena::new();
    let solid = arena.make_box(name, size, pose)?;
    let mesh = tessellate_solid(&arena, solid, opts())?;
    let tags = mesh.topo_tags.iter().copied().collect();
    Ok((mesh, tags))
}

fn make_cyl_mesh(
    name: &str,
    radius: f64,
    height: f64,
    pose: Transform3,
) -> Result<(arc_kernel::mesh::TriMesh, BTreeSet<TopoId>), MeshError> {
    let mut arena = BrepArena::new();
    let solid = arena.make_cylinder(name, radius, height, pose)?;
    let mesh = tessellate_solid(&arena, solid, opts())?;
    let tags = mesh.topo_tags.iter().copied().collect();
    Ok((mesh, tags))
}

#[test]
fn boolean_overlapping_boxes_match_analytic_volumes_and_preserve_topos() {
    let res: Result<(), MeshError> = (|| {
        let size = Vec3::new(0.100, 0.100, 0.100);
        let (a, tags_a) = make_box_mesh("box.a", size, Transform3::IDENTITY)?;
        let (b, tags_b) = make_box_mesh(
            "box.b",
            size,
            Transform3::from_translation(Vec3::new(0.050, 0.0, 0.0))?,
        )?;
        let both: BTreeSet<TopoId> = tags_a.union(&tags_b).copied().collect();

        let u = boolean_meshes(&a, &b, BoolOp::Union)?;
        u.validate_buffers()?;
        let uv = u.signed_volume()?;
        let uv_err = (uv - 0.0015).abs() / 0.0015;
        assert!(uv_err < 0.01, "union vol {uv} err {uv_err}");
        assert!(u.topo_tags.iter().all(|t| both.contains(t)));
        assert!(u.topo_tags.iter().any(|t| tags_a.contains(t)));
        assert!(u.topo_tags.iter().any(|t| tags_b.contains(t)));

        let d = boolean_meshes(&a, &b, BoolOp::Difference)?;
        d.validate_buffers()?;
        let dv = d.signed_volume()?;
        let dv_err = (dv - 0.0005).abs() / 0.0005;
        assert!(dv_err < 0.01, "diff vol {dv} err {dv_err}");
        assert!(d.topo_tags.iter().all(|t| both.contains(t)));
        assert!(d.topo_tags.iter().any(|t| tags_a.contains(t)));
        assert!(d.topo_tags.iter().any(|t| tags_b.contains(t)));

        let inter = boolean_meshes(&a, &b, BoolOp::Intersection)?;
        inter.validate_buffers()?;
        let iv = inter.signed_volume()?;
        let iv_err = (iv - 0.0005).abs() / 0.0005;
        assert!(iv_err < 0.01, "inter vol {iv} err {iv_err}");
        assert!(inter.topo_tags.iter().all(|t| both.contains(t)));
        assert!(inter.topo_tags.iter().any(|t| tags_a.contains(t)));
        assert!(inter.topo_tags.iter().any(|t| tags_b.contains(t)));
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn boolean_box_minus_cylinder_bore_cut_matches_analytic_volume() {
    let res: Result<(), MeshError> = (|| {
        let block_size = Vec3::new(0.100, 0.100, 0.060);
        let (block, tags_block) = make_box_mesh("plate.main", block_size, Transform3::IDENTITY)?;
        let r = 0.020;
        let bore_h = 0.100;
        let (bore, tags_bore) = make_cyl_mesh(
            "plate.bore",
            r,
            bore_h,
            Transform3::from_translation(Vec3::new(0.0, 0.0, -0.050))?,
        )?;
        let cut = boolean_meshes(&block, &bore, BoolOp::Difference)?;
        cut.validate_buffers()?;
        let expected = 0.100 * 0.100 * 0.060 - PI * r * r * 0.060;
        let actual = cut.signed_volume()?;
        let rel = (actual - expected).abs() / expected;
        assert!(rel < 0.01, "bore cut vol {actual} expected {expected} rel {rel}");
        assert!(cut.topo_tags.iter().any(|t| tags_block.contains(t)));
        assert!(cut.topo_tags.iter().any(|t| tags_bore.contains(t)));
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn boolean_box_minus_flush_box_bore_handles_coplanar_caps() {
    let res: Result<(), MeshError> = (|| {
        let (outer, _) =
            make_box_mesh("block.outer", Vec3::new(0.100, 0.100, 0.060), Transform3::IDENTITY)?;
        let (inner, _) =
            make_box_mesh("block.inner", Vec3::new(0.040, 0.040, 0.060), Transform3::IDENTITY)?;
        let hollow = boolean_meshes(&outer, &inner, BoolOp::Difference)?;
        hollow.validate_buffers()?;
        let expected = 0.100 * 0.100 * 0.060 - 0.040 * 0.040 * 0.060;
        let actual = hollow.signed_volume()?;
        let rel = (actual - expected).abs() / expected;
        assert!(rel < 0.01, "hollow vol {actual} expected {expected} rel {rel}");
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn exact_clash_detector_computes_separating_suggested_move() {
    let res: Result<(), MeshError> = (|| {
        let (m_a, _) =
            make_box_mesh("frame.a", Vec3::new(0.100, 0.100, 0.100), Transform3::IDENTITY)?;
        let (m_b, _) =
            make_box_mesh("frame.b", Vec3::new(0.100, 0.100, 0.100), Transform3::IDENTITY)?;
        let mut bodies = vec![
            AssemblyBody {
                name: "a".to_string(),
                part_type: "block_a".to_string(),
                mesh: m_a,
                pose: Transform3::IDENTITY,
                bends: false,
            },
            AssemblyBody {
                name: "b".to_string(),
                part_type: "block_b".to_string(),
                mesh: m_b,
                pose: Transform3::from_translation(Vec3::new(0.080, 0.0, 0.0))?,
                bends: false,
            },
        ];
        let report = check_assembly_clashes(&bodies, 1e-5)?;
        assert_eq!(report.clashes.len(), 1);
        assert!(report.duplicates.is_empty());
        let Some(finding) = report.clashes.first() else {
            return Err(MeshError::EmptyMesh);
        };
        assert!((finding.penetration_m - 0.020).abs() < 1e-4, "pen {}", finding.penetration_m);
        if let Some(b) = bodies.get_mut(1) {
            b.pose = Transform3::from_translation(b.pose.translation() + finding.suggested_move)?;
        }
        let resolved = check_assembly_clashes(&bodies, 1e-5)?;
        assert!(resolved.clashes.is_empty(), "remaining: {:?}", resolved.clashes);
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

fn pin_in_hub(pin_radius: f64) -> Result<Vec<AssemblyBody>, MeshError> {
    let mut arena = BrepArena::new();
    let ring = arena.make_tube("hub", 0.020, 0.040, 0.060, Transform3::IDENTITY)?;
    let hub = tessellate_solid(&arena, ring, opts())?;
    let (pin, _) = make_cyl_mesh("pin", pin_radius, 0.100, Transform3::IDENTITY)?;
    let body = |name: &str, mesh| AssemblyBody {
        name: name.to_string(),
        part_type: String::new(),
        mesh,
        pose: Transform3::IDENTITY,
        bends: false,
    };
    Ok(vec![body("hub", hub), body("pin", pin)])
}

#[test]
fn a_pin_of_the_bore_size_touches_and_a_larger_one_clashes() {
    let check = |radius: f64| {
        let bodies = pin_in_hub(radius)?;
        let report = check_assembly_clashes(&bodies, 0.0)?;
        let order = solve_assembly_order(&bodies, None)?;
        Ok::<_, MeshError>((report, order.blocked.len()))
    };
    for radius in [0.020, 0.019] {
        let found = check(radius);
        assert!(
            matches!(&found, Ok((report, 0)) if report.clashes.is_empty() && report.duplicates.is_empty()),
            "{found:?}"
        );
    }
    let found = check(0.021);
    let depths: Vec<f64> = found.iter().flat_map(|(report, _)| &report.clashes).map(|clash| clash.penetration_m).collect();
    assert!(matches!(depths.as_slice(), [depth] if (depth - 0.001).abs() < 1.5e-4), "{found:?}");
    assert!(matches!(found, Ok((_, 2))), "{found:?}");
}

#[test]
fn duplicate_check_is_orientation_aware_for_rotated_half_shells() {
    let res: Result<(), MeshError> = (|| {
        let (shell_mesh, _) = make_box_mesh(
            "shell.half",
            Vec3::new(0.060, 0.040, 0.020),
            Transform3::from_translation(Vec3::new(0.0, 0.030, 0.0))?,
        )?;
        let half_shells = vec![
            AssemblyBody {
                name: "shell_top".to_string(),
                part_type: "half_shell".to_string(),
                mesh: shell_mesh.clone(),
                pose: Transform3::IDENTITY,
                bends: false,
            },
            AssemblyBody {
                name: "shell_bot".to_string(),
                part_type: "half_shell".to_string(),
                mesh: shell_mesh.clone(),
                pose: Transform3::from_axis_angle(Vec3::UNIT_Z, PI, Vec3::ZERO)?,
                bends: false,
            },
        ];
        let rotated = check_assembly_clashes(&half_shells, 1e-5)?;
        assert!(rotated.duplicates.is_empty(), "180deg flagged: {:?}", rotated.duplicates);

        let exact_dups = vec![
            AssemblyBody {
                name: "dup_1".to_string(),
                part_type: "half_shell".to_string(),
                mesh: shell_mesh.clone(),
                pose: Transform3::IDENTITY,
                bends: false,
            },
            AssemblyBody {
                name: "dup_2".to_string(),
                part_type: "half_shell".to_string(),
                mesh: shell_mesh,
                pose: Transform3::IDENTITY,
                bends: false,
            },
        ];
        let dup_rep = check_assembly_clashes(&exact_dups, 1e-5)?;
        assert_eq!(dup_rep.duplicates.len(), 1);
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn swept_motion_clash_catches_collision_angle_and_passes_with_clearance() {
    let res: Result<(), MeshError> = (|| {
        let (arm_mesh, _) = make_box_mesh(
            "crank.arm",
            Vec3::new(0.100, 0.014, 0.014),
            Transform3::from_translation(Vec3::new(0.050, 0.0, 0.0))?,
        )?;
        let (post_mesh, _) =
            make_box_mesh("housing.post", Vec3::new(0.020, 0.020, 0.040), Transform3::IDENTITY)?;

        let mut bodies_hit = vec![
            AssemblyBody {
                name: "arm".to_string(),
                part_type: "crank_arm".to_string(),
                mesh: arm_mesh.clone(),
                pose: Transform3::IDENTITY,
                bends: false,
            },
            AssemblyBody {
                name: "post".to_string(),
                part_type: "stop_post".to_string(),
                mesh: post_mesh.clone(),
                pose: Transform3::from_translation(Vec3::new(0.0, 0.075, 0.0))?,
                bends: false,
            },
        ];

        let mut steps = Vec::new();
        for k in 0..=12 {
            let Ok(ku) = u32::try_from(k) else {
                break;
            };
            let deg = f64::from(ku) * 15.0;
            let rad = deg.to_radians();
            let pose = Transform3::from_axis_angle(Vec3::UNIT_Z, rad, Vec3::ZERO)?;
            steps.push(MotionStep {
                time_s: f64::from(ku) * 0.1,
                label: format!("sweep_{deg:.0}deg"),
                angle_rad: rad,
                poses: vec![("arm".to_string(), pose)],
            });
        }

        let hits = check_motion_clashes(&bodies_hit, &steps, 1e-5)?;
        assert!(!hits.is_empty());
        assert!(hits.iter().any(|h| (h.angle_deg - 90.0).abs() < 1e-6));

        if let Some(post) = bodies_hit.get_mut(1) {
            post.pose = Transform3::from_translation(Vec3::new(0.0, 0.140, 0.0))?;
        }
        let clear = check_motion_clashes(&bodies_hit, &steps, 1e-5)?;
        assert!(clear.is_empty(), "unexpected motion clash: {clear:?}");
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}

#[test]
fn assembly_order_uses_64_dirs_for_8_radial_rods_and_flexible_instanced_orings() {
    let res: Result<(), MeshError> = (|| {
        let dirs = fibonacci_sphere_directions(64);
        assert_eq!(dirs.len(), 64);

        let (hub_mesh, _) = make_cyl_mesh(
            "hub.core",
            0.030,
            0.040,
            Transform3::from_translation(Vec3::new(0.0, 0.0, -0.020))?,
        )?;
        let (rod_mesh, _) = make_cyl_mesh("rod.pin", 0.004, 0.060, Transform3::IDENTITY)?;
        let mut arena = BrepArena::new();
        let ring_id = arena.make_tube(
            "oring.base",
            0.026,
            0.032,
            0.004,
            Transform3::from_translation(Vec3::new(0.0, 0.0, -0.002))?,
        )?;
        let ring_mesh = tessellate_solid(&arena, ring_id, opts())?;

        let mut bodies = vec![AssemblyBody {
            name: "hub".to_string(),
            part_type: "hub".to_string(),
            mesh: hub_mesh,
            pose: Transform3::IDENTITY,
            bends: false,
        }];

        for i in 0..8 {
            let Ok(iu) = u32::try_from(i) else {
                break;
            };
            let angle = 2.0 * PI * f64::from(iu) / 8.0;
            let dir = Vec3::new(angle.cos(), angle.sin(), 0.0);
            let axis = Vec3::UNIT_Z.cross(dir);
            let rot = if axis.norm() > 1e-6 {
                Transform3::from_axis_angle(axis, PI * 0.5, dir.scale(0.032))?
            } else {
                Transform3::from_translation(dir.scale(0.032))?
            };
            bodies.push(AssemblyBody {
                name: format!("rod_{i}"),
                part_type: "rod".to_string(),
                mesh: rod_mesh.clone(),
                pose: rot,
                bends: false,
            });
        }

        for i in 0..2 {
            let Ok(iu) = u32::try_from(i) else {
                break;
            };
            let z = if i == 0 { -0.010 } else { 0.010 };
            bodies.push(AssemblyBody {
                name: format!("oring_inst_{iu}"),
                part_type: "oring_viton".to_string(),
                mesh: ring_mesh.clone(),
                pose: Transform3::from_translation(Vec3::new(0.0, 0.0, z))?,
                bends: true,
            });
        }

        let full = solve_assembly_order(&bodies, None)?;
        assert!(full.complete, "incomplete: {full:?}");
        assert!(full.blocked.is_empty());
        assert_eq!(full.checked_bodies, bodies.len());
        assert_eq!(full.skipped_bodies, 0);
        assert_eq!(full.order.len(), bodies.len());
        assert_eq!(full.order.iter().filter(|s| s.flexible).count(), 2);

        let limited = solve_assembly_order(&bodies, Some(5))?;
        assert!(!limited.complete);
        assert_eq!(limited.checked_bodies, 5);
        assert_eq!(limited.skipped_bodies, bodies.len() - 5);
        assert!(limited.disclosure.contains("skipped"));
        Ok(())
    })();
    assert!(res.is_ok(), "{res:?}");
}
