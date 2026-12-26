use super::check;
use arc_design::{Design, Library, design};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

fn solve(text: &str) -> (Design, Vec<Body>) {
    let library = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None).unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
}

fn box_leaf(path: &str, l: f64, w: f64, h: f64, at: V3) -> Leaf {
    Leaf::new(
        path,
        Shape::Extrude {
            outline: Outline::polygon(&[
                (-w / 2.0, -h / 2.0),
                (w / 2.0, -h / 2.0),
                (w / 2.0, h / 2.0),
                (-w / 2.0, h / 2.0),
            ]),
            length: l,
        },
        Pose::new(at, V3::X, V3::Y),
    )
}

#[test]
fn flags_near_coplanar_zfighting_and_ignores_csg_nudge() {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let zfight = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 20.0, 20.0, 20.0, V3::default()),
            box_leaf("asm.b", 10.0, 12.0, 12.0, V3::new(10.1, 0.0, 0.0)),
        ],
    };
    let notes = check(&design, &[zfight]);
    assert!(
        notes.iter().any(|n| n.message.contains("near-coplanar")),
        "expected z-fighting note, got {notes:?}"
    );
    let nudge = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 20.0, 20.0, 20.0, V3::default()),
            box_leaf("asm.b", 10.0, 12.0, 12.0, V3::new(10.01, 0.0, 0.0)),
        ],
    };
    let clean = check(&design, &[nudge]);
    assert!(
        clean.iter().all(|n| !n.message.contains("near-coplanar")),
        "0.01 mm nudge should pass, got {clean:?}"
    );
}

#[test]
fn flags_disconnected_post_cut_solid_islands() {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let separated = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 10.0, 10.0, 10.0, V3::default()),
            box_leaf("asm.b", 10.0, 10.0, 10.0, V3::new(30.0, 0.0, 0.0)),
        ],
    };
    let notes = check(&design, &[separated]);
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("disconnected solid islands")),
        "expected island note, got {notes:?}"
    );
    let sliced = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 10.0, 10.0, 10.0, V3::default()),
            box_leaf("asm.b", 10.0, 10.0, 10.0, V3::new(10.0, 0.0, 0.0)),
            box_leaf("asm.cut", 2.0, 20.0, 20.0, V3::new(9.0, 0.0, 0.0)).hole(),
        ],
    };
    let sliced_notes = check(&design, &[sliced]);
    assert!(
        sliced_notes
            .iter()
            .any(|n| n.message.contains("disconnected solid islands")),
        "expected cut-separated island note, got {sliced_notes:?}"
    );
}

#[test]
fn joined_solid_body_emits_no_island_or_zfight_notes() {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let joined = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 10.0, 10.0, 10.0, V3::default()),
            box_leaf("asm.b", 10.0, 10.0, 10.0, V3::new(10.0, 0.0, 0.0)),
        ],
    };
    let notes = check(&design, &[joined]);
    assert!(notes.is_empty(), "expected clean body, got {notes:?}");

    let cyl = |path: &str, x: f64, len: f64, r: f64| {
        Leaf::new(
            path,
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, 0.0), (len, 0.0), (len, r), (0.0, r)]),
                sweep: std::f64::consts::TAU,
            },
            Pose::new(V3::new(x, 0.0, 0.0), V3::X, V3::Y),
        )
    };
    let shaft = Body {
        path: "asm".to_owned(),
        leaves: vec![
            cyl("asm.a", 42.0, 70.0, 25.0),
            cyl("asm.b", 112.0, 10.0, 31.0),
        ],
    };
    let shaft_notes = check(&design, &[shaft]);
    assert!(
        shaft_notes.is_empty(),
        "coaxial touching cylinders should connect: {shaft_notes:?}"
    );
}

#[test]
fn flags_overlapping_aabb_leaves_split_by_through_cut() {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let split = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 12.0, 10.0, 10.0, V3::new(0.0, 0.0, 0.0)),
            box_leaf("asm.b", 12.0, 10.0, 10.0, V3::new(8.0, 0.0, 0.0)),
            box_leaf("asm.cut", 6.0, 20.0, 20.0, V3::new(7.0, 0.0, 0.0)).hole(),
        ],
    };
    let notes = check(&design, &[split]);
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("disconnected solid islands")),
        "expected cut-split overlapping-AABB blocks to be flagged, got {notes:?}"
    );
}

