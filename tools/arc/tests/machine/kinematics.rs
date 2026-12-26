use std::f64::consts::{FRAC_PI_2, PI};
use std::fs;
use std::path::Path;
use std::process::Command;

use arc::{Chain, JointKind, KinError, Link, Mat3, Quat, Se3, dot3, norm3, sub3};
use arc::{SimError, mjcf_xml, urdf_xml, xml_escape};

fn mat_diff(a: &Mat3, b: &Mat3) -> f64 {
    a.rows
        .iter()
        .zip(&b.rows)
        .flat_map(|(ra, rb)| ra.iter().zip(rb).map(|(x, y)| (x - y).abs()))
        .fold(0.0, f64::max)
}

fn se3_diff(a: &Se3, b: &Se3) -> f64 {
    mat_diff(&a.rot, &b.rot).max(norm3(sub3(a.pos, b.pos)))
}

fn q_diff(a: &Quat, b: &Quat) -> f64 {
    1.0 - a.dot(b).abs().clamp(0.0, 1.0)
}

fn mk(
    name: &str,
    mass_kg: f64,
    com_m: [f64; 3],
    diag: [f64; 3],
    parent: Option<usize>,
    joint: JointKind,
    origin: Se3,
) -> Link {
    Link {
        name: name.to_owned(),
        mass_kg,
        com_m,
        inertia: [diag[0], 0.0, 0.0, diag[1], 0.0, diag[2]],
        parent,
        joint,
        origin,
    }
}

fn rev(axis: [f64; 3], lower: f64, upper: f64, effort: f64) -> JointKind {
    JointKind::Revolute {
        axis,
        lower,
        upper,
        effort,
        velocity: 2.0,
    }
}

fn prism(axis: [f64; 3], lower: f64, upper: f64, effort: f64) -> JointKind {
    JointKind::Prismatic {
        axis,
        lower,
        upper,
        effort,
        velocity: 1.0,
    }
}

fn arm_3dof() -> Chain {
    Chain {
        links: vec![
            mk(
                "base",
                3.0,
                [0.0, 0.0, 0.05],
                [0.02, 0.02, 0.03],
                None,
                JointKind::Fixed,
                Se3::identity(),
            ),
            mk(
                "shoulder",
                2.0,
                [0.15, 0.0, 0.02],
                [0.01, 0.02, 0.025],
                Some(0),
                rev([0.0, 0.0, 1.0], -PI, PI, 40.0),
                Se3::from_translation([0.0, 0.0, 0.1]),
            ),
            mk(
                "slider",
                1.5,
                [0.1, 0.03, 0.0],
                [0.005, 0.01, 0.012],
                Some(1),
                prism([1.0, 0.0, 0.0], 0.0, 0.5, 60.0),
                Se3::from_translation([0.25, 0.0, 0.0]),
            ),
            mk(
                "wrist",
                1.0,
                [0.12, 0.0, -0.02],
                [0.004, 0.008, 0.009],
                Some(2),
                rev([0.0, 1.0, 0.0], -2.0, 2.0, 25.0),
                Se3::from_axis_angle([0.0, 0.0, 1.0], 0.3, [0.2, 0.0, 0.0]),
            ),
        ],
    }
}

fn arm_6dof() -> Chain {
    Chain {
        links: vec![
            mk(
                "base",
                4.0,
                [0.0, 0.0, 0.04],
                [0.03, 0.03, 0.04],
                None,
                JointKind::Fixed,
                Se3::identity(),
            ),
            mk(
                "j1",
                2.5,
                [0.0, 0.02, 0.08],
                [0.015, 0.015, 0.02],
                Some(0),
                rev([0.0, 0.0, 1.0], -PI, PI, 80.0),
                Se3::from_translation([0.0, 0.0, 0.12]),
            ),
            mk(
                "j2",
                2.2,
                [0.18, 0.0, 0.01],
                [0.008, 0.022, 0.024],
                Some(1),
                rev([0.0, 1.0, 0.0], -2.2, 2.2, 70.0),
                Se3::from_axis_angle([0.0, 0.0, 1.0], 0.2, [0.05, 0.0, 0.18]),
            ),
            mk(
                "j3",
                1.8,
                [0.15, 0.02, 0.0],
                [0.006, 0.016, 0.018],
                Some(2),
                rev([0.0, 1.0, 0.0], -2.4, 2.4, 50.0),
                Se3::from_translation([0.35, 0.0, 0.0]),
            ),
            mk(
                "j4",
                1.1,
                [0.08, 0.0, 0.0],
                [0.003, 0.005, 0.005],
                Some(3),
                prism([1.0, 0.0, 0.0], -0.1, 0.3, 45.0),
                Se3::from_axis_angle([1.0, 0.0, 0.0], 0.4, [0.22, 0.0, 0.0]),
            ),
            mk(
                "j5",
                0.8,
                [0.06, -0.01, 0.01],
                [0.002, 0.003, 0.003],
                Some(4),
                rev([0.0, 0.0, 1.0], -2.0, 2.0, 20.0),
                Se3::from_translation([0.16, 0.0, 0.0]),
            ),
            mk(
                "j6",
                0.5,
                [0.05, 0.0, 0.0],
                [0.001, 0.0015, 0.0015],
                Some(5),
                rev([1.0, 0.0, 0.0], -PI, PI, 15.0),
                Se3::from_axis_angle([0.0, 1.0, 0.0], -0.35, [0.12, 0.0, 0.0]),
            ),
        ],
    }
}

