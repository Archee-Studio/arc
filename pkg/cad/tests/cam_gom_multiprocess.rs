use arc_cad::cam::cast_proof::{audit_cast_part, audit_chvorinov, audit_robust_wall_thickness};
use arc_cad::cam::classify::{is_catalog_hardware, is_real_cast_candidate};
use arc_cad::cam::mill::{MillOptions, plan_prismatic_part};
use arc_cad::cam::physics::{
    CuttingMaterial, MillCutSpec, TurnCutSpec, drilling_physics, is_non_machinable,
    max_ramp_deg_for, milling_physics, turning_physics,
};
use arc_cad::cam::{
    Allowance, CamError, CheckOptions, MaterialCuttingSpec, Move, Operation, StockBox, Tool,
    ToolKind, Toolpath, check_toolpath, solve_cutting_params_kienzle,
};
use arc_cad::mcad::cast_proof::{CastProcess, WallThicknessSpec};
use arc_kernel::geom::{BrepArena, Transform3, Vec3};
use arc_kernel::mesh::{Lbvh, TessOptions, tessellate_solid};
use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape, V3};

#[test]
fn cutting_database_covers_all_gom_materials_and_skips_elastomers() {
    let cases = [
        ("Steel, Mild", "Low-carbon steel"),
        ("Steel", "Low-carbon steel"),
        ("C45", "Medium-carbon steel"),
        ("Cast Steel", "Medium-carbon steel"),
        ("Spring Steel", "Alloy steel"),
        ("100Cr6", "Alloy steel"),
        ("42CrMo4", "Alloy steel"),
        ("Stainless Steel", "304"),
        ("Stainless Steel, Austenitic", "304"),
        ("316L", "316"),
        ("Stainless Steel, 440C", "440C"),
        ("Cast Iron", "Grey cast iron"),
        ("GX15-32", "Grey cast iron"),
        ("Aluminum-6061", "Aluminum 6061"),
        ("Al6061-T6", "Aluminum 6061"),
        ("Aluminum-7075", "Aluminum 7075"),
        ("Brass, Soft Yellow", "Brass"),
        ("Copper Alloy", "Brass"),
        ("Bronze, Soft Tin", "Brass"),
        ("Copper", "Copper"),
        ("Acetal Resin, White", "POM"),
        ("PVC-U", "PVC-U"),
    ];
    for (input, expected) in cases {
        let mat = CuttingMaterial::of(input);
        assert!(mat.is_ok(), "missing material: {input}");
        if let Ok(m) = mat {
            assert!(m.name.contains(expected), "{input} -> {} expected {expected}", m.name);
            assert!(m.kc11_n_mm2 > 100.0 && m.taylor_n > 0.0 && m.taylor_c > 50.0);
        }
    }
    assert!(is_non_machinable("Rubber"));
    assert!(is_non_machinable("FKM"));
    assert!(CuttingMaterial::of("Rubber").is_err());
    assert!(CuttingMaterial::of("FKM").is_err());
    assert!((max_ramp_deg_for("Aluminum-6061") - 5.0).abs() < 1e-9);
    assert!((max_ramp_deg_for("Steel, Mild") - 3.0).abs() < 1e-9);
}