#[test]
fn sweep_dsu_matches_all_pairs_on_many_scattered_and_cut_leaves() {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let mut leaves = Vec::new();
    for i in 0_u32..40 {
        let x = f64::from(i) * 10.0;
        leaves.push(box_leaf(
            &format!("asm.b{i}"),
            10.0,
            10.0,
            10.0,
            V3::new(x, 0.0, 0.0),
        ));
    }
    leaves.push(box_leaf("asm.cut", 4.0, 20.0, 20.0, V3::new(98.0, 0.0, 0.0)).hole());
    leaves.push(box_leaf(
        "asm.zfight",
        10.0,
        10.0,
        10.0,
        V3::new(20.1, 0.0, 0.0),
    ));
    let body = Body {
        path: "asm".to_owned(),
        leaves,
    };
    let notes = check(&design, &[body]);
    assert!(
        notes.iter().any(|n| n
            .message
            .contains("splits into 2 disconnected solid islands")),
        "expected 2 islands after cut, got {notes:?}"
    );
    assert!(
        notes.iter().any(|n| n.message.contains("near-coplanar")),
        "expected z-fighting note, got {notes:?}"
    );
}

#[test]
fn touching_cylinders_with_shoulder_groove_stay_connected() {
    let (design, _) =
        solve("arc 0.1.0\n\npart asm {\n  a = cylinder { d = 30 mm, length = 40 mm }\n}\n");
    let cyl = |path: &str, x: f64, len: f64, r: f64| {
        Leaf::new(
            path,
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, 0.0), (len, 0.0), (len, r), (0.0, r)]),
                sweep: std::f64::consts::TAU,
            },
            Pose::new(V3::new(x, 0.0, 0.0), V3::X, V3::Y),
        )
    };
    let groove = Leaf::new(
        "asm.relief",
        Shape::Turn {
            outline: Outline::polygon(&[(39.8, 14.7), (42.2, 14.7), (42.2, 15.1), (39.8, 15.1)]),
            sweep: std::f64::consts::TAU,
        },
        Pose::new(V3::default(), V3::X, V3::Y),
    )
    .hole();
    let body = Body {
        path: "asm".to_owned(),
        leaves: vec![
            cyl("asm.seat", 0.0, 40.0, 15.0),
            cyl("asm.collar", 40.0, 12.0, 21.0),
            groove,
        ],
    };
    let notes = check(&design, &[body]);
    assert!(
        notes.iter().all(|n| !n.message.contains("disconnected")),
        "shoulder undercut must not split shaft: {notes:?}"
    );
}

#[test]
fn slanted_cone_seam_with_central_bore_stays_connected() {
    let (design, _) =
        solve("arc 0.1.0\n\npart asm {\n  a = cylinder { d = 40 mm, length = 20 mm }\n}\n");
    let make_body = |pose: Pose| {
        let crown = Leaf::new(
            "asm.crown",
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, 30.0), (10.0, 45.0), (14.0, 40.0), (2.0, 22.0)]),
                sweep: std::f64::consts::TAU,
            },
            pose,
        );
        let core = Leaf::new(
            "asm.body",
            Shape::Turn {
                outline: Outline::polygon(&[
                    (2.0, 0.0),
                    (2.0, 22.0),
                    (14.0, 40.0),
                    (22.0, 40.0),
                    (22.0, 0.0),
                ]),
                sweep: std::f64::consts::TAU,
            },
            pose,
        );
        let bore = Leaf::new(
            "asm.opening",
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, 0.0), (22.0, 0.0), (22.0, 4.0), (0.0, 4.0)]),
                sweep: std::f64::consts::TAU,
            },
            pose,
        )
        .hole();
        Body {
            path: "asm".to_owned(),
            leaves: vec![crown, core, bore],
        }
    };
    let unrotated = check(
        &design,
        &[make_body(Pose::new(V3::default(), V3::X, V3::Y))],
    );
    assert!(
        unrotated
            .iter()
            .all(|n| !n.message.contains("disconnected")),
        "unrotated cone+bore must stay connected: {unrotated:?}"
    );
    let rotated = check(
        &design,
        &[make_body(Pose::new(V3::default(), V3::Z, V3::Y))],
    );
    assert!(
        rotated.iter().all(|n| !n.message.contains("disconnected")),
        "rotated cone+bore must stay connected: {rotated:?}"
    );
}

