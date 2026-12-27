use super::round_dim;

fn eval_src(src: &str) -> Result<crate::model::Design, Vec<arc_syntax::Report>> {
    let lib = crate::Library::load("test", &|_| Some(src.to_owned()))?;
    crate::design(&lib, None).map(|(d, _)| d)
}

#[test]
fn round_dim_matches_linear_scan_across_range() {
    let linear =
        |wide: f64| (-600..=600).find(|whole: &i16| (f64::from(*whole) - wide).abs() < 1e-9);
    for whole in -605_i16..=605 {
        for delta in [-1e-8, -5e-10, -0.0, 0.0, 5e-10, 1e-8, 0.25, 0.5] {
            let wide = f64::from(whole) + delta;
            assert_eq!(round_dim(wide), linear(wide), "wide={wide}");
        }
    }
    assert_eq!(round_dim(f64::NAN), None);
    assert_eq!(round_dim(f64::INFINITY), None);
    assert_eq!(round_dim(f64::NEG_INFINITY), None);
}

#[test]
fn pi_rad_equals_180_deg_and_sin_1_rad() {
    let design = eval_src(
        "arc 0.1.0\n\npart angles {\n  half = pi * 1 rad\n  s = sin(1 rad)\n  check half == 180 deg\n  check s > 0.841 and s < 0.842\n}\n",
    )
    .expect("solve");
    assert!(design.checks.iter().all(|c| c.pass), "{:?}", design.checks);
}

#[test]
fn torque_and_energy_are_incompatible_but_physics_holds() {
    let bad_add = eval_src("arc 0.1.0\npart p {\n  x = 10 Nm + 5 J\n}\n");
    assert!(bad_add.is_err(), "10 Nm + 5 J must fail");
    let bad_eq = eval_src("arc 0.1.0\npart p {\n  check 10 Nm == 10 J\n}\n");
    assert!(bad_eq.is_err(), "10 Nm == 10 J must fail");
    let ok = eval_src(
        "arc 0.1.0\npart p {\n  t = 10 Nm + 500 Nmm\n  e = 10 J + 2 kJ\n  w = 5 W * 2 s\n  trq_work = 10 Nm * 1 rad\n  check t == 10.5 Nm\n  check e == 2010 J\n  check w == 10 J\n  check trq_work == 10 J\n  check 10 J / 1 rad == 10 Nm\n  check 10 J / 2 s == 5 W\n  check 10 J / 5 W == 2 s\n}\n",
    )
    .expect("solve");
    assert!(ok.checks.iter().all(|c| c.pass), "{:?}", ok.checks);
    let trq_work = ok
        .root
        .facts
        .iter()
        .find(|f| f.name == "trq_work")
        .expect("trq_work");
    assert_eq!(trq_work.value.to_string(), "10 J");
}

#[test]
fn radian_normalization_in_arc_length_and_velocity() {
    let ok = eval_src(
        "arc 0.1.0\npart p {\n  arc = 10 mm * 1 rad\n  arc30 = 10 mm * 30 deg\n  v = 100 mm * 10 rad / 1 s\n  check arc == 10 mm\n  check abs(arc30 - 5.235987756 mm) < 1e-6 mm\n  check arc / 10 mm == 1 rad\n  check v == 1 mps\n}\n",
    )
    .expect("solve");
    assert!(ok.checks.iter().all(|c| c.pass), "{:?}", ok.checks);
    let arc = ok.root.facts.iter().find(|f| f.name == "arc").expect("arc");
    assert_eq!(arc.value.to_string(), "10 mm");
}

#[test]
fn affine_temperature_rules() {
    let bad_add = eval_src("arc 0.1.0\npart p {\n  x = 20 degC + 20 degC\n}\n");
    assert!(bad_add.is_err(), "20 degC + 20 degC must fail");
    let bad_chain = eval_src("arc 0.1.0\npart p {\n  t = 20 degC + 10 dC\n  x = t + 20 degC\n}\n");
    assert!(bad_chain.is_err(), "(20 degC + 10 dC) + 20 degC must fail");
    let bad_scale = eval_src("arc 0.1.0\npart p {\n  x = 20 degC * 2\n}\n");
    assert!(bad_scale.is_err(), "20 degC * 2 must fail");
    let ok = eval_src(
        "arc 0.1.0\npart p {\n  dt = 80 degC - 20 degC\n  t2 = 20 degC + 10 dC\n  check dt == 60 K\n  check t2 == 30 degC\n  check t2 == 303.15 K\n  check 20 degC == 68 degF\n  check -40 degC == -40 degF\n  check 0 degC == 273.15 K\n  check 10 dC == 18 dF\n}\n",
    )
    .expect("solve");
    assert!(ok.checks.iter().all(|c| c.pass), "{:?}", ok.checks);
    let dt = ok.root.facts.iter().find(|f| f.name == "dt").expect("dt");
    assert_eq!(dt.value.to_string(), "60 K");
}

#[test]
fn polymorphic_zero_unifies_across_let_ops_and_refinements() {
    let ok = eval_src(
        "arc 0.1.0\ntype PositiveLen = length where self > 0\ntype NonNegLen = length where self >= 0\npart child {\n  in a: PositiveLen\n  in b: NonNegLen\n}\npart p {\n  z = 0\n  z2 = z + 0\n  c = child { a = 5 mm, b = 0 }\n  check z + 5 mm == 5 mm\n  check z2 + 5 mm == 5 mm\n  check z - 5 mm == -5 mm\n  check 5 mm - z == 5 mm\n  check 0 == 0 mm\n  check z == 0 mm\n  check 0 < 5 mm\n  check (5 mm + 0 where _unused = 0) == 5 mm\n  check (z_local + 5 mm where z_local = 0) == 5 mm\n}\n",
    )
    .expect("solve");
    assert!(ok.checks.iter().all(|c| c.pass), "{:?}", ok.checks);

    let bad = eval_src(
        "arc 0.1.0\ntype PositiveLen = length where self > 0\npart child {\n  in a: PositiveLen\n}\npart p {\n  c = child { a = 0 mm }\n}\n",
    );
    assert!(bad.is_err(), "0 mm must fail PositiveLen");
}

#[test]
fn a_name_never_carries_a_raw_float() {
    let ok = eval_src(
        "arc 0.1.0\npart p {\n  thick = 1.437944 mm\n  name = \"Shim \" + 128 mm / 1 mm + \" x \" + thick / 1 mm + \" x \" + thick\n}\n",
    )
    .expect("solve");
    let name = ok
        .root
        .facts
        .iter()
        .find(|f| f.name == "name")
        .expect("name");
    assert_eq!(name.value.to_string(), "\"Shim 128 x 1.438 x 1.438 mm\"");
}

#[test]
fn a_rate_times_an_angle_prints_a_unit_not_a_kind_name() {
    let per_second = super::Quantity {
        dims: [0, 0, -6, 0, 0],
        ..super::Quantity::plain(152.891)
    };
    let (number, unit) = per_second.shown();
    assert_eq!(number, "152.891");
    assert_eq!(unit, "Hz");
    assert_eq!(per_second.to_string(), "152.891 Hz");
}
