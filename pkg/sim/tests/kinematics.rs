use std::f64::consts::{FRAC_PI_2, PI, TAU};

use arc_kernel::geom::{TopoId, Transform3, Vec3};
use arc_kernel::mesh::{AssemblyBody, MotionStep, TriMesh};
use arc_sim::algebraic::{Constraint, LmOptions, Variable, solve_lm};
use arc_sim::kinematics::constraints::{
    center_distance_for_length, crank_slider_exact, four_bar_exact,
};
use arc_sim::kinematics::{
    MechanismSpec, belt_geometry, skin_model_margin_m, solve_mechanism, swept_clash_check,
};

fn unit_box_mesh(sx: f64, sy: f64, sz: f64) -> TriMesh {
    let mut mesh = TriMesh::default();
    let (hx, hy, hz) = (sx * 0.5, sy * 0.5, sz * 0.5);
    let verts = [
        Vec3::new(-hx, -hy, -hz),
        Vec3::new(hx, -hy, -hz),
        Vec3::new(hx, hy, -hz),
        Vec3::new(-hx, hy, -hz),
        Vec3::new(-hx, -hy, hz),
        Vec3::new(hx, -hy, hz),
        Vec3::new(hx, hy, hz),
        Vec3::new(-hx, hy, hz),
    ];
    for v in verts {
        assert!(mesh.push_vertex(v).is_ok());
    }
    let tag = TopoId::derive("arc.sim.kinematics.test", "box", "face").unwrap_or(TopoId::from_bytes([0; 32]));
    let tris = [
        [0, 2, 1], [0, 3, 2],
        [4, 5, 6], [4, 6, 7],
        [0, 1, 5], [0, 5, 4],
        [2, 3, 7], [2, 7, 6],
        [0, 4, 7], [0, 7, 3],
        [1, 2, 6], [1, 6, 5],
    ];
    for t in tris {
        assert!(mesh.push_triangle(t, tag).is_ok());
    }
    mesh
}

#[test]
fn svd_lm_handles_under_constrained_minimum_norm_step() {
    let vars = vec![
        Variable::unbounded("x", 0.5),
        Variable::unbounded("y", -0.5),
    ];
    let cs = vec![
        Constraint::new("line", |v| {
            let x = v.first().copied().unwrap_or(0.0);
            let y = v.get(1).copied().unwrap_or(0.0);
            x + y - 2.0
        })
        .with_gradient(|_| vec![1.0, 1.0]),
    ];
    let rep = solve_lm(&vars, &cs, &LmOptions::default()).ok();
    assert!(rep.as_ref().is_some_and(|r| r.converged));
    let r = rep.unwrap_or_else(|| unreachable!());
    assert_eq!(r.rank, 1);
    assert_eq!(r.dof, 1);
    let x = r.values.first().copied().unwrap_or(0.0);
    let y = r.values.get(1).copied().unwrap_or(0.0);
    assert!((x - 1.5).abs() < 1e-8);
    assert!((y - 0.5).abs() < 1e-8);
}

#[test]
fn crank_slider_all_three_gom_machines_match_analytical_stroke() {
    let cases = [
        ("steam_1830", 13.0, 58.0),
        ("radial6", 18.0, 60.0),
        ("beam_pump", 16.0, 65.0),
    ];
    for (name, r, rod) in cases {
        let spec = MechanismSpec::CrankSlider {
            name: name.to_owned(),
            crank_r_mm: r,
            rod_len_mm: rod,
            offset_mm: 0.0,
        };
        let rep = solve_mechanism(&spec, 72);
        assert!(rep.passed, "{name}: {:?}", rep.issues);
        assert_eq!(rep.steps_converged, 72);
        assert!((rep.stroke_mm - 2.0 * r).abs() < 1e-6);
        let expected_obliq = (r / rod).asin().to_degrees();
        assert!((rep.max_obliquity_deg - expected_obliq).abs() < 1e-4);
        assert!((rep.min_transmission_deg - (90.0 - expected_obliq)).abs() < 1e-4);
        for st in &rep.states {
            let exact = crank_slider_exact(r, rod, 0.0, st.theta_rad);
            assert!(exact.is_some());
            if let Some((eb, es)) = exact {
                assert!((st.obliquity_rad - eb).abs() < 1e-8);
                assert!((st.displacement_mm - es).abs() < 1e-7);
            }
        }
    }
}

