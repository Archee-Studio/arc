use crate::design;
use crate::library::Library;
use crate::value::Value;

fn run_part(body: &str) -> crate::model::Design {
    let src = format!("arc 0.1.0\npart p {{\n{body}\n}}\n");
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.clone()))
        .unwrap_or_else(|reports| panic!("parse failed: {reports:?}"));
    let (d, _) =
        design(&lib, Some("p")).unwrap_or_else(|reports| panic!("design failed: {reports:?}"));
    d
}

fn try_part(body: &str) -> Result<crate::model::Design, Vec<arc_syntax::Report>> {
    let src = format!("arc 0.1.0\npart p {{\n{body}\n}}\n");
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.clone()))?;
    design(&lib, Some("p")).map(|(d, _)| d)
}

fn fact<'a>(d: &'a crate::model::Design, name: &str) -> &'a Value {
    &d.root
        .facts
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("missing fact `{name}`"))
        .value
}

#[test]
fn eval_all_basic_sugars() {
    let d = run_part(
        "  let r_in = 10 mm, r_body = 20 mm, g = 2 mm\n\
         total = r_in + r_body + g\n\
         row = { d = 30 mm, outside = 60 mm, width = 16 mm }\n\
         let { d, outside: big, width } = row\n\
         { d: bore } = row\n\
         sum_d = d + big + width + bore\n\
         p3 = [10 mm, 20 mm, 30 mm]\n\
         let [x, y, _] = p3\n\
         xy = x + y\n\
         base = { a = 10 mm, b = 20 mm }\n\
         ext = { ..base, b = 25 mm, c = 5 mm }\n\
         ext_sum = ext.a + ext.b + ext.c\n\
         eff = 97%\n\
         sc = 1:2\n\
         sc_up = 2:1\n\
         life = 10_000 h\n\
         mod_e = 210_000 MPa\n\
         big_n = 10_000_000\n\
         dec = 1_234.56_7\n\
         inch = 10 in\n\
         inch_as = 25.4 mm as in\n\
         helix = 15 deg\n\
         helix_num = helix as deg\n\
         pts = [0, 20, 60, 100] mm\n\
         pts_last = at(pts, 3)\n\
         nested = [[0, 0], [40, 80]] mm\n\
         nested_y = at(at(nested, 1), 1)\n\
         xs = [5 mm, 12 mm, 20 mm, 8 mm]\n\
         big_xs = [v for v in xs if v > 10 mm]\n\
         ring = [k * 10 mm for k in 0..4]\n\
         piped = -5 mm |> abs\n\
         chained = 15.6 |> round(1)\n\
         label = \"Gear m={2 mm} z={40} beta={helix as deg} deg\"\n\
         esc = \"{{lit}}\"\n\
         check 8 deg <= helix <= 20 deg\n\
         check d in 20..=100 mm\n\
         check 2 in [1, 2, 3]\n\
         check 100.5 mm ~= 100 mm within 1%\n\
         check 100.4 mm ~= 100 mm within 0.5 mm\n\
         check 10 in == 254 mm\n",
    );
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "total").number().unwrap().base - 32.0).abs() < 1e-9);
    assert!((fact(&d, "sum_d").number().unwrap().base - 136.0).abs() < 1e-9);
    assert!((fact(&d, "xy").number().unwrap().base - 30.0).abs() < 1e-9);
    assert!((fact(&d, "ext_sum").number().unwrap().base - 40.0).abs() < 1e-9);
    assert!((fact(&d, "eff").number().unwrap().base - 0.97).abs() < 1e-9);
    assert!((fact(&d, "sc").number().unwrap().base - 0.5).abs() < 1e-9);
    assert!((fact(&d, "sc_up").number().unwrap().base - 2.0).abs() < 1e-9);
    assert!((fact(&d, "life").number().unwrap().base - 36_000_000.0).abs() < 1e-3);
    assert!((fact(&d, "big_n").number().unwrap().base - 10_000_000.0).abs() < 1e-6);
    assert!((fact(&d, "dec").number().unwrap().base - 1234.567).abs() < 1e-9);
    assert!((fact(&d, "inch").number().unwrap().base - 254.0).abs() < 1e-9);
    assert!((fact(&d, "inch_as").number().unwrap().base - 1.0).abs() < 1e-9);
    assert!((fact(&d, "helix_num").number().unwrap().base - 15.0).abs() < 1e-9);
    assert!((fact(&d, "pts_last").number().unwrap().base - 100.0).abs() < 1e-9);
    assert!((fact(&d, "nested_y").number().unwrap().base - 80.0).abs() < 1e-9);
    assert_eq!(
        fact(&d, "label").text(),
        Some("Gear m=2 mm z=40 beta=15 deg")
    );
    assert_eq!(fact(&d, "esc").text(), Some("{lit}"));
    let Value::List(big_xs) = fact(&d, "big_xs") else {
        panic!("expected list");
    };
    assert_eq!(big_xs.len(), 2);
    let Value::List(ring) = fact(&d, "ring") else {
        panic!("expected list");
    };
    assert_eq!(ring.len(), 4);
    assert!((fact(&d, "piped").number().unwrap().base - 5.0).abs() < 1e-9);
    assert!((fact(&d, "chained").number().unwrap().base - 16.0).abs() < 1e-9);
}

