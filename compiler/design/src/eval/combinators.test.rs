use crate::design;
use crate::library::Library;
use crate::value::Value;

fn run_src(src: &str, part: &str) -> crate::model::Design {
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.to_owned()))
        .unwrap_or_else(|reports| panic!("parse failed: {reports:?}"));
    let (d, _) =
        design(&lib, Some(part)).unwrap_or_else(|reports| panic!("design failed: {reports:?}"));
    d
}

fn try_src(src: &str, part: &str) -> Result<crate::model::Design, Vec<arc_syntax::Report>> {
    let lib = Library::load("t.arcl", &|p| (p == "t.arcl").then(|| src.to_owned()))?;
    design(&lib, Some(part)).map(|(d, _)| d)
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
fn enum_access_match_and_exhaustiveness() {
    let src = "\
arc 0.1.0
enum Side { Front, Back, Left, Right }
part p {
  in side: Side = Side.Front
  label = match side {
    Side.Front => 1
    Side.Back => 2
    Side.Left => 3
    Side.Right => 4
  }
}
";
    let d = run_src(src, "p");
    assert!((fact(&d, "label").number().unwrap().base - 1.0).abs() < 1e-9);
    assert_eq!(fact(&d, "side").text(), Some("Side.Front"));

    let missing_arm = "\
arc 0.1.0
enum Side { Front, Back, Left, Right }
part p {
  side = Side.Front
  label = match side {
    Side.Front => 1
    Side.Back => 2
  }
}
";
    let err = try_src(missing_arm, "p").unwrap_err();
    assert!(
        err.iter()
            .any(|r| r.message.contains("non-exhaustive match on enum `Side`")),
        "{err:?}"
    );

    let bad_variant = "\
arc 0.1.0
enum Side { Front, Back }
part p {
  side = Side.Top
}
";
    let err = try_src(bad_variant, "p").unwrap_err();
    assert!(
        err.iter().any(|r| r.message.contains("no variant `Top`")),
        "{err:?}"
    );

    let bad_input = "\
arc 0.1.0
enum Side { Front, Back }
part child {
  in side: Side
}
part p {
  c = child { side = \"Wrong\" }
}
";
    assert!(try_src(bad_input, "p").is_err());
}

#[test]
fn spec_implements_and_structural_input() {
    let ok = "\
arc 0.1.0
spec Reducer {
  aw: length
  ratio: number
}
part box_red implements Reducer {
  aw = 120 mm
  ratio = 4
}
part consumer {
  in spec_cfg: Reducer
  total = spec_cfg.aw * spec_cfg.ratio
}
part top {
  r = box_red { }
  c = consumer { spec_cfg = r }
  c2 = consumer { spec_cfg = { aw = 80 mm, ratio = 5 } }
}
";
    let d = run_src(ok, "top");
    let c = d.root.find("c").unwrap();
    let total = c
        .facts
        .iter()
        .find(|f| f.name == "total")
        .unwrap()
        .value
        .number()
        .unwrap();
    assert!((total.base - 480.0).abs() < 1e-9);

    let missing_field = "\
arc 0.1.0
spec Reducer { aw: length, ratio: number }
part bad implements Reducer {
  aw = 100 mm
}
";
    let err = try_src(missing_field, "bad").unwrap_err();
    assert!(
        err.iter().any(|r| r.message.contains("missing `ratio`")),
        "{err:?}"
    );

    let wrong_unit = "\
arc 0.1.0
spec Reducer { aw: length, ratio: number }
part bad implements Reducer {
  aw = 45 deg
  ratio = 4
}
";
    let err = try_src(wrong_unit, "bad").unwrap_err();
    assert!(
        err.iter()
            .any(|r| r.message.contains("fails spec `Reducer`")),
        "{err:?}"
    );
}

#[test]
fn profile_mirror_and_translate_helpers() {
    let src = "\
arc 0.1.0
part p {
  half = [[0 mm, 0 mm], [10 mm, 0 mm], [10 mm, 5 mm, 2 mm], [0 mm, 5 mm]]
  sym_x = mirror_x(half)
  half_y = [[0 mm, 0 mm], [10 mm, 5 mm, 1 mm], [10 mm, 0 mm]]
  sym_y = mirror_y(half_y)
  shifted = translate_xy([[10 mm, 20 mm, 3 mm]], 5 mm, -4 mm)
  offset = offset_xy([[10 mm, 20 mm]], 5 mm, 5 mm)
  n_x = len(sym_x)
  n_y = len(sym_y)
}
";
    let d = run_src(src, "p");
    assert!((fact(&d, "n_x").number().unwrap().base - 6.0).abs() < 1e-9);
    assert!((fact(&d, "n_y").number().unwrap().base - 4.0).abs() < 1e-9);
    let Value::List(sym_x) = fact(&d, "sym_x") else {
        panic!("expected list");
    };
    let Value::List(mirrored_corner) = &sym_x[4] else {
        panic!("expected point");
    };
    assert_eq!(mirrored_corner.len(), 3);
    assert!((mirrored_corner[0].number().unwrap().base + 10.0).abs() < 1e-9);
    assert!((mirrored_corner[2].number().unwrap().base - 2.0).abs() < 1e-9);

    let Value::List(shifted) = fact(&d, "shifted") else {
        panic!("expected list");
    };
    let Value::List(pt) = &shifted[0] else {
        panic!("expected point");
    };
    assert!((pt[0].number().unwrap().base - 15.0).abs() < 1e-9);
    assert!((pt[1].number().unwrap().base - 16.0).abs() < 1e-9);
    assert!((pt[2].number().unwrap().base - 3.0).abs() < 1e-9);

    let bad_unit = "\
arc 0.1.0
part p {
  s = translate_xy([[10 mm, 20 mm]], 5 deg, 0 mm)
}
";
    assert!(try_src(bad_unit, "p").is_err());
}

#[test]
fn list_combinators_unit_safe() {
    let src = "\
arc 0.1.0
part p {
  xs = [10, 20, 30] mm
  total = sum(xs)
  empty_sum = sum([])
  doubled = map(xs, \"x * 2\")
  abss = map([-1 mm, 2 mm, -3 mm], abs)
  big = filter(xs, \"x > 15 mm\")
  masked = filter(xs, [true, false, true])
  paired = zip([1, 2], [3, 4])
  count_p = len(paired)
  rev = reverse([1, 2, 3])
  rng = range(0 mm, 30 mm, 10 mm)
  flat = flat_map([[1, 2], [3, 4]], \"x\")
  flat_len = len(flat)
  check total == 60 mm
  check len(doubled) == 3
  check len(big) == 2
  check len(masked) == 2
  check len(rng) == 3
  check flat_len == 4
  check empty_sum == 0
  check at(rev, 0) == 3
  check at(abss, 0) == 1 mm
  check at(at(paired, 1), 1) == 4
}
";
    let d = run_src(src, "p");
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
}

#[test]
fn part_call_spread_with_record_and_material() {
    let src = "\
arc 0.1.0
part bom_bolt {
  in size: text
  in length: length
}
part asm {
  let m16_cfg = { size = \"M16\", material = \"Thép CT3\", length = 40 mm }
  b1 = bom_bolt { ..m16_cfg, length = 62 mm }
  let b2 = bom_bolt { ..m16_cfg, length = 50 mm }
}
";
    let d = run_src(src, "asm");
    let b1 = d.root.find("b1").unwrap();
    let len1 = b1
        .facts
        .iter()
        .find(|f| f.name == "length")
        .unwrap()
        .value
        .number()
        .unwrap();
    assert!((len1.base - 62.0).abs() < 1e-9);
    let mat1 = b1
        .facts
        .iter()
        .find(|f| f.name == "material")
        .and_then(|f| f.value.text());
    assert_eq!(mat1, Some("Thép CT3"));
    let size1 = b1
        .facts
        .iter()
        .find(|f| f.name == "size")
        .and_then(|f| f.value.text());
    assert_eq!(size1, Some("M16"));
}