fn verify_jacobian_fd(chain: &Chain, target: usize, q: &[f64]) {
    let jac = chain.jacobian(target, q).unwrap();
    let w0 = chain.forward_kinematics(q).unwrap()[target];
    let eps = 1e-6;
    let d2 = 2.0 * eps;
    for j in 0..chain.dof() {
        let (mut qp, mut qm) = (q.to_vec(), q.to_vec());
        qp[j] += eps;
        qm[j] -= eps;
        let wp = chain.forward_kinematics(&qp).unwrap()[target];
        let wm = chain.forward_kinematics(&qm).unwrap()[target];
        let v_fd = [
            (wp.pos[0] - wm.pos[0]) / d2,
            (wp.pos[1] - wm.pos[1]) / d2,
            (wp.pos[2] - wm.pos[2]) / d2,
        ];
        let mut dr = [[0.0; 3]; 3];
        for r in 0..3 {
            for c in 0..3 {
                dr[r][c] = (wp.rot.rows[r][c] - wm.rot.rows[r][c]) / d2;
            }
        }
        let skew = Mat3::from_rows(dr).mul(&w0.rot.transpose()).rows;
        let w_fd = [skew[2][1], skew[0][2], skew[1][0]];
        let col = jac[j];
        assert!(norm3(sub3(v_fd, [col[0], col[1], col[2]])) < 1e-7);
        assert!(norm3(sub3(w_fd, [col[3], col[4], col[5]])) < 1e-7);
    }
}

fn potential(chain: &Chain, q: &[f64], g: [f64; 3]) -> f64 {
    let world = chain.forward_kinematics(q).unwrap();
    chain
        .links
        .iter()
        .zip(&world)
        .map(|(link, pose)| link.mass_kg * dot3(g, pose.transform_point(link.com_m)))
        .sum()
}

fn verify_gravity_fd(chain: &Chain, q: &[f64], g: [f64; 3]) {
    let tau = chain.gravity_torques(q, g).unwrap();
    let eps = 1e-6;
    for j in 0..chain.dof() {
        let (mut qp, mut qm) = (q.to_vec(), q.to_vec());
        qp[j] += eps;
        qm[j] -= eps;
        let du = (potential(chain, &qp, g) - potential(chain, &qm, g)) / (2.0 * eps);
        assert!(
            (tau[j] + du).abs() < 1e-7,
            "j={j} tau={} -dU={}",
            tau[j],
            -du
        );
    }
}

fn attr<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let rest = xml.get(xml.find(&key)? + key.len()..)?;
    rest.get(..rest.find('"')?)
}

fn check_spd(ixx: f64, iyy: f64, izz: f64, ixy: f64, ixz: f64, iyz: f64) {
    assert!([ixx, iyy, izz, ixy, ixz, iyz].iter().all(|v| v.is_finite()));
    let det2 = ixx * iyy - ixy * ixy;
    let det3 = ixx * (iyy * izz - iyz * iyz) - ixy * (ixy * izz - iyz * ixz)
        + ixz * (ixy * iyz - iyy * ixz);
    assert!(ixx > 0.0 && iyy > 0.0 && izz > 0.0 && det2 > 0.0 && det3 > 0.0);
}

