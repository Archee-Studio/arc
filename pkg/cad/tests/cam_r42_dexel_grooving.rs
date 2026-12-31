use arc_cad::cam::chamfer::{ChamferSpec, extract_sharp_edges, plan_chamfer_deburr};
use arc_cad::cam::chatter::{
    ChatterAction, ChatterInput, CutDirection, stabilize_cut, stability_lobes,
};
use arc_cad::cam::dexel::{CutterShape, MutableTriDexel, TriDexel};
use arc_cad::cam::dexel_eval::{DexelOptions, verify_toolpath_dexel};
use arc_cad::cam::holder::{HolderProfile, check_holder_clearance, resolve_holder_clearance};
use arc_cad::cam::thread_mill::{
    RigidTapSpec, ThreadCycle, ThreadMillSpec, match_tap_drill, plan_helical_thread_mill,
    plan_rigid_tap, select_thread_cycle,
};
use arc_cad::cam::turn::{
    Lathe, Metal, Section, Side, Tools, TurnJob, TurnTool, check_turning, din509_relief,
    emit_lathe, is_type_ii_turnable, plan_turning,
};
use arc_cad::cam::{
    Allowance, CamError, Move, Operation, StockBox, Tool, ToolKind, Toolpath, emit_gcode,
};
use arc_kernel::geom::{Aabb3, BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{Lbvh, TessOptions, tessellate_solid};
use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

fn make_box_mesh(sx: f64, sy: f64, sz: f64, center_z: f64) -> (arc_kernel::mesh::TriMesh, Aabb3) {
    let mut arena = BrepArena::new();
    let fallback = Aabb3 { min: Vec3::ZERO, max: Vec3::new(1.0, 1.0, 1.0) };
    let pose = Transform3::from_translation(Vec3::new(0.0, 0.0, center_z)).unwrap_or(Transform3::IDENTITY);
    let sid = arena.make_box("b", Vec3::new(sx, sy, sz), pose);
    let Ok(s) = sid else {
        return (arc_kernel::mesh::TriMesh::default(), fallback);
    };
    let mesh = tessellate_solid(&arena, s, TessOptions::default()).unwrap_or_default();
    let aabb = mesh.aabb().unwrap_or(fallback);
    (mesh, aabb)
}

#[test]
fn double_flange_hub_grooving_emits_g75_with_zero_gouge() {
    let profile = Outline::polygon(&[
        (0.0, 0.0),
        (0.0, 20.5),
        (0.5, 21.0),
        (2.5, 21.0),
        (3.0, 20.5),
        (3.0, 10.0),
        (13.0, 10.0),
        (13.0, 20.5),
        (13.5, 21.0),
        (15.5, 21.0),
        (16.0, 20.5),
        (16.0, 0.0),
    ]);
    let pose = Pose::new(V3::new(0.0, 0.0, 0.0), V3::new(1.0, 0.0, 0.0), V3::new(0.0, 1.0, 0.0));
    let body = Body {
        path: "hub".to_owned(),
        leaves: vec![Leaf::new("hub", Shape::Turn { outline: profile, sweep: core::f64::consts::TAU }, pose)],
    };
    let metal = Metal::of("Brass, Soft Yellow");
    assert!(metal.is_ok());
    let Ok(m) = metal else { return };
    let job = TurnJob {
        name: "hub SIDE 1".to_owned(),
        section: Section { bodies: vec![&body], front: pose, side: Side::Outside, length: 15.5 },
        seats: Vec::new(),
        stock_radius: 23.5,
        face_mm: 2.0,
        allowance_mm: 0.5,
        ra_um: Some(3.2),
        metal: m,
        lathe: Lathe { max_rpm: 2500.0, power_kw: 15.0, efficiency: 0.8 },
        tools: Tools { rough: TurnTool::ROUGH, finish: TurnTool::FINISH, groove: TurnTool::GROOVE },
    };
    let plan = plan_turning(&job);
    assert!(plan.is_ok(), "{plan:?}");
    let Ok(p) = plan else { return };
    let check = check_turning(&p, &job);
    assert!(check.is_ok(), "{check:?}");
    let gop = p.ops.iter().find(|op| op.name == "GROOVE");
    assert!(gop.is_some());
    assert!(gop.and_then(|op| op.groove_cycle).is_some());
    let prog = emit_lathe(&p, 10_000.0);
    assert!(prog.is_ok(), "{prog:?}");
    let Ok(nc) = prog else { return };
    assert!(nc.gcode.contains("G75 R1.0"), "{}", nc.gcode);
    assert!(nc.gcode.contains("G75 X20.000") && nc.gcode.contains("P1500") && nc.gcode.contains("Q2100"), "{}", nc.gcode);
    assert!(nc.gcode.contains("TNRC=G42") && nc.gcode.contains("TNRC=G40_TIP0"), "{}", nc.gcode);
    assert!(din509_relief(14.0).is_some_and(|r| (r.r_mm - 0.6).abs() < 1e-9));
    assert!(din509_relief(40.0).is_some_and(|r| (r.r_mm - 0.8).abs() < 1e-9));
    assert!(!is_type_ii_turnable(&[(0.0, 21.0), (3.0, 21.0), (3.0, 10.0), (13.0, 10.0)], 32.0));
    assert!(is_type_ii_turnable(&[(0.0, 21.0), (3.0, 21.0), (15.0, 15.0), (20.0, 15.0)], 32.0));
}

#[test]
fn helical_thread_mill_and_rigid_tap_emit_iso_6983() {
    let m8 = match_tap_drill(6.8);
    assert!(m8.is_some_and(|s| s.label == "M8x1.25"));
    let Some(spec_m8) = m8 else { return };
    let tap_cycle = select_thread_cycle(spec_m8, "Aluminum-6061", true, 10.0);
    assert!(matches!(tap_cycle, ThreadCycle::RigidTap { rpm, .. } if rpm <= 1200.0));
    let m4 = match_tap_drill(3.3);
    assert!(m4.is_some());
    if let Some(s4) = m4 {
        assert_eq!(select_thread_cycle(s4, "Stainless Steel 304", true, 10.0), ThreadCycle::HelicalMill);
    }
    let g14 = match_tap_drill(11.8);
    assert!(g14.is_some());
    if let Some(sg) = g14 {
        assert_eq!(select_thread_cycle(sg, "Aluminum-6061", true, 10.0), ThreadCycle::HelicalMill);
    }

    let tm = plan_helical_thread_mill(
        "THREAD_M10",
        ThreadMillSpec {
            center_xy: [10.0, 20.0],
            nominal_d_mm: 10.0,
            tool_d_mm: 6.0,
            pitch_mm: 1.5,
            z_top: 0.0,
            z_bottom: -9.0,
            safe_z: 10.0,
            internal: true,
            tool_number: 5,
            spindle_rpm: 3000.0,
            edge_feed_mm_min: 300.0,
            spring_pass: true,
        },
    );
    assert!(tm.is_ok(), "{tm:?}");
    let Ok(out) = tm else { return };
    assert!((out.programmed_radius_mm - 2.0).abs() < 1e-9);
    assert!((out.lead_radius_mm - 1.0).abs() < 1e-9);
    assert!((out.center_feed_mm_min - 120.0).abs() < 1e-9);
    assert_eq!(out.turns, 6);
    assert!(out.gcode.contains("G41 D05"));
    assert!(out.gcode.contains("(SPRING PASS)"));
    assert!(out.gcode.contains("I2.000 J0.000 F120.0"));

    let tap = plan_rigid_tap(
        "TAP_M8",
        RigidTapSpec {
            xy: [0.0, 0.0],
            r_plane_z: 2.0,
            depth_z: -12.0,
            safe_z: 15.0,
            pitch_mm: 1.25,
            spindle_rpm: 1800.0,
            tool_number: 7,
        },
    );
    assert!(tap.is_ok(), "{tap:?}");
    let Ok(tap_op) = tap else { return };
    let tp = Toolpath::new("TAP_TEST", 15.0, vec![tap_op]);
    assert!(tp.is_ok());
    let Ok(path) = tp else { return };
    let nc = emit_gcode(&path, 10_000.0);
    assert!(nc.is_ok(), "{nc:?}");
    let Ok(prog) = nc else { return };
    assert!(prog.gcode.contains("M29 S1200"), "{}", prog.gcode);
    assert!(prog.gcode.contains("G84 X0.000 Y0.000 Z-12.000 R2.000 F1500.0"), "{}", prog.gcode);
    assert!(prog.gcode.contains("G80"), "{}", prog.gcode);
}

#[test]
fn chamfer_deburr_extracts_top_edges_and_offsets_45deg() {
    let (mesh, _aabb) = make_box_mesh(40.0, 30.0, 10.0, 5.0);
    let bvh = Lbvh::from_mesh(&mesh);
    assert!(bvh.is_ok());
    let Ok(tree) = bvh else { return };
    let edges = extract_sharp_edges(&mesh);
    assert!(edges.is_ok(), "{edges:?}");
    let Ok(se) = edges else { return };
    assert!(!se.is_empty());
    let plan = plan_chamfer_deburr("DEBURR", &mesh, Some(&tree), ChamferSpec::default());
    assert!(plan.is_ok(), "{plan:?}");
    let Ok(cp) = plan else { return };
    assert!(cp.chain_count >= 1);
    assert!((cp.z_offset_mm - (-2.1)).abs() < 1e-6);
    assert!((cp.xy_offset_mm - 2.2).abs() < 1e-6);
    assert!(!cp.operation.moves.is_empty());
}

#[test]
fn dexel_detects_rapid_crash_and_deliberate_gouge_and_passes_clean_face() {
    let (mesh, aabb) = make_box_mesh(40.0, 40.0, 10.0, 5.0);
    let stock_res = Allowance::new(0.0, 2.0, 0.0).and_then(|a| StockBox::from_part_aabb(aabb, a));
    assert!(stock_res.is_ok());
    let Ok(stock) = stock_res else { return };
    let tool = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 10.0,
        flutes: 4,
        flute_length_mm: 20.0,
        max_rpm: 12_000.0,
        surface_speed_m_min: 200.0,
        chip_load_mm: 0.05,
    });
    assert!(tool.is_ok());
    let Ok(t) = tool else { return };
    let safe_z = stock.stock_top_z() + 10.0;

    let clean_op = Operation {
        name: "CLEAN_FACE".to_owned(),
        tool_number: 1,
        spindle_rpm: 6000.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(-26.0, -16.0, safe_z) },
            Move::Linear { to: Vec3::new(-26.0, -16.0, 10.0), feed_mm_min: 400.0 },
            Move::Linear { to: Vec3::new(26.0, -16.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(26.0, -8.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(-26.0, -8.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(-26.0, 0.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(26.0, 0.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(26.0, 8.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(-26.0, 8.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(-26.0, 16.0, 10.0), feed_mm_min: 1000.0 },
            Move::Linear { to: Vec3::new(26.0, 16.0, 10.0), feed_mm_min: 1000.0 },
            Move::Rapid { to: Vec3::new(26.0, 16.0, safe_z) },
        ],
    };
    let clean_tp = Toolpath::new("CLEAN", safe_z, vec![clean_op]);
    assert!(clean_tp.is_ok());
    if let Ok(tp) = clean_tp {
        let rep = verify_toolpath_dexel(&tp, &[t], &stock, &mesh, DexelOptions::default());
        assert!(rep.is_ok(), "{rep:?}");
        if let Ok(r) = rep {
            assert!(r.max_gouge_mm <= 0.05);
            assert!(r.rapid_crash_mm <= 0.05);
            assert!(r.estimated_cost_usd > 0.0);
        }
    }

    let crash_op = Operation {
        name: "RAPID_CRASH".to_owned(),
        tool_number: 1,
        spindle_rpm: 6000.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(-25.0, 0.0, 11.0) },
            Move::Rapid { to: Vec3::new(25.0, 0.0, 11.0) },
        ],
    };
    let crash_tp = Toolpath::new("CRASH", safe_z, vec![crash_op]);
    assert!(crash_tp.is_ok());
    if let Ok(tp) = crash_tp {
        let rep = verify_toolpath_dexel(&tp, &[t], &stock, &mesh, DexelOptions::default());
        assert!(matches!(rep, Err(CamError::RapidThroughStock { .. })), "{rep:?}");
    }

    let gouge_op = Operation {
        name: "GOUGE_PART".to_owned(),
        tool_number: 1,
        spindle_rpm: 6000.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(-26.0, 0.0, safe_z) },
            Move::Linear { to: Vec3::new(-26.0, 0.0, 6.0), feed_mm_min: 300.0 },
            Move::Linear { to: Vec3::new(26.0, 0.0, 6.0), feed_mm_min: 600.0 },
        ],
    };
    let gouge_tp = Toolpath::new("GOUGE", safe_z, vec![gouge_op]);
    assert!(gouge_tp.is_ok());
    if let Ok(tp) = gouge_tp {
        let rep = verify_toolpath_dexel(&tp, &[t], &stock, &mesh, DexelOptions::default());
        assert!(matches!(rep, Err(CamError::CutGouge { .. })), "{rep:?}");
    }

    let mut mut_tri = MutableTriDexel::from_box(stock.stock_bounds, 1.0);
    let _v1 = mut_tri.subtract_cutter(Vec3::new(0.0, 0.0, 8.0), CutterShape::Ball { radius_mm: 4.0, height_mm: 10.0 });
    let _v2 = mut_tri.subtract_cutter(Vec3::new(10.0, 0.0, 8.0), CutterShape::Torus { radius_mm: 5.0, corner_radius_mm: 1.5, height_mm: 10.0 });
    let snap: TriDexel = mut_tri.snapshot();
    assert!(snap.volume_mm3() < stock.width_x() * stock.depth_y() * stock.height_z());
}