#[test]
fn kienzle_taylor_deflection_and_thin_wall_chatter_physics() {
    let steel = CuttingMaterial::of("Steel, Mild");
    assert!(steel.is_ok());
    let Ok(ss) = steel else { return };
    let thin = turning_physics(
        &ss,
        TurnCutSpec {
            speed_m_min: 180.0,
            feed_mm: 0.12,
            depth_mm: 0.25,
            lead_deg: 95.0,
            nose_mm: 0.4,
            efficiency: 0.8,
            outer_radius_mm: 37.5,
            wall_thickness_mm: Some(0.5),
        },
    );
    assert!(thin.thin_wall_chatter_risk);
    assert!(!thin.warnings.is_empty());
    assert!(thin.force_n > 0.0 && thin.power_kw > 0.0 && thin.taylor_life_min > 0.0);
    assert!(thin.ra_um > 0.0);
    assert!(thin.header_line().contains("PHYSICS:"));

    let al = CuttingMaterial::of("Aluminum-6061");
    assert!(al.is_ok());
    let Ok(alm) = al else { return };
    let mp = milling_physics(
        &alm,
        MillCutSpec {
            diameter_mm: 12.0,
            flutes: 3,
            ap_mm: 4.0,
            ae_mm: 6.0,
            speed_m_min: 350.0,
            fz_mm: 0.06,
            stickout_mm: 36.0,
            efficiency: 0.85,
        },
    );
    assert!(mp.power_kw > 0.0 && mp.force_n > 0.0 && mp.taylor_life_min > 0.0);
    let dp = drilling_physics(&alm, 6.8, 120.0, 0.12, 0.85);
    assert!(dp.power_kw > 0.0 && dp.force_n > 0.0);

    let tool = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 12.0,
        flutes: 4,
        flute_length_mm: 30.0,
        max_rpm: 12_000.0,
        surface_speed_m_min: 300.0,
        chip_load_mm: 0.05,
    });
    assert!(tool.is_ok());
    if let Ok(t) = tool {
        let solved = solve_cutting_params_kienzle(&t, 3.0, 6.0, &alm, 15.0, 0.85);
        assert!(solved.is_ok(), "{solved:?}");
    }
    let _keep = MaterialCuttingSpec::new("Al", 720.0, 15.0, 0.85);
}

#[test]
fn cast_selection_filters_hardware_and_keeps_real_housings() {
    assert!(is_catalog_hardware("steam_engine1830.b_base#1", "b_base", 22.5));
    assert!(is_catalog_hardware("radial6_engine.brg_cover.body.balls#1", "balls", 5.2));
    assert!(is_catalog_hardware("radial6_engine.cover_screw#1", "cover_screw", 20.6));
    assert!(is_catalog_hardware("beam_pump_assembly.base_bolt", "base_bolt", 39.3));
    assert!(!is_real_cast_candidate("radial6_engine.brg_cover.body.balls#1", "balls", None, None, 5.2));
    assert!(!is_real_cast_candidate("steam_engine1830.b_base#1", "b_base", Some("Steel, Mild"), None, 22.5));
    assert!(!is_real_cast_candidate("stirling.slide", "slide", Some("PVC-U"), None, 40.0));
    assert!(is_real_cast_candidate("radial6_engine.cc", "Crankcase", Some("Aluminum-6061"), None, 120.0));
    assert!(is_real_cast_candidate("beam_pump_assembly.pump.housing", "PumpHousing", Some("Cast Iron"), None, 109.0));
    assert!(is_real_cast_candidate("steam_engine1830.base", "BaseCast", Some("Cast Iron"), None, 115.0));
    assert!(is_real_cast_candidate("steam_engine1830.engine_cylinder", "EngineCylinder", Some("Cast Iron"), None, 56.0));
}

#[test]
fn prismatic_mill_emits_iso_6983_and_verifies_zero_gouge() {
    let mut arena = BrepArena::new();
    let pose = Transform3::from_translation(Vec3::new(0.0, 0.0, 10.0));
    assert!(pose.is_ok());
    let Ok(p) = pose else { return };
    let sid = arena.make_box("plate", Vec3::new(120.0, 80.0, 20.0), p);
    assert!(sid.is_ok());
    let Ok(s) = sid else { return };
    let mesh = tessellate_solid(&arena, s, TessOptions::default());
    assert!(mesh.is_ok());
    let Ok(m) = mesh else { return };
    let outline = Outline::polygon(&[(-60.0, -40.0), (60.0, -40.0), (60.0, 40.0), (-60.0, 40.0)]);
    let pose0 = Pose::new(V3::new(0.0, 0.0, 0.0), V3::new(1.0, 0.0, 0.0), V3::new(0.0, 1.0, 0.0));
    let body = Body {
        path: "plate".to_owned(),
        leaves: vec![Leaf::new("plate", Shape::Extrude { outline, length: 20.0 }, pose0)],
    };
    let res = plan_prismatic_part("PLATE_6061", &body, &m, "Aluminum-6061", &MillOptions::default());
    assert!(res.is_ok(), "{res:?}");
    let Ok(out) = res else { return };
    assert!(out.program.gcode.contains("G21 G90 G17 G54"));
    assert!(out.program.gcode.contains("G43 H01"));
    assert!(out.program.gcode.contains("M08") && out.program.gcode.contains("M09"));
    assert!(out.program.gcode.contains("PHYSICS:"));
    assert!(out.check.checked_moves >= 10);
}

