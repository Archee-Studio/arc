use arc_syntax::{Source, expression};

use crate::{Library, Parsed, Value, design, evaluate};

fn eval(text: &str) -> Value {
    let source = Source::new("t.arcl", text);
    let (expr, reports) = expression(&source);
    assert!(reports.is_empty(), "{reports:?}");
    let expr = expr.expect("expr");
    evaluate(&expr, &source, &|_| None).expect("eval")
}

fn eval_err(text: &str) -> String {
    let source = Source::new("t.arcl", text);
    let (expr, reports) = expression(&source);
    if let Some(rep) = reports.first() {
        return rep.message.clone();
    }
    let expr = expr.expect("expr");
    evaluate(&expr, &source, &|_| None)
        .expect_err("expected error")
        .message
}

fn build(text: &str) -> Result<crate::Design, Vec<arc_syntax::Report>> {
    let (lib, reports) = Library::open("main.arcl", &|path| {
        (path == "main.arcl").then(|| Parsed::new(path, text))
    });
    if !reports.is_empty() {
        return Err(reports);
    }
    design(&lib, None).map(|(d, _)| d)
}

#[test]
fn s21_s22_s23_s24_eval_values() {
    assert!((eval("4 × 5 mm").number().unwrap().base - 20.0).abs() < 1e-9);
    assert!((eval("20 mm ÷ 4").number().unwrap().base - 5.0).abs() < 1e-9);
    assert_eq!(
        eval("10 mm ≥ 10 mm and 5 mm ≤ 6 mm and 3 ≠ 4"),
        Value::Flag(true)
    );
    assert!((eval("12 µm").number().unwrap().base - 0.012).abs() < 1e-12);
    assert!((eval("12 μm").number().unwrap().base - 0.012).abs() < 1e-12);
    let expected_rad = (16.0 + 12.0 / 60.0 + 30.0 / 3600.0) * std::f64::consts::PI / 180.0;
    assert!((eval("16°12'30\"").number().unwrap().base - expected_rad).abs() < 1e-12);
    assert!((eval("Ø120 mm").number().unwrap().base - 120.0).abs() < 1e-9);
    assert!((eval("50 W/(m*K)").number().unwrap().base - 50e3).abs() < 1e-6);
}

#[test]
fn s25_fits_and_threads_eval_and_reject_invalid() {
    let f = eval("40 mm @ H7/k6");
    let q = f.number().unwrap();
    assert!((q.base - 40.0).abs() < 1e-9);
    assert_eq!(q.fit.as_deref(), Some("H7/k6"));

    let j = eval("80 mm @ j6");
    assert_eq!(j.number().unwrap().fit.as_deref(), Some("j6"));

    assert!(eval_err("40 mm @ Z99").contains("ISO 286"));
    assert!(eval_err("40 deg @ H7").contains("length"));

    let t = eval("M12x1.75");
    assert_eq!(t.field("name"), Some(&Value::Text("M12x1.75".to_owned())));
    assert!((t.field("major").unwrap().number().unwrap().base - 12.0).abs() < 1e-9);
    assert!((t.field("pitch").unwrap().number().unwrap().base - 1.75).abs() < 1e-9);
    assert_eq!(t.field("coarse"), Some(&Value::Flag(true)));

    let t2 = eval("thread(M10)");
    assert!((t2.field("pitch").unwrap().number().unwrap().base - 1.5).abs() < 1e-9);
    assert!((t2.field("tap_drill").unwrap().number().unwrap().base - 8.5).abs() < 1e-9);

    assert!(eval_err("thread(\"M0\")").contains("invalid ISO metric thread"));
    assert!(eval_err("thread(\"M12x20\")").contains("invalid ISO metric thread"));
    assert!(eval_err("thread(\"M999\")").contains("invalid ISO metric thread"));
}

