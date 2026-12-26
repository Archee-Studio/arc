use std::f64::consts::{PI, TAU};

use arc_mesh::{
    Detail, InertiaTensor, MassProps, Skin, combine_mass_props, gravity_torque, skin, whole,
};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

const STEEL_KG_M3: f64 = 7850.0;
const ALUMINUM_KG_M3: f64 = 2700.0;
const FINE: Detail = Detail {
    sag: 0.01,
    fair: true,
};

fn close_rel(actual: f64, expected: f64, tol: f64, label: &str) {
    let scale = expected.abs().max(1e-18);
    let err = (actual - expected).abs() / scale;
    assert!(
        err < tol,
        "{label}: actual={actual:.12e} expected={expected:.12e} rel_err={err:.3e} tol={tol:.1e}"
    );
}

fn close_abs(actual: f64, expected: f64, tol: f64, label: &str) {
    let err = (actual - expected).abs();
    assert!(
        err < tol,
        "{label}: actual={actual:.12e} expected={expected:.12e} abs_err={err:.3e} tol={tol:.1e}"
    );
}

fn close_tensor(actual: &InertiaTensor, expected: &InertiaTensor, rel_tol: f64, label: &str) {
    let scale = expected
        .ixx
        .abs()
        .max(expected.iyy.abs())
        .max(expected.izz.abs())
        .max(1e-18);
    let pairs = [
        ("ixx", actual.ixx, expected.ixx),
        ("iyy", actual.iyy, expected.iyy),
        ("izz", actual.izz, expected.izz),
        ("ixy", actual.ixy, expected.ixy),
        ("ixz", actual.ixz, expected.ixz),
        ("iyz", actual.iyz, expected.iyz),
    ];
    for (name, a, e) in pairs {
        let err = (a - e).abs() / scale;
        assert!(
            err < rel_tol,
            "{label}.{name}: actual={a:.12e} expected={e:.12e} rel_err={err:.3e} tol={rel_tol:.1e}"
        );
    }
}

fn box_skin(ax: f64, by: f64, cz: f64, pose: Pose) -> Skin {
    let rect = [
        (-by / 2.0, -cz / 2.0),
        (by / 2.0, -cz / 2.0),
        (by / 2.0, cz / 2.0),
        (-by / 2.0, cz / 2.0),
    ];
    let leaf = Leaf::new(
        "box",
        Shape::Extrude {
            outline: Outline::polygon(&rect),
            length: ax,
        },
        pose,
    );
    skin(&leaf, 0.0, FINE)
}

fn cylinder_skin(radius: f64, height: f64, pose: Pose) -> Skin {
    let leaf = Leaf::new(
        "cyl",
        Shape::Turn {
            outline: Outline::polygon(&[
                (0.0, 0.0),
                (height, 0.0),
                (height, radius),
                (0.0, radius),
            ]),
            sweep: TAU,
        },
        pose,
    );
    skin(&leaf, radius, FINE)
}

fn annulus_skin(r_outer: f64, r_inner: f64, height: f64) -> Skin {
    let leaf = Leaf::new(
        "ring",
        Shape::Turn {
            outline: Outline::polygon(&[
                (0.0, r_inner),
                (height, r_inner),
                (height, r_outer),
                (0.0, r_outer),
            ]),
            sweep: TAU,
        },
        Pose::default(),
    );
    skin(&leaf, r_outer, FINE)
}

fn l_bracket_skin(pose: Pose) -> Skin {
    let outline = Outline::polygon(&[
        (0.0, 0.0),
        (80.0, 0.0),
        (80.0, 15.0),
        (20.0, 15.0),
        (20.0, 60.0),
        (0.0, 60.0),
    ]);
    let leaf = Leaf::new(
        "l",
        Shape::Extrude {
            outline,
            length: 40.0,
        },
        pose,
    );
    skin(&leaf, 0.0, FINE)
}

fn rotation_matrix(axis: [f64; 3], angle_rad: f64) -> [[f64; 3]; 3] {
    let norm = axis[0]
        .mul_add(axis[0], axis[1].mul_add(axis[1], axis[2] * axis[2]))
        .sqrt();
    let (ux, uy, uz) = (axis[0] / norm, axis[1] / norm, axis[2] / norm);
    let (s, c) = angle_rad.sin_cos();
    let omc = 1.0 - c;
    [
        [
            ux * ux * omc + c,
            ux * uy * omc - uz * s,
            ux * uz * omc + uy * s,
        ],
        [
            uy * ux * omc + uz * s,
            uy * uy * omc + c,
            uy * uz * omc - ux * s,
        ],
        [
            uz * ux * omc - uy * s,
            uz * uy * omc + ux * s,
            uz * uz * omc + c,
        ],
    ]
}