#[test]
fn so3_rodrigues_and_group_laws() {
    let cases = [
        ([1.0, 0.0, 0.0], 0.0),
        ([1.0, 0.0, 0.0], FRAC_PI_2),
        ([0.0, 1.0, 0.0], -1.23),
        ([0.0, 0.0, 1.0], PI),
        ([1.0, 2.0, 3.0], 0.77),
        ([-2.0, 1.5, -0.4], 2.41),
        ([0.0, -3.0, 4.0], 1e-9),
        ([3.0, -1.0, 2.0], -PI),
    ];
    let mut acc = Mat3::identity();
    for (axis, angle) in cases {
        let r = Mat3::from_axis_angle(axis, angle);
        let rq = Quat::from_axis_angle(axis, angle).to_mat3();
        assert!(r.is_proper_rotation(1e-12));
        assert!(mat_diff(&r.transpose().mul(&r), &Mat3::identity()) < 1e-12);
        assert!((r.det() - 1.0).abs() < 1e-12);
        assert!(mat_diff(&r, &rq) < 1e-12);
        acc = acc.mul(&r);
        assert!(acc.is_proper_rotation(1e-12));
    }
}

#[test]
fn quat_double_cover_round_trip_and_slerp() {
    let cases = [
        ([1.0, 0.0, 0.0], 0.3),
        ([1.0, 0.0, 0.0], PI),
        ([0.0, 1.0, 0.0], PI),
        ([0.0, 0.0, 1.0], PI),
        ([1.0, -2.0, 0.5], 1.9),
        ([-0.3, 0.7, 2.2], -2.6),
    ];
    for (axis, angle) in cases {
        let q = Quat::from_axis_angle(axis, angle);
        let neg = Quat::new(-q.w, -q.x, -q.y, -q.z);
        assert!((q.norm() - 1.0).abs() < 1e-12);
        assert!(mat_diff(&q.to_mat3(), &neg.to_mat3()) < 1e-12);
        assert!(q_diff(&q.mul(&q.conjugate()), &Quat::identity()) < 1e-12);
        assert!(q_diff(&q, &Quat::from_mat3(&q.to_mat3())) < 1e-12);
    }
    let qa = Quat::from_axis_angle([0.0, 0.0, 1.0], 0.2);
    let qb = Quat::from_axis_angle([0.0, 0.0, 1.0], 1.4);
    let qm = qa.slerp(&qb, 0.5);
    assert!(q_diff(&qa.slerp(&qb, 0.0), &qa) < 1e-12);
    assert!(q_diff(&qa.slerp(&qb, 1.0), &qb) < 1e-12);
    assert!((qm.norm() - 1.0).abs() < 1e-12);
    assert!(q_diff(&qm, &Quat::from_axis_angle([0.0, 0.0, 1.0], 0.8)) < 1e-12);
}

#[test]
fn se3_associativity_and_inverse() {
    let t1 = Se3::from_axis_angle([1.0, 2.0, -1.0], 0.8, [0.3, -0.4, 0.9]);
    let t2 = Se3::from_axis_angle([-0.5, 1.0, 0.7], -1.3, [1.2, 0.1, -0.6]);
    let t3 = Se3::from_axis_angle([0.2, -0.9, 1.1], 2.1, [-0.7, 0.8, 0.5]);
    assert!(se3_diff(&t1.compose(&t2).compose(&t3), &t1.compose(&t2.compose(&t3))) < 1e-12);
    for t in [t1, t2, t3] {
        let inv = t.inverse();
        assert!(se3_diff(&t.compose(&inv), &Se3::identity()) < 1e-12);
        assert!(se3_diff(&inv.compose(&t), &Se3::identity()) < 1e-12);
        let p = [0.4, -1.1, 2.3];
        assert!(norm3(sub3(inv.transform_point(t.transform_point(p)), p)) < 1e-12);
    }
}

