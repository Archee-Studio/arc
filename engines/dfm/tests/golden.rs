use arc_dfm::{
    DraftFace, FaceId, Hole, InternalEdge, Part, Process, Profile, Thresholds, UndercutFace, Wall,
    analyze,
};
use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x6466_6d31),
        ..ProptestConfig::default()
    })]

    #[test]
    fn dfm_rules_are_monotone_in_safe_direction(
        wall_a in 0.2_f64..4.0,
        wall_delta in 0.0_f64..3.0,
        draft_a in 0.0_f64..5.0,
        draft_delta in 0.0_f64..5.0,
        fillet_a in 0.1_f64..3.0,
        fillet_delta in 0.0_f64..3.0,
        undercut_a in 0.0_f64..20.0,
        undercut_delta in 0.0_f64..20.0,
        depth_a in 2.0_f64..30.0,
        depth_delta in 0.0_f64..20.0,
    ) {
        let profile = Profile::new(
            "prop",
            Process::InjectionMoulding,
            "abs",
            Thresholds {
                min_wall_mm: 1.5,
                min_internal_fillet_mm: 0.8,
                max_hole_depth_ratio: 5.0,
                min_draft_deg: 1.5,
                max_undercut_area_mm2: 0.0,
                min_bend_radius_ratio: 1.0,
            },
        );
        let mk = |wall: f64, draft: f64, fillet: f64, undercut: f64, depth: f64| {
            let mut part = Part::new("prop");
            part.walls.push(Wall {
                face_a: FaceId(1),
                face_b: FaceId(10),
                thickness_mm: wall,
            });
            part.draft_faces.push(DraftFace {
                face: FaceId(2),
                angle_deg: draft,
            });
            part.internal_edges.push(InternalEdge {
                face: FaceId(3),
                radius_mm: fillet,
            });
            part.undercut_faces.push(UndercutFace {
                face: FaceId(4),
                area_mm2: undercut,
            });
            part.holes.push(Hole {
                feature: "h1".to_owned(),
                diameter_mm: 5.0,
                depth_mm: depth,
            });
            part
        };
        let stricter = mk(
            wall_a,
            draft_a,
            fillet_a,
            undercut_a + undercut_delta,
            depth_a + depth_delta,
        );
        let safer = mk(
            wall_a + wall_delta,
            draft_a + draft_delta,
            fillet_a + fillet_delta,
            undercut_a,
            depth_a,
        );
        let f_strict = analyze(&stricter, &profile).unwrap();
        let f_safe = analyze(&safer, &profile).unwrap();
        for (a, b) in f_strict.iter().zip(&f_safe) {
            prop_assert_eq!(a.rule, b.rule);
            if a.passed() {
                prop_assert!(b.passed(), "monotone violation for {}", a.rule);
            }
        }
    }
}