#[test]
fn offset_crank_slider_stroke_matches_exact_formula() {
    let (r, rod, off) = (15.0_f64, 65.0_f64, 8.0_f64);
    let expected = ((rod + r).powi(2) - off * off).sqrt() - ((rod - r).powi(2) - off * off).sqrt();
    let spec = MechanismSpec::CrankSlider {
        name: "offset".to_owned(),
        crank_r_mm: r,
        rod_len_mm: rod,
        offset_mm: off,
    };
    let rep = solve_mechanism(&spec, 360);
    assert!(rep.passed);
    assert!((rep.stroke_mm - expected).abs() < 1e-2);
}

#[test]
fn stirling_h_scotch_yoke_shm_and_slot_clearance() {
    let spec = MechanismSpec::ScotchYoke {
        name: "stirling_h_yoke".to_owned(),
        crank_r_mm: 15.0,
        phase_offset_rad: FRAC_PI_2,
        slide_thick_mm: 6.8,
        slot_width_mm: 7.0,
    };
    let rep = solve_mechanism(&spec, 72);
    assert!(rep.passed);
    assert!((rep.stroke_mm - 30.0).abs() < 1e-9);
    assert!(rep.slot_clearance_mm.is_some_and(|c| (c - 0.2).abs() < 1e-9));
    assert!((rep.max_velocity_mm_per_rad - 15.0).abs() < 0.05);
    assert!((rep.max_accel_mm_per_rad2 - 15.0).abs() < 0.05);
    if let Some(st0) = rep.states.first() {
        assert!((st0.displacement_mm - 15.0).abs() < 1e-9);
        assert!(st0.secondary_mm.abs() < 1e-9);
    }
}

#[test]
fn beam_pump_four_bar_walking_beam_full_360() {
    let ground = (183.5_f64 - 115.0).hypot(75.0 - 167.0);
    let spec = MechanismSpec::FourBar {
        name: "beam_pump_4bar".to_owned(),
        ground_mm: ground,
        crank_mm: 16.0,
        coupler_mm: 65.0,
        rocker_mm: 70.0,
        elbow_up: true,
    };
    let rep = solve_mechanism(&spec, 72);
    assert!(rep.grashof_ok);
    assert_eq!(rep.steps_converged, 72);
    assert!(rep.stroke_mm > 20.0);
    for st in &rep.states {
        let exact = four_bar_exact(ground, 16.0, 65.0, 70.0, st.theta_rad, true);
        assert!(exact.is_some());
        if let Some((t3, t4, mu)) = exact {
            assert!((st.obliquity_rad - t3).abs() < 1e-6);
            assert!((st.secondary_mm - t4.to_degrees()).abs() < 1e-5);
            assert!((st.transmission_rad - mu).abs() < 1e-6);
        }
    }
}

#[test]
fn radial6_hub_detects_unkeyed_dof2_and_solves_keyed_dof1() {
    let angles: Vec<f64> = (0..6).map(|k| TAU * f64::from(k) / 6.0).collect();
    let unkeyed = MechanismSpec::RadialHub {
        name: "radial6_unkeyed".to_owned(),
        crank_throw_mm: 18.0,
        hub_radius_mm: 16.0,
        rod_len_mm: 60.0,
        cyl_angles_rad: angles.clone(),
        master_keyed: false,
    };
    let rep_u = solve_mechanism(&unkeyed, 36);
    assert_eq!(rep_u.mechanism_dof, 2);
    assert!(!rep_u.passed);

    let keyed = MechanismSpec::RadialHub {
        name: "radial6_keyed".to_owned(),
        crank_throw_mm: 18.0,
        hub_radius_mm: 16.0,
        rod_len_mm: 60.0,
        cyl_angles_rad: angles,
        master_keyed: true,
    };
    let rep_k = solve_mechanism(&keyed, 72);
    assert_eq!(rep_k.mechanism_dof, 1);
    assert_eq!(rep_k.steps_converged, 72);
    assert!(rep_k.passed, "{:?}", rep_k.issues);
    assert_eq!(rep_k.cylinder_strokes_mm.len(), 6);
    for &st in &rep_k.cylinder_strokes_mm {
        assert!(st > 30.0 && st < 45.0, "stroke={st}");
    }
}