#[test]
fn chatter_lobes_and_holder_collision_checks() {
    let input = ChatterInput {
        diameter_mm: 10.0,
        flutes: 4,
        stickout_mm: 50.0,
        ae_mm: 5.0,
        kt_n_mm2: 2220.0,
        kr_ratio: 0.35,
        damping_ratio: 0.035,
        direction: CutDirection::ClimbMill,
    };
    let lobes = stability_lobes(input);
    assert!(lobes.natural_freq_hz > 100.0);
    assert!(!lobes.points.is_empty());
    assert!(lobes.min_a_lim_mm > 0.0);
    let (_rep, action) = stabilize_cut(input, 5000.0, 12_000.0, 50.0);
    assert!(matches!(action, ChatterAction::ClampedAp { .. } | ChatterAction::ShiftedRpm { .. }));
    assert!(action.gcode_note().is_some());

    let (wall_mesh, _aabb) = make_box_mesh(20.0, 40.0, 80.0, 40.0);
    let bvh = Lbvh::from_mesh(&wall_mesh);
    assert!(bvh.is_ok());
    let Ok(tree) = bvh else { return };
    let close_op = Operation {
        name: "CLOSE_WALL".to_owned(),
        tool_number: 1,
        spindle_rpm: 6000.0,
        safe_z: 40.0,
        moves: vec![Move::Linear { to: Vec3::new(18.0, 0.0, 5.0), feed_mm_min: 500.0 }],
    };
    let tp = Toolpath::new("HOLDER", 40.0, vec![close_op]);
    assert!(tp.is_ok());
    let Ok(path) = tp else { return };
    let er = check_holder_clearance(&path, 4.0, 12.0, HolderProfile::Er32, &wall_mesh, &tree);
    assert!(er.is_ok());
    assert!(er.ok().and_then(|x| x.0).is_some());
    let fixed = resolve_holder_clearance(&path, 4.0, 12.0, HolderProfile::Er32, &wall_mesh, &tree);
    assert!(fixed.is_ok(), "{fixed:?}");
    if let Ok(ok) = fixed {
        assert!(matches!(ok.profile, HolderProfile::ShrinkFit { .. }));
    }
}