#[test]
fn eval_tolerances_and_fit_limits() {
    let d = run_part(
        "  sym = 196 mm +- 0.1 mm\n\
         asym = 120 mm +0.03/-0 mm\n",
    );
    let sym = fact(&d, "sym").number().unwrap();
    let lim = sym.fit_limits().unwrap();
    assert!((lim.lower_mm + 0.1).abs() < 1e-9);
    assert!((lim.upper_mm - 0.1).abs() < 1e-9);
    let asym = fact(&d, "asym").number().unwrap();
    let lim = asym.fit_limits().unwrap();
    assert!((lim.lower_mm).abs() < 1e-9);
    assert!((lim.upper_mm - 0.03).abs() < 1e-9);
}

#[test]
fn eval_match_coalesce_with_and_spread_part() {
    let src = "\
arc 0.1.0
part wheel {
  in module: length
  in teeth: number
  in width: length
  in bore: length
  in helix: angle = 0 deg
  pitch = module * teeth
}
part asm {
  module = 2 mm
  teeth = 40
  width = 20 mm
  bore = 15 mm
  base = wheel { module, teeth, width, bore }
  mod_w = wheel { ..base, teeth = 92, helix = -10 deg }
  speed = 5 mps
  grade = match speed {
    ..3 mps => 9
    3..=10 mps => 8
    _ => 7
  }
  or_pat = match 2 {
    1 | 2 => 42
    _ => 0
  }
  let missing = none
  c1 = missing ?? 12 mm
  c2 = width ?? 12 mm
  row = { d = 40 mm, outside = 80 mm, w = 18 mm }
  c3 = row.corner ?? 0.06 * row.d
  with row {
    let low = d / 2
    let high = outside / 2
    b = w
  }
  span = low + high + b
}
";
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.to_owned()))
        .unwrap_or_else(|reports| panic!("parse failed: {reports:?}"));
    let (d, _) =
        design(&lib, Some("asm")).unwrap_or_else(|reports| panic!("design failed: {reports:?}"));
    assert!((fact(&d, "grade").number().unwrap().base - 8.0).abs() < 1e-9);
    assert!((fact(&d, "or_pat").number().unwrap().base - 42.0).abs() < 1e-9);
    assert!((fact(&d, "c1").number().unwrap().base - 12.0).abs() < 1e-9);
    assert!((fact(&d, "c2").number().unwrap().base - 20.0).abs() < 1e-9);
    assert!((fact(&d, "c3").number().unwrap().base - 2.4).abs() < 1e-9);
    assert!((fact(&d, "span").number().unwrap().base - 78.0).abs() < 1e-9);
    let mod_w = d.root.find("mod_w").unwrap();
    let pitch = mod_w
        .facts
        .iter()
        .find(|f| f.name == "pitch")
        .unwrap()
        .value
        .number()
        .unwrap();
    assert!((pitch.base - 184.0).abs() < 1e-9);
}