#[test]
fn beam_pump_iso4184_v_belt_geometry_exact() {
    let bg = belt_geometry(36.0, 99.0, 120.0, 15.5, 36.0, 0.35, 0.01);
    assert!(bg.is_some());
    let b = bg.unwrap_or_else(|| unreachable!());
    assert!((b.center_distance_mm - 120.9969).abs() < 1e-3);
    assert!(b.wrap_ok);
    assert!(b.wrap_small_deg >= 120.0 && b.wrap_small_deg < 180.0);
    assert!(b.tension_ratio > 5.0);
    let c_back = center_distance_for_length(b.datum_length_mm, 36.0, 99.0);
    assert!(c_back.is_some_and(|c| (c - b.center_distance_mm).abs() < 1.0));
}

#[test]
fn steam_1830_stephenson_link_travels_forward_and_reverse() {
    let fwd = solve_mechanism(
        &MechanismSpec::StephensonLink {
            name: "stephenson_fwd".to_owned(),
            eccentric_r_mm: 2.5,
            advance_rad: 20.0_f64.to_radians(),
            ecc_rod_mm: 54.0,
            link_chord_mm: 23.0,
            link_arc_r_mm: 54.0,
            notch: 1.0,
        },
        72,
    );
    let mid = solve_mechanism(
        &MechanismSpec::StephensonLink {
            name: "stephenson_mid".to_owned(),
            eccentric_r_mm: 2.5,
            advance_rad: 20.0_f64.to_radians(),
            ecc_rod_mm: 54.0,
            link_chord_mm: 23.0,
            link_arc_r_mm: 54.0,
            notch: 0.0,
        },
        72,
    );
    assert!(fwd.passed && mid.passed);
    assert!((fwd.stroke_mm - 5.0).abs() < 0.25);
    assert!(mid.stroke_mm < fwd.stroke_mm);
}

fn tr_z(z: f64) -> Transform3 {
    Transform3::from_translation(Vec3::new(0.0, 0.0, z)).unwrap_or_else(|_| unreachable!())
}

#[test]
fn swept_clash_check_catches_interference_with_skin_model_margin() {
    let head = AssemblyBody {
        name: "head".to_owned(),
        part_type: "head".to_owned(),
        mesh: unit_box_mesh(0.04, 0.04, 0.01),
        pose: tr_z(0.025),
        bends: false,
    };
    let piston = AssemblyBody {
        name: "piston".to_owned(),
        part_type: "piston".to_owned(),
        mesh: unit_box_mesh(0.03, 0.03, 0.02),
        pose: tr_z(0.0),
        bends: false,
    };
    let margin = skin_model_margin_m(0.025, 16.0, 60.0, 0.01);
    assert!(margin > 0.0 && margin < 0.001);

    let safe_steps: Vec<MotionStep> = (0..12)
        .map(|k| {
            let ang = PI * 2.0 * f64::from(k) / 12.0;
            let z = 0.005 * ang.cos();
            MotionStep {
                time_s: f64::from(k) * 0.01,
                label: "safe".to_owned(),
                angle_rad: ang,
                poses: vec![("piston".to_owned(), tr_z(z))],
            }
        })
        .collect();
    let clear = swept_clash_check(&[head.clone(), piston.clone()], &safe_steps, margin, &[]);
    assert!(clear.as_ref().is_ok_and(Vec::is_empty));

    let bad_steps = vec![MotionStep {
        time_s: 0.0,
        label: "tdc_hit".to_owned(),
        angle_rad: 0.0,
        poses: vec![("piston".to_owned(), tr_z(0.016))],
    }];
    let hit = swept_clash_check(&[head, piston], &bad_steps, margin, &[]);
    assert!(hit.as_ref().is_ok_and(|v| !v.is_empty()));
}
