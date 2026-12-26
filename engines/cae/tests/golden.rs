use arc_cae::parts::{
    BeamTheory, Dof, ElementKind, Frame, Id, LoadCase, Material, Member, NodalLoad, Node, Profile,
    Section, Support,
};
use arc_cae::{CaeError, Options, judge, solve};
use proptest::prelude::{ProptestConfig, prop_assert, proptest};

#[expect(clippy::unwrap_used, reason = "test fixture helper")]
fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn cantilever() -> Frame {
    Frame {
        nodes: vec![
            Node {
                id: id("A"),
                x_m: 0.0,
                y_m: 0.0,
                z_m: 0.0,
            },
            Node {
                id: id("B"),
                x_m: 1.0,
                y_m: 0.0,
                z_m: 0.0,
            },
        ],
        materials: vec![Material {
            id: id("S"),
            e_pa: 210e9,
            nu: 0.3,
            yield_pa: Some(250e6),
            density_kg_m3: None,
        }],
        sections: vec![Section {
            id: id("P"),
            profile: Profile::Rect {
                height_m: 0.05,
                width_m: 0.02,
            },
        }],
        members: vec![Member {
            id: id("M"),
            n1: id("A"),
            n2: id("B"),
            section: id("P"),
            material: id("S"),
            normal: Some([0.0, 1.0, 0.0]),
            kind: ElementKind::Frame,
            theory: BeamTheory::EulerBernoulli,
        }],
        supports: Some(vec![Support {
            node: id("A"),
            dofs: Dof::ALL.to_vec(),
            prescribed: None,
        }]),
        load_cases: Some(vec![LoadCase {
            id: id("LC1"),
            loads: vec![NodalLoad {
                node: id("B"),
                force_n: [0.0, -100.0, 0.0],
                moment_nm: [0.0, 0.0, 0.0],
            }],
        }]),
    }
}

#[test]
fn a_cantilever_matches_beam_theory() {
    let frame = cantilever();
    let options = Options {
        elements_per_member: 8,
        safety_factor: Some(1.5),
        deflection_limit_mm: Some(2.0),
        ..Options::default()
    };
    let solution = solve(&frame, "LC1", &options).unwrap();
    let answer = judge(&frame, &solution, &options, "beam");
    assert!(answer.pass());
    let value = |check: &str| {
        answer
            .findings
            .iter()
            .find(|finding| finding.check == check)
            .unwrap()
            .value
    };
    let expected_mm =
        (100.0 * 1.0_f64.powi(3)) / (3.0 * 210e9 * (0.02 * 0.05_f64.powi(3) / 12.0)) * 1e3;
    assert!((value("deflection") - expected_mm).abs() < 1e-6);
    assert!((value("strength_M") - 12.0).abs() < 0.05);
    assert!(matches!(
        solve(&frame, "NOPE", &options),
        Err(CaeError::UnknownCase(_))
    ));
}

#[test]
fn a_limit_nobody_gave_is_named() {
    let frame = cantilever();
    let options = Options::default();
    let solution = solve(&frame, "LC1", &options).unwrap();
    let answer = judge(&frame, &solution, &options, "beam");
    assert_eq!(answer.findings.len(), 3);
    assert_eq!(
        answer.skipped,
        [
            "beam gives no deflection_limit",
            "beam gives no safety_factor, so stress is not judged"
        ]
    );
}

#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test fixture helper"
)]
fn worst(profile: Profile, force: [f64; 3], moment: [f64; 3]) -> Result<f64, CaeError> {
    let mut frame = cantilever();
    frame.sections[0].profile = profile;
    let load = &mut frame.load_cases.as_mut().unwrap()[0].loads[0];
    load.force_n = force;
    load.moment_nm = moment;
    let solution = solve(&frame, "LC1", &Options::default())?;
    Ok(solution.members[0].sigma_max_pa * 1e-6)
}

#[test]
fn torsion_counts_in_every_section() {
    let root = 3.0_f64.sqrt();
    let near = |found: f64, wanted: f64| {
        assert!((found / wanted - 1.0).abs() < 1e-3, "{found} {wanted}");
    };
    let twist = [1000.0, 0.0, 0.0];
    let pipe = || Profile::Pipe {
        d_m: 0.05,
        t_m: 0.005,
    };
    near(worst(pipe(), [0.0; 3], twist).unwrap(), 69.010 * root);
    let square = Profile::Rect {
        height_m: 0.04,
        width_m: 0.04,
    };
    near(
        worst(square, [0.0; 3], twist).unwrap(),
        1000.0 / (0.208 * 0.04_f64.powi(3)) * 1e-6 * root,
    );
    let flat = Profile::Rect {
        height_m: 0.1,
        width_m: 0.01,
    };
    near(
        worst(flat, [0.0; 3], twist).unwrap(),
        1000.0 / (0.1 * 1e-4) * 3.0 * 1.0681 * 1e-6 * root,
    );
    let hollow = Profile::Box {
        height_m: 0.104,
        width_m: 0.064,
        t_m: 0.004,
    };
    near(
        worst(hollow, [0.0; 3], twist).unwrap(),
        (20.8333 + 2.2222) * root,
    );
    near(
        worst(pipe(), [100_000.0, 0.0, 0.0], [300.0, 0.0, 400.0]).unwrap(),
        ((141.471 + 55.208_f64).powi(2) + 3.0 * 20.703_f64.powi(2)).sqrt(),
    );
}

