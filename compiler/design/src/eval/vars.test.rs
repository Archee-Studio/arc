use crate::design;
use crate::lever::{Ask, Spot};
use crate::library::{Library, Parsed};
use crate::value::Value;

fn load_and_design(
    files: &[(&str, &str)],
    root: &str,
    part: Option<&str>,
) -> Result<crate::model::Design, Vec<arc_syntax::Report>> {
    let (lib, reports) = Library::open(root, &|path| {
        files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| Parsed::new(path, *text))
    });
    if !reports.is_empty() {
        return Err(reports);
    }
    design(&lib, part).map(|(d, _)| d)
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
fn part_header_params_and_legacy_in_compat() {
    let src = "\
arc 0.1.0
type PositiveLen = length where self > 0 mm
part plain_sleeve(
  item_name: text,
  bore: PositiveLen,
  mat = \"GX15\",
) {
  in extra = 2 mm
  od = bore + 2 * extra
  check bore > 0 mm
}
part asm {
  s = plain_sleeve { item_name = \"S1\", bore = 20 mm }
  total_od = s.od
  label = s.item_name
  material_name = s.mat
  check total_od == 24 mm
}
";
    let d = load_and_design(&[("a.arcl", src)], "a.arcl", Some("asm")).unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "total_od").number().unwrap().base - 24.0).abs() < 1e-9);
    assert_eq!(fact(&d, "label").text(), Some("S1"));
    assert_eq!(fact(&d, "material_name").text(), Some("GX15"));

    let bad = load_and_design(
        &[(
            "a.arcl",
            "arc 0.1.0\ntype PositiveLen = length where self > 0 mm\npart sleeve(bore: PositiveLen) {}\npart asm { s = sleeve { bore = -5 mm } }\n",
        )],
        "a.arcl",
        Some("asm"),
    );
    assert!(bad.is_err(), "refinement on header param must reject -5 mm");
}

#[test]
fn dependent_parameter_defaults_recompute_and_override() {
    let src = "\
arc 0.1.0
type CastWall = length where self >= 8 mm
part housing_base(
  wall: CastWall = 10 mm,
  inner_width = 214 mm,
  body_width = inner_width + 2 * wall,
) {
  check body_width > inner_width
}
part asm {
  h_default = housing_base { }
  h_wall = housing_base { wall = 14 mm }
  h_inner = housing_base { inner_width = 200 mm, wall = 12 mm }
  h_override = housing_base { wall = 14 mm, body_width = 300 mm }
  w_default = h_default.body_width
  w_wall = h_wall.body_width
  w_inner = h_inner.body_width
  w_override = h_override.body_width
  check w_default == 234 mm
  check w_wall == 242 mm
  check w_inner == 224 mm
  check w_override == 300 mm
}
";
    let d = load_and_design(&[("a.arcl", src)], "a.arcl", Some("asm")).unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "w_default").number().unwrap().base - 234.0).abs() < 1e-9);
    assert!((fact(&d, "w_wall").number().unwrap().base - 242.0).abs() < 1e-9);
    assert!((fact(&d, "w_inner").number().unwrap().base - 224.0).abs() < 1e-9);
    assert!((fact(&d, "w_override").number().unwrap().base - 300.0).abs() < 1e-9);
}

#[test]
fn destructuring_from_record_part_and_constructor() {
    let src = "\
arc 0.1.0
part bearing(d: length = 30 mm, outside: length = 62 mm, width: length = 16 mm) {
  bore = d
}
part asm {
  brg = bearing { d = 25 mm, outside = 52 mm, width = 15 mm }
  let { bore, outside, width } = brg
  let { d: brg_d, outside: brg_od } = bearing { d = 20 mm, outside = 47 mm, width = 14 mm }
  sum_existing = bore + outside + width
  sum_ctor = brg_d + brg_od
  check sum_existing == 92 mm
  check sum_ctor == 67 mm
}
";
    let d = load_and_design(&[("a.arcl", src)], "a.arcl", Some("asm")).unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "sum_existing").number().unwrap().base - 92.0).abs() < 1e-9);
    assert!((fact(&d, "sum_ctor").number().unwrap().base - 67.0).abs() < 1e-9);
}