#[test]
fn s29_where_clause_sequential_and_scoped() {
    let val = eval("32 * M / (pi * d^3) where M = hypot(3 Nm, 4 Nm), d = 20 mm");
    let expected = 32.0 * 5e6 / (std::f64::consts::PI * 8000.0);
    assert!((val.number().unwrap().base - expected).abs() < 1e-6);

    let seq = eval("b + 1 mm where a = 10 mm, b = a * 2");
    assert!((seq.number().unwrap().base - 21.0).abs() < 1e-9);
}

#[test]
fn s27_named_check_and_s30_when_guard() {
    let src_on = "\
arc 0.1.0
part shaft {
  in has_key = true
  body = cylinder { d = 30 mm, length = 100 mm }
  when has_key {
    slot = block { length = 40 mm, width = 8 mm, height = 7 mm }
    join slot on body
  }
  check bending_sf: body.d >= 20 mm, \"shaft ok\"
  check body.length > 0 mm, \"anon ok\"
}
";
    let d_on = build(src_on).expect("build on");
    assert!(d_on.root.nodes.iter().any(|n| n.name == "slot"));
    assert_eq!(d_on.checks.len(), 2);
    assert_eq!(d_on.checks[0].label.as_deref(), Some("bending_sf"));
    assert_eq!(d_on.checks[1].label, None);

    let src_off = src_on.replace("in has_key = true", "in has_key = false");
    let d_off = build(&src_off).expect("build off");
    assert!(!d_off.root.nodes.iter().any(|n| n.name == "slot"));

    let bad_when = "\
arc 0.1.0
part bad {
  when 12 mm { x = 1 mm }
}
";
    let errs = build(bad_when).expect_err("non-flag when must fail");
    assert!(errs.iter().any(|r| r.message.contains("true or false")));
}

#[test]
fn blood_style_unit_refinements_pass_and_fail_closed() {
    let ok_src = "\
arc 0.1.0
type PositiveLen = length where self > 0 mm
type IsoModule = length where self in [1, 2, 3, 4, 5, 6] mm
type CastWall = length where self >= 8 mm

part bracket {
  in wall: CastWall
  in module: IsoModule = 3 mm
  in span: PositiveLen = 50 mm
  body = block { length = span, width = wall, height = 20 mm }
}

part main {
  b = bracket { wall = 10 mm }
}
";
    assert!(build(ok_src).is_ok());

    let bad_wall = ok_src.replace("wall = 10 mm", "wall = 4 mm");
    let errs = build(&bad_wall).expect_err("wall < 8 mm must fail");
    assert!(
        errs.iter().any(|r| r.message.contains("bracket")
            && r.message.contains("wall")
            && r.message.contains("CastWall")
            && r.message.contains("self >= 8 mm")),
        "{errs:?}"
    );

    let bad_mod = ok_src.replace("in module: IsoModule = 3 mm", "in module: IsoModule = 7 mm");
    let errs = build(&bad_mod).expect_err("module not in ISO set must fail");
    assert!(
        errs.iter().any(|r| r.message.contains("IsoModule")),
        "{errs:?}"
    );

    let bad_unit = ok_src.replace("wall = 10 mm", "wall = 10 deg");
    assert!(build(&bad_unit).is_err());

    let cycle_src = "\
arc 0.1.0
type A = B where self > 0 mm
type B = A where self > 0 mm
part main {
  in x: A = 1 mm
}
";
    let errs = build(cycle_src).expect_err("cyclic type must fail");
    assert!(
        errs.iter().any(|r| r.message.contains("itself")),
        "{errs:?}"
    );
}

#[test]
fn gap_1_polymorphic_zero_and_strict_nonzero() {
    assert!((eval("0 + 5 mm").number().unwrap().base - 5.0).abs() < 1e-9);
    assert!((eval("5 mm - 0").number().unwrap().base - 5.0).abs() < 1e-9);
    assert!((eval("0 - 5 mm").number().unwrap().base + 5.0).abs() < 1e-9);
    assert_eq!(eval("5 mm > 0"), Value::Flag(true));
    assert_eq!(eval("0 < 5 deg"), Value::Flag(true));
    assert_eq!(eval("0 == 0 mm"), Value::Flag(true));
    assert!((eval("max(5 mm, 0)").number().unwrap().base - 5.0).abs() < 1e-9);

    assert!(eval_err("10 + 5 mm").contains("cannot be added"));
    assert!(eval_err("10 > 5 mm").contains("cannot be compared"));
    assert!(eval_err("0 mm + 5 deg").contains("cannot be added"));
    assert!(eval_err("(5 - 5) + 5 mm").contains("cannot be added"));
}