#[test]
fn a_section_with_no_torsion_formula_is_refused() {
    let thick = || Profile::Box {
        height_m: 0.1,
        width_m: 0.1,
        t_m: 0.03,
    };
    let error = worst(thick(), [0.0; 3], [1000.0, 0.0, 0.0]).unwrap_err();
    assert!(
        error.to_string().contains("member M carries 1000.000 N m"),
        "{error}"
    );
    assert!(worst(thick(), [0.0, -100.0, 0.0], [0.0; 3]).is_ok());
}

#[test]
fn circle_profile_and_biaxial_axisymmetric_bending_and_moments() {
    let circle = Profile::Circle { d_m: 0.04 };
    let props = circle.properties().unwrap();
    let expected_a = std::f64::consts::PI / 4.0 * 0.04_f64.powi(2);
    let expected_i = std::f64::consts::PI / 64.0 * 0.04_f64.powi(4);
    assert!((props.area_m2 - expected_a).abs() < 1e-12);
    assert!((props.iy_m4 - expected_i).abs() < 1e-12);
    assert!((props.iz_m4 - expected_i).abs() < 1e-12);
    assert!((props.j_m4 - 2.0 * expected_i).abs() < 1e-12);
    assert!((props.shear_area_y_m2 - 0.9 * expected_a).abs() < 1e-12);
    assert!((props.shear_area_z_m2 - 0.9 * expected_a).abs() < 1e-12);
    assert!(props.axisymmetric);

    let box_p = Profile::Box {
        height_m: 0.10,
        width_m: 0.05,
        t_m: 0.004,
    }
    .properties()
    .unwrap();
    assert!((box_p.shear_area_y_m2 - 2.0 * 0.004 * 0.10).abs() < 1e-12);
    assert!((box_p.shear_area_z_m2 - 2.0 * 0.004 * 0.05).abs() < 1e-12);

    let mut frame = cantilever();
    frame.sections[0].profile = circle;
    let load = &mut frame.load_cases.as_mut().unwrap()[0].loads[0];
    load.force_n = [0.0; 3];
    load.moment_nm = [0.0, 300.0, 400.0];
    let solution = solve(&frame, "LC1", &Options::default()).unwrap();
    let expected_bending = 500.0 * 0.02 / expected_i;
    assert!((solution.members[0].sigma_max_pa / expected_bending - 1.0).abs() < 1e-6);
    assert!(
        solution.equilibrium_error <= 1e-6,
        "equilibrium_error = {}",
        solution.equilibrium_error
    );
    let rx = solution.reactions.iter().find(|r| r.node == "A").unwrap();
    assert!((rx.moment_nm[1] + 300.0).abs() < 1e-3);
    assert!((rx.moment_nm[2] + 400.0).abs() < 1e-3);
}

#[test]
fn parallel_member_normal_and_zero_elements_are_handled() {
    let mut frame = cantilever();
    frame.members[0].normal = Some([1.0, 0.0, 0.0]);
    assert!(solve(&frame, "LC1", &Options::default()).is_err());

    let valid = cantilever();
    let zero_elems = Options {
        elements_per_member: 0,
        ..Options::default()
    };
    assert!(solve(&valid, "LC1", &zero_elems).is_err());
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 48,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x6361_6531),
        ..ProptestConfig::default()
    })]

    #[test]
    fn cantilever_satisfies_equilibrium_and_linear_stiffness_scaling(
        length in 0.5_f64..4.0,
        height in 0.03_f64..0.15,
        width in 0.02_f64..0.10,
        force in 10.0_f64..5000.0,
        young_gpa in 50.0_f64..300.0,
    ) {
        let mut frame = cantilever();
        frame.nodes[1].x_m = length;
        frame.materials[0].e_pa = young_gpa * 1e9;
        frame.sections[0].profile = Profile::Rect {
            height_m: height,
            width_m: width,
        };
        frame.load_cases.as_mut().unwrap()[0].loads[0].force_n = [0.0, -force, 0.0];

        let opts = Options {
            elements_per_member: 4,
            ..Options::default()
        };
        let one = solve(&frame, "LC1", &opts).unwrap();
        prop_assert!(one.equilibrium_error <= 1e-6);
        let delta1 = one.delta_max_m * 1e3;
        let iz = width * height.powi(3) / 12.0;
        let expected_mm = force * length.powi(3) / (3.0 * young_gpa * 1e9 * iz) * 1e3;
        prop_assert!((delta1 - expected_mm).abs() <= expected_mm * 1e-6 + 1e-9);

        frame.load_cases.as_mut().unwrap()[0].loads[0].force_n = [0.0, -2.0 * force, 0.0];
        let delta2 = solve(&frame, "LC1", &opts).unwrap().delta_max_m * 1e3;
        prop_assert!((delta2 - 2.0 * delta1).abs() <= delta2 * 1e-6 + 1e-9);
    }
}