#[test]
fn jacobian_matches_finite_difference_3dof_and_6dof() {
    let c3 = arm_3dof();
    verify_jacobian_fd(&c3, 3, &[0.4, 0.2, -0.7]);
    verify_jacobian_fd(&c3, 3, &[-1.1, 0.35, 1.2]);
    let c6 = arm_6dof();
    verify_jacobian_fd(&c6, 6, &[0.2, -0.4, 0.7, 0.1, -0.5, 0.9]);
    verify_jacobian_fd(&c6, 6, &[-0.8, 0.6, -1.1, 0.22, 0.8, -0.3]);

    let mut reversed = c3.clone();
    reversed.links.reverse();
    for link in &mut reversed.links {
        link.parent = link.parent.map(|p| 3 - p);
    }
    let w_orig = c3.forward_kinematics(&[0.3, 0.15, -0.4]).unwrap();
    let w_rev = reversed.forward_kinematics(&[-0.4, 0.15, 0.3]).unwrap();
    assert!(se3_diff(&w_orig[3], &w_rev[0]) < 1e-12);
}

#[test]
fn gravity_torques_match_potential_energy_gradient() {
    let g = [0.0, 0.0, -9.81];
    let c3 = arm_3dof();
    verify_gravity_fd(&c3, &[0.4, 0.2, -0.7], g);
    verify_gravity_fd(&c3, &[-0.9, 0.4, 0.5], g);
    let c6 = arm_6dof();
    verify_gravity_fd(&c6, &[0.2, -0.4, 0.7, 0.1, -0.5, 0.9], g);
    verify_gravity_fd(&c6, &[-0.6, 0.8, -0.9, 0.05, 0.4, -1.2], g);

    let pendulum = Chain {
        links: vec![
            mk(
                "base",
                1.0,
                [0.0; 3],
                [0.01; 3],
                None,
                JointKind::Fixed,
                Se3::identity(),
            ),
            mk(
                "arm",
                2.0,
                [0.5, 0.0, 0.0],
                [0.01, 0.05, 0.05],
                Some(0),
                rev([0.0, 1.0, 0.0], -PI, PI, 50.0),
                Se3::identity(),
            ),
        ],
    };
    let tau = pendulum.gravity_torques(&[0.0], g).unwrap();
    assert!((tau[0] - (-2.0 * 9.81 * 0.5)).abs() < 1e-12);
}

#[test]
fn ik_damped_ls_converges_within_limits() {
    let c3 = arm_3dof();
    let target = c3.forward_kinematics(&[0.6, 0.25, -0.8]).unwrap()[3].pos;
    let q_sol = c3
        .ik_damped_ls(3, target, &[0.0, 0.05, 0.0], 0.05, 120)
        .unwrap();
    let p_sol = c3.forward_kinematics(&q_sol).unwrap()[3].pos;
    assert!(norm3(sub3(p_sol, target)) < 1e-4);

    let c6 = arm_6dof();
    let t6 = c6
        .forward_kinematics(&[0.3, -0.5, 0.8, 0.12, -0.4, 0.2])
        .unwrap()[6]
        .pos;
    let q6 = c6.ik_damped_ls(6, t6, &[0.0; 6], 0.05, 150).unwrap();
    let p6 = c6.forward_kinematics(&q6).unwrap()[6].pos;
    assert!(norm3(sub3(p6, t6)) < 1e-4);
    for (link, &qv) in c6.links.iter().skip(1).zip(&q6) {
        let (lo, hi) = link.joint.limits().unwrap();
        assert!(qv >= lo - 1e-12 && qv <= hi + 1e-12);
    }

    let far = c6
        .ik_damped_ls(6, [10.0, 0.0, 0.0], &[0.0; 6], 0.05, 40)
        .unwrap();
    for (link, &qv) in c6.links.iter().skip(1).zip(&far) {
        let (lo, hi) = link.joint.limits().unwrap();
        assert!(qv.is_finite() && qv >= lo - 1e-12 && qv <= hi + 1e-12);
    }
    assert!(matches!(
        c3.jacobian(99, &[0.0; 3]),
        Err(KinError::LinkOutOfRange { .. })
    ));
}

#[test]
fn rom_self_collision_detects_fold_and_clears_limited() {
    let make = |lo: f64, hi: f64| Chain {
        links: vec![
            mk(
                "base",
                1.0,
                [0.0; 3],
                [0.01; 3],
                None,
                JointKind::Fixed,
                Se3::identity(),
            ),
            mk(
                "upper",
                1.0,
                [0.25, 0.0, 0.0],
                [0.01; 3],
                Some(0),
                rev([0.0, 0.0, 1.0], -0.5, 0.5, 10.0),
                Se3::identity(),
            ),
            mk(
                "fore",
                1.0,
                [0.25, 0.0, 0.0],
                [0.01; 3],
                Some(1),
                rev([0.0, 0.0, 1.0], lo, hi, 10.0),
                Se3::from_translation([0.5, 0.0, 0.0]),
            ),
        ],
    };
    let bounds = [
        (0, [-0.1, -0.1, -0.1], [0.1, 0.1, 0.1]),
        (1, [0.0, -0.05, -0.05], [0.5, 0.05, 0.05]),
        (2, [0.0, -0.05, -0.05], [0.5, 0.05, 0.05]),
    ];
    let hits = make(-PI, PI).sweep_rom_collisions(&bounds, 9);
    assert!(hits.iter().any(|h| h.link_a == 0 && h.link_b == 2));
    assert!(make(-1.2, 1.2).sweep_rom_collisions(&bounds, 9).is_empty());
}