fn apply_rot(r: [[f64; 3]; 3], p: V3) -> V3 {
    let [r0, r1, r2] = r;
    V3::new(
        r0[0].mul_add(p.x, r0[1].mul_add(p.y, r0[2] * p.z)),
        r1[0].mul_add(p.x, r1[1].mul_add(p.y, r1[2] * p.z)),
        r2[0].mul_add(p.x, r2[1].mul_add(p.y, r2[2] * p.z)),
    )
}

fn transform_skin(base: &Skin, r: [[f64; 3]; 3], shift: V3) -> Skin {
    Skin {
        points: base
            .points
            .iter()
            .map(|&p| apply_rot(r, p) + shift)
            .collect(),
        faces: base.faces.clone(),
        on: base.on.clone(),
        surfaces: base.surfaces.clone(),
    }
}

#[test]
fn solid_box_matches_analytical_inertia_exactly() {
    let (ax, by, cz) = (120.0, 60.0, 40.0);
    let mesh = box_skin(ax, by, cz, Pose::default());
    let props = mesh.mass_props(STEEL_KG_M3).unwrap();

    let vol_expected = ax * by * cz;
    let area_expected = 2.0 * (ax * by + by * cz + cz * ax);
    let m = vol_expected * 1e-9 * STEEL_KG_M3;
    let (a, b, c) = (ax * 1e-3, by * 1e-3, cz * 1e-3);
    let expected = InertiaTensor {
        ixx: m * (b * b + c * c) / 12.0,
        iyy: m * (a * a + c * c) / 12.0,
        izz: m * (a * a + b * b) / 12.0,
        ixy: 0.0,
        ixz: 0.0,
        iyz: 0.0,
    };

    close_rel(props.volume, vol_expected, 1e-12, "box.volume");
    close_rel(props.area, area_expected, 1e-12, "box.area");
    close_rel(props.mass, m, 1e-12, "box.mass");
    close_abs(props.com[0], ax / 2.0, 1e-10, "box.com.x");
    close_abs(props.com[1], 0.0, 1e-10, "box.com.y");
    close_abs(props.com[2], 0.0, 1e-10, "box.com.z");
    close_tensor(&props.inertia_com, &expected, 1e-10, "box.inertia");
    assert!(props.inertia_com.is_physically_valid());

    let mut expected_p = [expected.ixx, expected.iyy, expected.izz];
    expected_p.sort_by(f64::total_cmp);
    for (i, (a, e)) in props.principal.iter().zip(expected_p).enumerate() {
        close_rel(*a, e, 1e-10, &format!("box.principal[{i}]"));
    }
}

#[test]
fn solid_cylinder_matches_analytical_inertia() {
    let (r_mm, h_mm) = (25.0, 100.0);
    let mesh = cylinder_skin(r_mm, h_mm, Pose::default());
    let props = mesh.mass_props(ALUMINUM_KG_M3).unwrap();

    let vol_expected = PI * r_mm * r_mm * h_mm;
    let m = vol_expected * 1e-9 * ALUMINUM_KG_M3;
    let (r, h) = (r_mm * 1e-3, h_mm * 1e-3);
    let i_axis = m * r * r / 2.0;
    let i_perp = m * (3.0 * r * r + h * h) / 12.0;
    let expected = InertiaTensor {
        ixx: i_axis,
        iyy: i_perp,
        izz: i_perp,
        ixy: 0.0,
        ixz: 0.0,
        iyz: 0.0,
    };

    close_rel(props.volume, vol_expected, 5e-4, "cyl.volume");
    close_abs(props.com[0], h_mm / 2.0, 1e-6, "cyl.com.x");
    close_abs(props.com[1], 0.0, 1e-6, "cyl.com.y");
    close_abs(props.com[2], 0.0, 1e-6, "cyl.com.z");
    close_tensor(&props.inertia_com, &expected, 2e-3, "cyl.inertia");
    assert!(props.inertia_com.is_physically_valid());
}