#[test]
fn arc_gouge_check_catches_mid_arc_penetration() {
    let mut arena = BrepArena::new();
    let pose = Transform3::from_translation(Vec3::new(0.0, 0.0, 10.0));
    assert!(pose.is_ok());
    let Ok(p) = pose else { return };
    let sid = arena.make_box("block", Vec3::new(40.0, 40.0, 20.0), p);
    assert!(sid.is_ok());
    let Ok(s) = sid else { return };
    let solid = arena.solid(s);
    assert!(solid.is_ok());
    let Ok(sol) = solid else { return };
    let mesh = tessellate_solid(&arena, s, TessOptions::default());
    assert!(mesh.is_ok());
    let Ok(m) = mesh else { return };
    let bvh = Lbvh::from_mesh(&m);
    assert!(bvh.is_ok());
    let Ok(b) = bvh else { return };
    let stock_res = Allowance::new(2.0, 2.0, 0.0)
        .and_then(|a| StockBox::from_part_aabb(sol.aabb, a));
    assert!(stock_res.is_ok());
    let Ok(stock) = stock_res else { return };
    let tool = Tool::new(Tool {
        number: 1,
        kind: ToolKind::Endmill,
        diameter_mm: 8.0,
        flutes: 4,
        flute_length_mm: 30.0,
        max_rpm: 10_000.0,
        surface_speed_m_min: 150.0,
        chip_load_mm: 0.05,
    });
    assert!(tool.is_ok());
    let Ok(t) = tool else { return };
    let safe_z = stock.stock_top_z() + 10.0;
    let op = Operation {
        name: "MID_ARC_GOUGE".to_owned(),
        tool_number: 1,
        spindle_rpm: 5000.0,
        safe_z,
        moves: vec![
            Move::Rapid { to: Vec3::new(0.0, -30.0, safe_z) },
            Move::Linear { to: Vec3::new(0.0, -30.0, 10.0), feed_mm_min: 200.0 },
            Move::ArcCw {
                to: Vec3::new(0.0, 30.0, 10.0),
                center_offset_xy: [0.0, 30.0],
                feed_mm_min: 300.0,
            },
        ],
    };
    let tp = Toolpath::new("ARC_TEST", safe_z, vec![op]);
    assert!(tp.is_ok());
    let Ok(path) = tp else { return };
    let res = check_toolpath(&path, &[t], &m, &b, &stock, CheckOptions::default());
    assert!(matches!(res, Err(CamError::CutGouge { .. })), "{res:?}");
}

#[test]
fn chvorinov_modulus_robust_wall_and_optimal_parting() {
    let mut arena = BrepArena::new();
    let pose = Transform3::from_translation(Vec3::new(0.0, 0.0, 0.05));
    assert!(pose.is_ok());
    let Ok(p) = pose else { return };
    let sid = arena.make_box("cast_block", Vec3::new(0.20, 0.12, 0.10), p);
    assert!(sid.is_ok());
    let Ok(s) = sid else { return };
    let mesh = tessellate_solid(&arena, s, TessOptions::default());
    assert!(mesh.is_ok());
    let Ok(m) = mesh else { return };
    let spec = WallThicknessSpec::for_process(CastProcess::SandCastIron);
    let wall = audit_robust_wall_thickness(&m, &spec);
    assert!(wall.is_ok(), "{wall:?}");
    let Ok(w) = wall else { return };
    assert!(w.p05_mm >= 99.0 && w.p95_mm <= 201.0);
    let chv = audit_chvorinov(&m, w.p95_mm);
    assert!(chv.is_ok(), "{chv:?}");
    let Ok(c) = chv else { return };
    let expected_m = (0.0024 / 0.112) * 1000.0;
    assert!((c.modulus_mm - expected_m).abs() < 0.5, "{} vs {expected_m}", c.modulus_mm);
    assert!(c.min_feeder_modulus_mm >= 1.2 * c.hotspot_modulus_mm - 1e-6);
    let proof = audit_cast_part(&m, CastProcess::SandCastIron);
    assert!(proof.is_ok(), "{proof:?}");
    let Ok(pr) = proof else { return };
    assert_eq!(pr.optimal_parting.candidates_checked, 9);
}