#[test]
fn top_level_consts_local_import_selective_and_aliased() {
    let spec = "\
arc 0.2.0
let a_w = 315 mm
export let worm_z = 250 mm
export seal module_m = 5 mm
let _secret = 99 mm
export part box(w = 10 mm) {
  span = w + worm_z
}
";
    let main_all = "\
arc 0.2.0
use ./spec
let extra = 5 mm
part asm {
  b = box { }
  total = worm_z + module_m + extra
  span = b.span
  check total == 260 mm
  check span == 260 mm
}
";
    let d = load_and_design(
        &[("spec.arcl", spec), ("main.arcl", main_all)],
        "main.arcl",
        Some("asm"),
    )
    .unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "total").number().unwrap().base - 260.0).abs() < 1e-9);

    let spec_plain = "\
arc 0.1.0
let a_w = 315 mm
let worm_z = 250 mm
";
    let main_sel = "\
arc 0.1.0
use ./spec { a_w }
part asm {
  total = a_w + 5 mm
  check total == 320 mm
}
";
    let d = load_and_design(
        &[("spec.arcl", spec_plain), ("main.arcl", main_sel)],
        "main.arcl",
        Some("asm"),
    )
    .unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "total").number().unwrap().base - 320.0).abs() < 1e-9);

    let main_alias = "\
arc 0.1.0
use ./spec as sp
part asm {
  total = sp.a_w + sp.worm_z
  check total == 565 mm
}
";
    let d = load_and_design(
        &[("spec.arcl", spec_plain), ("main.arcl", main_alias)],
        "main.arcl",
        Some("asm"),
    )
    .unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);

    let priv_err = load_and_design(
        &[
            ("spec.arcl", spec),
            (
                "main.arcl",
                "arc 0.2.0\nuse ./spec { a_w }\npart asm { x = a_w }\n",
            ),
        ],
        "main.arcl",
        Some("asm"),
    );
    assert!(
        priv_err.is_err(),
        "non-exported const must be rejected when file has export let"
    );

    let cycle = load_and_design(
        &[(
            "c.arcl",
            "arc 0.1.0\nlet x = y + 1 mm\nlet y = x + 1 mm\npart p { z = x }\n",
        )],
        "c.arcl",
        Some("p"),
    );
    let reports = cycle.unwrap_err();
    assert!(
        reports.iter().any(|r| r.code == Some("E0304")),
        "{reports:?}"
    );
}

#[test]
fn first_class_tolerance_variables_propagate_through_formulas() {
    let src = "\
arc 0.1.0
part p {
  let a_w = 315 mm +- 0.05 mm
  in b = 100 mm +- 0.02 mm
  let asym = 50 mm +0.03/-0.01 mm
  sum_ab = a_w + b
  diff_ab = a_w - b
  scaled = 2 * a_w
  half = a_w / 2
  shifted = asym + 10 mm
  neg_asym = -asym
  let child = { d = 10 mm }
  check sum_ab == 415 mm
  check diff_ab == 215 mm
  check scaled == 630 mm
  check half == 157.5 mm
  check child.d == 10 mm
}
";
    let d = load_and_design(&[("a.arcl", src)], "a.arcl", Some("p")).unwrap();
    let sum_ab = fact(&d, "sum_ab").number().unwrap();
    let lim = sum_ab.tol_limits().unwrap();
    assert!(
        (lim.0 + 0.07).abs() < 1e-9 && (lim.1 - 0.07).abs() < 1e-9,
        "{sum_ab:?}"
    );

    let diff_ab = fact(&d, "diff_ab").number().unwrap();
    let lim = diff_ab.tol_limits().unwrap();
    assert!(
        (lim.0 + 0.07).abs() < 1e-9 && (lim.1 - 0.07).abs() < 1e-9,
        "{diff_ab:?}"
    );

    let scaled = fact(&d, "scaled").number().unwrap();
    let lim = scaled.tol_limits().unwrap();
    assert!(
        (lim.0 + 0.1).abs() < 1e-9 && (lim.1 - 0.1).abs() < 1e-9,
        "{scaled:?}"
    );

    let half = fact(&d, "half").number().unwrap();
    let lim = half.tol_limits().unwrap();
    assert!(
        (lim.0 + 0.025).abs() < 1e-9 && (lim.1 - 0.025).abs() < 1e-9,
        "{half:?}"
    );

    let shifted = fact(&d, "shifted").number().unwrap();
    let lim = shifted.tol_limits().unwrap();
    assert!(
        (lim.0 + 0.01).abs() < 1e-9 && (lim.1 - 0.03).abs() < 1e-9,
        "{shifted:?}"
    );

    let neg_asym = fact(&d, "neg_asym").number().unwrap();
    let lim = neg_asym.tol_limits().unwrap();
    assert!(
        (lim.0 + 0.03).abs() < 1e-9 && (lim.1 - 0.01).abs() < 1e-9,
        "{neg_asym:?}"
    );
}