#[test]
fn hollow_annulus_matches_analytical_inertia() {
    let (ro_mm, ri_mm, h_mm) = (40.0, 22.0, 50.0);
    let mesh = annulus_skin(ro_mm, ri_mm, h_mm);
    let props = mesh.mass_props(STEEL_KG_M3).unwrap();

    let vol_expected = PI * (ro_mm * ro_mm - ri_mm * ri_mm) * h_mm;
    let m = vol_expected * 1e-9 * STEEL_KG_M3;
    let (ro, ri, h) = (ro_mm * 1e-3, ri_mm * 1e-3, h_mm * 1e-3);
    let i_axis = m * (ro * ro + ri * ri) / 2.0;
    let i_perp = m * (3.0 * (ro * ro + ri * ri) + h * h) / 12.0;
    let expected = InertiaTensor {
        ixx: i_axis,
        iyy: i_perp,
        izz: i_perp,
        ixy: 0.0,
        ixz: 0.0,
        iyz: 0.0,
    };

    close_rel(props.volume, vol_expected, 1e-3, "ring.volume");
    close_tensor(&props.inertia_com, &expected, 2e-3, "ring.inertia");
    assert!(props.inertia_com.is_physically_valid());
}

#[test]
fn steiner_parallel_axis_and_translation_invariance() {
    let shift = V3::new(1234.5, -987.2, 456.8);
    let cases = [
        ("box", box_skin(75.0, 42.0, 19.0, Pose::default())),
        ("cyl", cylinder_skin(18.0, 64.0, Pose::default())),
        ("l_bracket", l_bracket_skin(Pose::default())),
    ];
    let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    for (name, base) in cases {
        let moved = transform_skin(&base, identity, shift);
        let p0 = base.mass_props(STEEL_KG_M3).unwrap();
        let p1 = moved.mass_props(STEEL_KG_M3).unwrap();

        close_rel(p1.mass, p0.mass, 1e-10, &format!("{name}.mass"));
        close_abs(
            p1.com[0],
            p0.com[0] + shift.x,
            1e-9,
            &format!("{name}.com.x"),
        );
        close_abs(
            p1.com[1],
            p0.com[1] + shift.y,
            1e-9,
            &format!("{name}.com.y"),
        );
        close_abs(
            p1.com[2],
            p0.com[2] + shift.z,
            1e-9,
            &format!("{name}.com.z"),
        );
        close_tensor(
            &p1.inertia_com,
            &p0.inertia_com,
            1e-9,
            &format!("{name}.steiner_com"),
        );
        assert!(p1.inertia_com.is_physically_valid(), "{name} invalid");

        let offset_m = [p1.com[0] * 1e-3, p1.com[1] * 1e-3, p1.com[2] * 1e-3];
        let i_origin_via_steiner = p1.inertia_com.parallel_axis(p1.mass, offset_m);
        let i_back_to_com = i_origin_via_steiner
            .parallel_axis(-p1.mass, [-offset_m[0], -offset_m[1], -offset_m[2]]);
        close_tensor(
            &i_back_to_com,
            &p1.inertia_com,
            1e-9,
            &format!("{name}.steiner_roundtrip"),
        );
    }
}

#[test]
fn so3_rotational_equivariance_preserves_invariants() {
    let base = l_bracket_skin(Pose::default());
    let p0 = base.mass_props(STEEL_KG_M3).unwrap();
    let rotations = [
        rotation_matrix([1.0, 2.0, 3.0], 0.73),
        rotation_matrix([-2.0, 1.0, 0.5], 1.91),
        rotation_matrix([0.3, -1.7, 2.2], 2.47),
    ];

    for (idx, r) in rotations.iter().enumerate() {
        let rotated = transform_skin(&base, *r, V3::default());
        let p1 = rotated.mass_props(STEEL_KG_M3).unwrap();
        let expected = p0.inertia_com.rotated(*r);

        close_tensor(&p1.inertia_com, &expected, 1e-9, &format!("rot[{idx}]"));
        close_rel(
            p1.inertia_com.trace(),
            p0.inertia_com.trace(),
            1e-9,
            &format!("rot[{idx}].trace"),
        );
        for (i, (a, e)) in p1.principal.iter().zip(p0.principal).enumerate() {
            close_rel(*a, e, 1e-9, &format!("rot[{idx}].principal[{i}]"));
        }
        assert!(p1.inertia_com.is_physically_valid());
    }
}