#[test]
fn urdf_and_mjcf_cli_export_and_xml_escaping() {
    let dir = crate::place::own(module_path!()).join("sim_export");
    fs::create_dir_all(&dir).unwrap();
    for example in ["collar.arcl", "bracket.arcl"] {
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/parts")
            .join(example);
        let stem = dir.join(example.trim_end_matches(".arcl"));
        let out = Command::new(env!("CARGO_BIN_EXE_arc"))
            .args([
                "render",
                src.to_str().unwrap(),
                "--to",
                "urdf,mjcf",
                "-o",
                stem.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        let log = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        assert!(out.status.success(), "{example}: {log}");

        let urdf = fs::read_to_string(stem.with_extension("urdf")).unwrap();
        assert!(urdf.contains("<robot name=") && urdf.contains("</robot>"));
        let mass: f64 = attr(&urdf, "value").unwrap().parse().unwrap();
        assert!(mass.is_finite() && mass > 0.0);
        let p = |k: &str| -> f64 { attr(&urdf, k).unwrap().parse().unwrap() };
        check_spd(p("ixx"), p("iyy"), p("izz"), p("ixy"), p("ixz"), p("iyz"));

        let mjcf = fs::read_to_string(stem.with_extension("mjcf")).unwrap();
        assert!(mjcf.contains("<mujoco model=") && mjcf.contains("<compiler angle=\"radian\"/>"));
        assert!(mjcf.contains("<worldbody>") && mjcf.contains("</mujoco>"));
        let fi: Vec<f64> = attr(&mjcf, "fullinertia")
            .unwrap()
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(fi.len(), 6);
        check_spd(fi[0], fi[1], fi[2], fi[3], fi[4], fi[5]);
    }

    assert_eq!(
        xml_escape("a&b<c>d\"e'f"),
        "a&amp;b&lt;c&gt;d&quot;e&apos;f"
    );
    let mut special = arm_3dof();
    special.links[0].name = "base&<\"0\">'s".to_owned();
    let meshes: Vec<String> = special
        .links
        .iter()
        .map(|l| format!("{}.stl", l.name))
        .collect();
    let urdf = urdf_xml("bot<&\"'>", &special, &meshes).unwrap();
    assert!(urdf.contains("name=\"bot&lt;&amp;&quot;&apos;&gt;\""));
    assert!(urdf.contains("name=\"base&amp;&lt;&quot;0&quot;&gt;&apos;s\""));
    assert!(urdf.contains("type=\"revolute\"") && urdf.contains("type=\"prismatic\""));
    let mjcf = mjcf_xml("bot<&\"'>", &special, &meshes).unwrap();
    assert!(mjcf.contains("model=\"bot&lt;&amp;&quot;&apos;&gt;\""));
    assert!(
        mjcf.contains("type=\"hinge\"")
            && mjcf.contains("type=\"slide\"")
            && mjcf.contains("<motor ")
    );
    assert_eq!(
        urdf_xml("empty", &Chain::default(), &[]),
        Err(SimError::Empty)
    );
    assert!(matches!(
        mjcf_xml("mismatch", &special, &[]),
        Err(SimError::MeshCountMismatch { .. })
    ));
    special.links[0].mass_kg = -1.0;
    assert!(matches!(
        urdf_xml("bad", &special, &meshes),
        Err(SimError::InvalidMass { .. })
    ));
    special.links[0].mass_kg = 1.0;
    special.links[0].inertia = [1.0, 2.0, 0.0, 1.0, 0.0, 1.0];
    assert!(matches!(
        mjcf_xml("bad_i", &special, &meshes),
        Err(SimError::InvalidInertia { .. })
    ));
}