#[test]
fn gap_2_declarative_cut_modifier() {
    let src = "\
arc 0.1.0
part plate {
  body = cylinder { d = 40 mm, length = 10 mm }
  cut bore = cylinder { d = 14 mm, length = 10 mm }
  join bore on body { centred = true }
}
";
    let d = build(src).expect("build cut");
    let bore = d
        .root
        .nodes
        .iter()
        .find(|n| n.name == "bore")
        .expect("bore node");
    assert!(bore.cut, "cut modifier must inject cut = true");
}

#[test]
fn gap_3_builtin_2d_profiles_produce_valid_outlines() {
    let h = eval("hex(20 mm)");
    let Value::List(hex_pts) = &h else {
        panic!("expected list")
    };
    assert_eq!(hex_pts.len(), 6);
    assert!(crate::line(hex_pts, crate::Path::Closed).is_ok());

    let r = eval("rect(40 mm, 20 mm)");
    let Value::List(rect_pts) = &r else {
        panic!("expected list")
    };
    assert_eq!(rect_pts.len(), 4);
    assert!(crate::line(rect_pts, crate::Path::Closed).is_ok());

    let rr = eval("rect(40 mm, 20 mm, 3 mm)");
    let Value::List(rr_pts) = &rr else {
        panic!("expected list")
    };
    assert_eq!(rr_pts.len(), 4);
    assert!(crate::line(rr_pts, crate::Path::Closed).is_ok());

    let st = eval("stadium(60 mm, 20 mm)");
    let Value::List(st_pts) = &st else {
        panic!("expected list")
    };
    assert_eq!(st_pts.len(), 2);
    assert!(crate::line(st_pts, crate::Path::Closed).is_ok());

    assert!(eval_err("hex(0 mm)").contains("greater than 0"));
    assert!(eval_err("rect(40 mm, 20 mm, 15 mm)").contains("corner radius"));
    assert!(eval_err("stadium(10 mm, 20 mm)").contains("at least its width"));
}

#[test]
fn atan2_covers_four_quarters_and_refuses_the_origin() {
    for (text, degrees) in [
        ("atan2(1 mm, 1 mm)", 45.0),
        ("atan2(1 mm, -1 mm)", 135.0),
        ("atan2(-3 N, 0 N)", -90.0),
        ("atan2(0 mm, -2 mm)", 180.0),
    ] {
        let angle = eval(text).number().expect(text).base.to_degrees();
        assert!((angle - degrees).abs() < 1e-9, "{text} gave {angle}");
    }
    assert!(eval_err("atan2(1 mm, 2 N)").contains("different kinds of units"));
    assert!(eval_err("atan2(0 mm, 0 mm)").contains("no angle"));
}

#[test]
fn acceleration_is_a_kind_and_speed_points_to_velocity() {
    let text = "arc 0.1.0\n\npart load {\n  in m: mass\n  in a: acceleration\n  pull = m * a\n}\n\npart use {\n  l = load { m = 2 kg, a = 5 m/s^2 }\n}\n";
    assert!(build(text).is_ok());
    let wrong =
        build(&text.replace("a = 5 m/s^2", "a = 5 m/s")).expect_err("a speed is no acceleration");
    assert!(format!("{wrong:?}").contains("acceleration"), "{wrong:?}");
    let speed = build(&text.replace("a: acceleration", "a: speed")).expect_err("speed is no kind");
    assert!(format!("{speed:?}").contains("velocity"), "{speed:?}");
}