#[test]
fn eval_typed_hole_unique_none_and_ambiguous() {
    let d = run_part(
        "  size = ? in [20 mm, 25 mm, 30 mm]\n\
         check size > 22 mm\n\
         check size < 28 mm\n",
    );
    assert!(d.checks.iter().all(|c| c.pass));
    assert!((fact(&d, "size").number().unwrap().base - 25.0).abs() < 1e-9);

    let reports = try_part(
        "  size = ? in [10 mm, 12 mm]\n\
         check size > 50 mm\n",
    )
    .unwrap_err();
    assert!(
        reports.iter().any(|r| r.message.contains("no candidate")),
        "{reports:?}"
    );

    let reports = try_part(
        "  size = ? in [20 mm, 25 mm, 30 mm]\n\
         check size > 20 mm\n",
    )
    .unwrap_err();
    assert!(
        reports.iter().any(|r| r.message.contains("ambiguous")),
        "{reports:?}"
    );
}

#[test]
fn eval_fail_closed_unit_and_bounds_errors() {
    for (label, body) in [
        ("convert mismatch", "x = 10 mm as deg"),
        ("tol mismatch", "x = 10 mm +- 0.5 deg"),
        ("approx value mismatch", "check 10 mm ~= 10 deg within 1%"),
        ("approx tol mismatch", "check 10 mm ~= 10 mm within 0.5 deg"),
        ("in range mismatch", "check 10 mm in 0..=5 deg"),
        ("comp cap exceeded", "xs = [k for k in 0..20_000]"),
        ("non-exhaustive match", "x = match 5 { 1 => 10 }"),
        ("bare none error", "let n = none\nx = n + 1"),
    ] {
        let res = try_part(body);
        assert!(res.is_err(), "{label} should fail closed");
    }
}

#[test]
fn parse_tol_fit_round_trips_units_and_same_sign_bounds() {
    let m_fit = super::sugar::format_tol_fit(-200.0, 300.0, Some("m"));
    assert_eq!(m_fit, "+0.3/-0.2 m");
    let (lo, hi) = super::parse_tol_fit(&m_fit).unwrap();
    assert!((lo + 200.0).abs() < 1e-9, "lo={lo}");
    assert!((hi - 300.0).abs() < 1e-9, "hi={hi}");

    let pos_fit = super::sugar::format_tol_fit(0.1, 0.2, Some("mm"));
    assert_eq!(pos_fit, "+0.2/+0.1 mm");
    let (lo, hi) = super::parse_tol_fit(&pos_fit).unwrap();
    assert!((lo - 0.1).abs() < 1e-9, "lo={lo}");
    assert!((hi - 0.2).abs() < 1e-9, "hi={hi}");

    let neg_fit = super::sugar::format_tol_fit(-0.2, -0.1, Some("mm"));
    assert_eq!(neg_fit, "-0.1/-0.2 mm");
    let (lo, hi) = super::parse_tol_fit(&neg_fit).unwrap();
    assert!((lo + 0.2).abs() < 1e-9, "lo={lo}");
    assert!((hi + 0.1).abs() < 1e-9, "hi={hi}");

    assert!(super::parse_tol_fit("1/2").is_none());
}

#[test]
fn involute_rejects_nan_and_negative_root_radius() {
    let nan_mod = crate::value::Quantity::length(f64::NAN);
    let zero_lean = crate::tooth::Lean {
        shift: 0.0,
        helix: 0.0,
        cone: 0.0,
    };
    assert!(crate::tooth::involute(&nan_mod, 20.0, zero_lean).is_err());

    let ok_mod = crate::value::Quantity::length(2.0);
    let nan_shift = crate::tooth::Lean {
        shift: f64::NAN,
        ..zero_lean
    };
    assert!(crate::tooth::involute(&ok_mod, 20.0, nan_shift).is_err());

    let bad_root = crate::tooth::Lean {
        shift: -5.0,
        ..zero_lean
    };
    assert!(crate::tooth::involute(&ok_mod, 6.0, bad_root).is_err());
}

#[test]
fn slope_handles_zero_divisor_without_inf_or_nan() {
    let src = "\
arc 0.1.0
part main {
  in x = 10 mm
  y = x / (1 - 1)
  check y > 0 mm
}
";
    let lib =
        crate::Library::load("main.arcl", &|n| (n == "main.arcl").then(|| src.to_owned())).unwrap();
    let res = crate::design(&lib, Some("main"));
    assert!(res.is_err());
}