#[test]
fn seal_rejects_override_and_swaps_with_e0307() {
    let override_src = "\
arc 0.1.0
part inner {
  seal a_w = 315 mm
}
part outer {
  x = inner { a_w = 320 mm }
}
";
    let reports =
        load_and_design(&[("a.arcl", override_src)], "a.arcl", Some("outer")).unwrap_err();
    assert!(
        reports.iter().any(|r| r.code == Some("E0307")),
        "{reports:?}"
    );

    let swap_src = "arc 0.1.0\npart inner {\n  seal a_w = 315 mm\n}\n";
    let (lib, parse_reports) = Library::open("a.arcl", &|_| Some(Parsed::new("a.arcl", swap_src)));
    assert!(parse_reports.is_empty(), "{parse_reports:?}");
    let offset = swap_src.find("315 mm").unwrap();
    let ask = Ask {
        swaps: vec![(
            Spot {
                file: 0,
                start: offset,
            },
            320.0,
        )],
        ..Ask::default()
    };
    let reports = crate::attempt(&lib, Some("inner"), &ask).unwrap_err();
    assert!(
        reports.iter().any(|r| r.code == Some("E0307")),
        "{reports:?}"
    );

    let ctx_src = "\
arc 0.1.0
part seal(d: length = 10 mm) {
  outer = d + 2 mm
}
part asm {
  seal = seal { d = 20 mm }
  seal fixed_gap = 3 mm
  total = seal.outer + fixed_gap
  check total == 25 mm
}
";
    let d = load_and_design(&[("ctx.arcl", ctx_src)], "ctx.arcl", Some("asm")).unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert!((fact(&d, "total").number().unwrap().base - 25.0).abs() < 1e-9);
}

#[test]
fn affine_temperature_eval_and_as_conversion() {
    let src = "\
arc 0.1.0
part p {
  t_c = 20 degC
  t_hot = 80 degC
  dt = t_hot - t_c
  k_num = t_c as K
  f_num = t_c as degF
  c_from_k = 293.15 K as degC
  check t_c == 293.15 K
  check dt == 60 K
  check t_c == 68 degF
  check -40 degC == -40 degF
  check k_num == 293.15
  check f_num == 68
  check c_from_k == 20
}
";
    let d = load_and_design(&[("t.arcl", src)], "t.arcl", Some("p")).unwrap();
    assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
    assert_eq!(fact(&d, "t_c").to_string(), "20 degC");
    assert_eq!(fact(&d, "dt").to_string(), "60 K");
    assert!((fact(&d, "k_num").number().unwrap().base - 293.15).abs() < 1e-9);
    assert!((fact(&d, "f_num").number().unwrap().base - 68.0).abs() < 1e-9);
    assert!((fact(&d, "c_from_k").number().unwrap().base - 20.0).abs() < 1e-9);
}