#[test]
fn composite_assembly_additivity_and_triangle_inequality() {
    let full = box_skin(100.0, 60.0, 30.0, Pose::default())
        .mass_props(STEEL_KG_M3)
        .unwrap();
    let left = box_skin(40.0, 60.0, 30.0, Pose::default())
        .mass_props(STEEL_KG_M3)
        .unwrap();
    let right = box_skin(60.0, 60.0, 30.0, Pose::shift(V3::new(40.0, 0.0, 0.0)))
        .mass_props(STEEL_KG_M3)
        .unwrap();

    let combined = combine_mass_props(&[left, right]).unwrap();
    close_rel(combined.mass, full.mass, 1e-12, "combined.mass");
    close_rel(combined.volume, full.volume, 1e-12, "combined.volume");
    close_abs(combined.com[0], full.com[0], 1e-10, "combined.com.x");
    close_abs(combined.com[1], full.com[1], 1e-10, "combined.com.y");
    close_abs(combined.com[2], full.com[2], 1e-10, "combined.com.z");
    close_tensor(
        &combined.inertia_com,
        &full.inertia_com,
        1e-10,
        "combined.inertia",
    );
    assert!(combined.inertia_com.is_physically_valid());

    let [i1, i2, i3] = combined.principal;
    assert!(i1 + i2 >= i3 - 1e-12 * i3);

    let plate = Body {
        path: "drilled".to_owned(),
        leaves: vec![
            Leaf::new(
                "block",
                Shape::Extrude {
                    outline: Outline::polygon(&[
                        (-20.0, -20.0),
                        (20.0, -20.0),
                        (20.0, 20.0),
                        (-20.0, 20.0),
                    ]),
                    length: 30.0,
                },
                Pose::default(),
            ),
            Leaf::new(
                "bore",
                Shape::Turn {
                    outline: Outline::polygon(&[(0.0, 0.0), (40.0, 0.0), (40.0, 6.0), (0.0, 6.0)]),
                    sweep: TAU,
                },
                Pose::new(V3::new(15.0, 0.0, -20.0), V3::Z, V3::X),
            )
            .hole(),
        ],
    };
    let drilled = whole(&plate, FINE)
        .unwrap()
        .mass_props(STEEL_KG_M3)
        .unwrap();
    assert!(drilled.inertia_com.is_physically_valid());
    let [d1, d2, d3] = drilled.principal;
    assert!(d1 + d2 >= d3 - 1e-12 * d3);
}

#[test]
fn gravity_compensation_torque_cantilever_beam() {
    let length_mm = 500.0;
    let g = 9.806_65;
    let props = MassProps {
        volume: length_mm * 20.0 * 20.0,
        area: 0.0,
        mass: 2.5,
        com: [length_mm / 2.0, 0.0, 0.0],
        inertia_com: InertiaTensor::default(),
        principal: [0.0; 3],
    };
    let tau = gravity_torque(&props, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -g]);
    let expected = props.mass * g * (length_mm * 1e-3 / 2.0);
    close_rel(tau, expected, 1e-12, "cantilever.torque");
}

#[test]
fn rejects_invalid_meshes_and_tensors() {
    let empty = Skin::default();
    assert!(empty.mass_props(STEEL_KG_M3).is_none());

    let mut inverted = box_skin(20.0, 20.0, 20.0, Pose::default());
    for face in &mut inverted.faces {
        face.swap(1, 2);
    }
    assert!(inverted.mass_props(STEEL_KG_M3).is_none());

    let valid = box_skin(20.0, 20.0, 20.0, Pose::default());
    assert!(valid.mass_props(0.0).is_none());
    assert!(valid.mass_props(-100.0).is_none());
    assert!(valid.mass_props(f64::NAN).is_none());

    assert!(combine_mass_props(&[]).is_none());

    let bad_triangle = InertiaTensor {
        ixx: 1.0,
        iyy: 1.0,
        izz: 3.0,
        ixy: 0.0,
        ixz: 0.0,
        iyz: 0.0,
    };
    assert!(!bad_triangle.is_physically_valid());

    let indefinite = InertiaTensor {
        ixx: 1.0,
        iyy: 1.0,
        izz: 1.0,
        ixy: 2.0,
        ixz: 0.0,
        iyz: 0.0,
    };
    assert!(!indefinite.is_physically_valid());
}