#[test]
fn flags_thin_kerf_cut_splitting_touching_blocks() {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let kerf = Body {
        path: "asm".to_owned(),
        leaves: vec![
            box_leaf("asm.a", 10.0, 10.0, 10.0, V3::default()),
            box_leaf("asm.b", 10.0, 10.0, 10.0, V3::new(10.0, 0.0, 0.0)),
            box_leaf("asm.cut", 0.02, 20.0, 20.0, V3::new(9.99, 0.0, 0.0)).hole(),
        ],
    };
    let notes = check(&design, &[kerf]);
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("disconnected solid islands")),
        "expected 0.02 mm kerf to split blocks, got {notes:?}"
    );
}

fn turned(path: &str, band: (f64, f64), radii: (f64, f64), pose: Pose) -> Leaf {
    let ((x0, x1), (inner, outer)) = (band, radii);
    Leaf::new(
        path,
        Shape::Turn {
            outline: Outline::polygon(&[(x0, inner), (x1, inner), (x1, outer), (x0, outer)]),
            sweep: std::f64::consts::TAU,
        },
        pose,
    )
}

fn split(leaves: Vec<Leaf>) -> bool {
    let (design, _) = solve(
        "arc 0.1.0\n\npart asm {\n  a = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    );
    let body = Body {
        path: "asm".to_owned(),
        leaves,
    };
    let notes = check(&design, &[body]);
    notes
        .iter()
        .any(|note| note.message.contains("disconnected"))
}

#[test]
fn a_thin_seam_is_found_at_every_angle() {
    for step in 0_u32..24 {
        let angle = f64::from(step).mul_add(7.5, 1.0_f64).to_radians();
        for wall in [0.5, 1.0, 6.0] {
            let y = V3::new(0.0, angle.cos(), angle.sin());
            let pose = Pose::new(V3::new(3.0, -40.0, 12.0), V3::X, y);
            let bolt = |turn: f64| {
                let (sin, cos) = (turn + angle).sin_cos();
                let at = pose.at + V3::new(0.0, 60.0 * cos, 60.0 * sin);
                turned(
                    "asm.hole",
                    (-1.0, 11.0),
                    (0.0, 4.5),
                    Pose::new(at, V3::X, V3::Y),
                )
                .hole()
            };
            let mut ring = vec![
                turned("asm.plate", (0.0, 10.0), (0.0, 70.0), pose),
                turned("asm.rim", (10.0, 22.0), (50.0 - wall, 50.0), pose),
            ];
            ring.extend((0_u32..4).map(|turn| bolt(f64::from(turn) * std::f64::consts::FRAC_PI_2)));
            ring.push(turned("asm.bore", (-1.0, 11.0), (0.0, 30.0), pose).hole());
            assert!(!split(ring.clone()), "ring {step} {wall}");
            ring.push(turned("asm.kerf", (9.9, 10.1), (40.0, 80.0), pose).hole());
            assert!(split(ring), "cut ring {step} {wall}");

            let bar = |path: &str, x: f64, length: f64, wide: f64, high: f64| {
                let shape = box_leaf(path, length, wide, high, V3::default()).shape;
                Leaf::new(path, shape, Pose::new(V3::new(x, 0.0, 0.0), V3::X, y))
            };
            let rib = vec![
                bar("asm.base", 0.0, 10.0, 90.0, 90.0),
                bar("asm.rib", 10.0, 20.0, 80.0, wall),
                bar("asm.slot", 5.0, 10.0, 20.0, 60.0).hole(),
            ];
            assert!(!split(rib.clone()), "rib {step} {wall}");
            let mut cut = rib;
            cut.push(bar("asm.kerf", 9.9, 0.2, 99.0, 99.0).hole());
            assert!(split(cut), "cut rib {step} {wall}");
        }
    }
}
