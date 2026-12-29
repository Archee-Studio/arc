use std::collections::BTreeMap;
use std::error::Error;

use arc_compiler::eval::{EvalConfig, EvalError, EvaluatedPart, Value, eval_program};
use arc_compiler::syntax::JoinKind;

type Files = BTreeMap<&'static str, &'static str>;
type Outcome = Result<(), Box<dyn Error>>;

macro_rules! ensure {
    ($held:expr $(, $($shown:tt)+)?) => {
        if !$held {
            let shown = [stringify!($held).to_owned() $(, format!($($shown)+))?];
            return Err(shown.join(": ").into());
        }
    };
}

macro_rules! same {
    ($got:expr, $wanted:expr $(, $($shown:tt)+)?) => {
        let (got, wanted) = (&$got, &$wanted);
        ensure!(got == wanted, "{got:?} is not {wanted:?}");
    };
}

fn run(
    files: &[(&'static str, &'static str)],
    part: &str,
    args: &[Value],
) -> Result<EvaluatedPart, EvalError> {
    let files: Files = files.iter().copied().collect();
    let read = |path: &str| files.get(path).map(|text| (*text).to_owned());
    eval_program("kit/main.arcl", part, args, &read, &EvalConfig::default())
}

fn main_only(text: &'static str) -> Result<EvaluatedPart, EvalError> {
    run(&[("kit/main.arcl", text)], "Top", &[])
}

fn field<'a>(part: &'a EvaluatedPart, name: &str) -> Result<&'a Value, String> {
    part.fields
        .get(name)
        .ok_or_else(|| format!("no field {name} in {:?}", part.fields.keys()))
}

fn size(part: &EvaluatedPart, name: &str) -> Result<f64, Box<dyn Error>> {
    Ok(field(part, name)?.as_qty()?.base)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-12
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

#[test]
fn parts_come_from_a_neighbour_file_and_from_std() -> Outcome {
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse near.{Pin}\nuse std.mcad.shape.{rod}\npart Top() {\n    pin = Pin()\n    bar = rod(d: 5 mm)\n}\n",
            ),
            (
                "kit/near.arcl",
                "arcl 0.1.0\npub part Pin() { long = 3 mm }\n",
            ),
            (
                "std/mcad/shape.arcl",
                "arcl 0.1.0\npub part rod(d: Length) { twice = d * 2 }\n",
            ),
        ],
        "Top",
        &[],
    )?;
    let pin = field(&root, "pin")?.as_part()?;
    let bar = field(&root, "bar")?.as_part()?;
    ensure!(near(size(pin, "long")?, 0.003));
    ensure!(near(size(bar, "twice")?, 0.010));
    same!(root.order, ["pin", "bar"]);
    Ok(())
}

#[test]
fn each_part_uses_the_private_function_of_its_own_file() -> Outcome {
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse other.{Far}\nfn pick() -> Int { 1 }\npart Near() { got = pick() }\npart Top() {\n    here = Near()\n    there = Far()\n    mine = pick()\n}\n",
            ),
            (
                "kit/other.arcl",
                "arcl 0.1.0\nfn pick() -> Int { 2 }\npub part Far(seen: Int = pick()) { got = pick() }\n",
            ),
        ],
        "Top",
        &[],
    )?;
    let there = field(&root, "there")?.as_part()?;
    same!(
        field(field(&root, "here")?.as_part()?, "got")?,
        &Value::Int(1)
    );
    same!(field(there, "got")?, &Value::Int(2));
    same!(field(there, "seen")?, &Value::Int(2));
    same!(field(&root, "mine")?, &Value::Int(1));
    Ok(())
}

#[test]
fn an_import_can_be_renamed() -> Outcome {
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse other.{twice as double}\nuse other.seven as lucky\npart Top() {\n    a = double(4)\n    b = lucky()\n}\n",
            ),
            (
                "kit/other.arcl",
                "arcl 0.1.0\npub fn twice(x: Int) -> Int { x * 2 }\npub fn seven() -> Int { 7 }\n",
            ),
        ],
        "Top",
        &[],
    )?;
    same!(field(&root, "a")?, &Value::Int(8));
    same!(field(&root, "b")?, &Value::Int(7));
    Ok(())
}

#[test]
fn a_missing_file_is_named_only_when_its_import_is_used() {
    let unused = main_only("arcl 0.1.0\nuse gone.{Thing}\npart Top() { a = 1 }\n");
    assert!(unused.is_ok(), "{unused:?}");
    let used = main_only("arcl 0.1.0\nuse gone.{Thing}\npart Top() { a = Thing() }\n");
    assert!(
        matches!(&used, Err(EvalError::MissingImport { name, path }) if name == "Thing" && path == "kit/gone.arcl"),
        "{used:?}"
    );
}

#[test]
fn a_missing_file_is_named_through_a_second_file() {
    let used = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse middle.{helper}\npart Top() { a = helper() }\n",
            ),
            ("kit/middle.arcl", "arcl 0.1.0\nuse gone.{helper}\n"),
        ],
        "Top",
        &[],
    );
    assert!(
        matches!(&used, Err(EvalError::MissingImport { path, .. }) if path == "kit/gone.arcl"),
        "{used:?}"
    );
}

#[test]
fn two_files_may_import_each_other() -> Outcome {
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse other.{down}\npub fn done() -> Int { 9 }\npart Top() { a = down() }\n",
            ),
            (
                "kit/other.arcl",
                "arcl 0.1.0\nuse main.{done}\npub fn down() -> Int { done() }\n",
            ),
        ],
        "Top",
        &[],
    )?;
    same!(field(&root, "a")?, &Value::Int(9));
    Ok(())
}

#[test]
fn a_name_that_only_goes_round_is_unknown() {
    let looped = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse other.{ghost}\npart Top() { a = ghost() }\n",
            ),
            ("kit/other.arcl", "arcl 0.1.0\nuse main.{ghost}\n"),
        ],
        "Top",
        &[],
    );
    assert!(
        matches!(looped, Err(EvalError::UnknownFunction { .. })),
        "{looped:?}"
    );
}

#[test]
fn inputs_are_bound_by_name() -> Outcome {
    let root = main_only(
        "arcl 0.1.0\nfn order(a: Int, b: Int, c: Int = 3) -> Int { a * 100 + b * 10 + c }\npart Sub(a: Int, b: Int) { got = a * 10 + b }\npart Top() {\n    f = order(b: 2, a: 1)\n    s = Sub(b: 5, a: 4)\n}\n",
    )?;
    same!(field(&root, "f")?, &Value::Int(123));
    same!(
        field(field(&root, "s")?.as_part()?, "got")?,
        &Value::Int(45)
    );
    Ok(())
}

#[test]
fn wrong_inputs_are_named() {
    let unknown = main_only("arcl 0.1.0\npart Sub(a: Int) {}\npart Top() { s = Sub(z: 1) }\n");
    assert!(
        matches!(&unknown, Err(EvalError::UnknownParameter { target, param }) if target == "Sub" && param == "z"),
        "{unknown:?}"
    );
    let twice = main_only("arcl 0.1.0\npart Sub(a: Int) {}\npart Top() { s = Sub(a: 1, a: 2) }\n");
    assert!(
        matches!(&twice, Err(EvalError::RepeatedParameter { param, .. }) if param == "a"),
        "{twice:?}"
    );
    let missing =
        main_only("arcl 0.1.0\npart Sub(a: Int, b: Int) {}\npart Top() { s = Sub(b: 1) }\n");
    assert!(
        matches!(&missing, Err(EvalError::MissingParameter { param, .. }) if param == "a"),
        "{missing:?}"
    );
}

#[test]
fn numbers_are_written_short_into_text() -> Outcome {
    let root = main_only(
        "arcl 0.1.0\npart Top() {\n    m = 2.5 mm\n    z = 41\n    gear = \"m${m / (1 mm)}-z${z}\"\n    a = \"${16.2}\"\n    b = \"${0.05}\"\n    c = \"${1500 mm / (1 mm)}\"\n    d = \"${-3.5 mm / (1 mm)}\"\n    e = \"$z teeth, $$z\"\n}\n",
    )?;
    same!(field(&root, "gear")?, &text("m2.5-z41"));
    same!(field(&root, "a")?, &text("16.2"));
    same!(field(&root, "b")?, &text("0.05"));
    same!(field(&root, "c")?, &text("1500"));
    same!(field(&root, "d")?, &text("-3.5"));
    same!(field(&root, "e")?, &text("41 teeth, $z"));
    Ok(())
}

#[test]
fn a_size_with_its_unit_is_not_written_into_text() {
    for source in [
        "arcl 0.1.0\npart Top() { a = \"${2 mm}\" }\n",
        "arcl 0.1.0\npart Top() { a = \"${80 mm @ k6}\" }\n",
    ] {
        let refused = main_only(source);
        assert!(
            matches!(refused, Err(EvalError::Unwritable { .. })),
            "{refused:?}"
        );
    }
}

#[test]
fn a_fit_stays_on_its_size_through_an_input() -> Outcome {
    let root = main_only(
        "arcl 0.1.0\npart Sub(d: Length) {\n    kept = d\n    more = d + 1 mm\n    half = d / 2\n    wide = d > 79 mm\n    same = d == 80 mm\n}\npart Top() {\n    shaft = Sub(d: 80 mm @ k6)\n    pair = Sub(d: 80 mm @ H7/k6)\n}\n",
    )?;
    let shaft = field(&root, "shaft")?.as_part()?;
    let pair = field(&root, "pair")?.as_part()?;
    ensure!(
        matches!(field(shaft, "kept")?, Value::Fitted { hole, shaft, .. } if format!("{hole}/{shaft}").contains("k6")),
        "{:?}",
        shaft.fields
    );
    ensure!(
        matches!(field(pair, "kept")?, Value::Fitted { hole, shaft, .. } if hole == "H7" && shaft == "k6"),
        "{:?}",
        pair.fields
    );
    for sub in [shaft, pair] {
        ensure!(near(size(sub, "more")?, 0.081));
        ensure!(near(size(sub, "half")?, 0.040));
        same!(field(sub, "wide")?, &Value::Bool(true));
        same!(field(sub, "same")?, &Value::Bool(true));
    }
    Ok(())
}

#[test]
fn an_enum_value_comes_from_another_file() -> Outcome {
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse other.{Hand}\npart Top() {\n    hand = Hand.Left\n    side = match hand {\n        Hand.Left => 1,\n        _ => 2,\n    }\n}\n",
            ),
            (
                "kit/other.arcl",
                "arcl 0.1.0\npub enum Hand { Left, Right }\n",
            ),
        ],
        "Top",
        &[],
    )?;
    same!(field(&root, "hand")?, &Value::Variant("Left".to_owned()));
    same!(field(&root, "side")?, &Value::Int(1));
    Ok(())
}

#[test]
fn a_layer_from_another_file_uses_the_names_of_its_file() -> Outcome {
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse other.{Shop}\nfn step() -> Int { 1 }\npart Top() { a = provide { Shop } { pace } }\n",
            ),
            (
                "kit/other.arcl",
                "arcl 0.1.0\ntrait Pace { pace: Int }\nfn step() -> Int { 5 }\npub layer Shop: Pace { pace = step() }\n",
            ),
        ],
        "Top",
        &[],
    )?;
    same!(field(&root, "a")?, &Value::Int(5));
    Ok(())
}

#[test]
fn joins_are_kept_on_the_part() -> Outcome {
    let root = main_only(
        "arcl 0.1.0\npart Top() {\n    a = 1\n    join lid on base.rim {\n        left = 0\n    }\n    join key in shaft.side\n    join s1, s2, s3\n    join on base {\n        bolt1 { at = 2 }\n        bolt2\n    }\n}\n",
    )?;
    let seen: Vec<(Vec<String>, JoinKind, Vec<String>)> = root
        .joins
        .iter()
        .map(|join| (join.targets.clone(), join.kind, join.hosts.clone()))
        .collect();
    let names = |list: &[&str]| {
        list.iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>()
    };
    same!(
        seen,
        vec![
            (names(&["lid"]), JoinKind::On, names(&["base.rim"])),
            (names(&["key"]), JoinKind::In, names(&["shaft.side"])),
            (names(&["s1", "s2", "s3"]), JoinKind::Chain, names(&[])),
            (names(&["bolt1"]), JoinKind::On, names(&["base"])),
            (names(&["bolt2"]), JoinKind::On, names(&["base"])),
        ]
    );
    let option = |index: usize, name: &str| {
        root.joins
            .get(index)
            .and_then(|join| join.options.get(name))
            .cloned()
    };
    same!(option(0, "left"), Some(Value::Int(0)));
    same!(option(3, "at"), Some(Value::Int(2)));
    same!(option(4, "at"), None);
    Ok(())
}

#[test]
fn local_invariant_is_callable_as_a_boolean_predicate() -> Outcome {
    let root = main_only(
        "arcl 0.1.0\npub invariant chatter_slenderness_ok(overhang: Length, dia: Length, max_ld: f64) {\n    overhang / dia <= max_ld\n}\npub invariant both_ok(overhang: Length, dia: Length) {\n    chatter_slenderness_ok(overhang, dia, 4) && chatter_slenderness_ok(overhang, dia, 5)\n}\npart Top() {\n    pass = chatter_slenderness_ok(30 mm, 10 mm, 4)\n    fail = chatter_slenderness_ok(50 mm, 10 mm, 4)\n    named = chatter_slenderness_ok(max_ld: 4, dia: 10 mm, overhang: 40 mm)\n    nested = both_ok(30 mm, 10 mm)\n    invariant pass\n    invariant !fail\n}\n",
    )?;
    same!(field(&root, "pass")?, &Value::Bool(true));
    same!(field(&root, "fail")?, &Value::Bool(false));
    same!(field(&root, "named")?, &Value::Bool(true));
    same!(field(&root, "nested")?, &Value::Bool(true));
    ensure!(root.all_invariants_passed());
    Ok(())
}

#[test]
fn imported_invariant_is_callable_and_aliased_across_modules() -> Outcome {
    let rules = "arcl 0.1.0\npub invariant nyquist_ok(f_sig: Frequency, f_sample: Frequency) {\n    f_sample >= 2 * f_sig\n}\npub invariant chatter_slenderness_ok(overhang: Length, dia: Length, max_ld: f64 = 4.0) {\n    overhang / dia <= max_ld\n}\n";
    let root = run(
        &[
            (
                "kit/main.arcl",
                "arcl 0.1.0\nuse rules.{nyquist_ok, chatter_slenderness_ok as slenderness_ok}\npart Top() {\n    good_n = nyquist_ok(20 Hz, 1000 Hz)\n    bad_n = nyquist_ok(600 Hz, 1000 Hz)\n    good_s = slenderness_ok(30 mm, 10 mm)\n    bad_s = slenderness_ok(50 mm, 10 mm)\n    invariant good_n && good_s\n}\n",
            ),
            ("kit/rules.arcl", rules),
        ],
        "Top",
        &[],
    )?;
    same!(field(&root, "good_n")?, &Value::Bool(true));
    same!(field(&root, "bad_n")?, &Value::Bool(false));
    same!(field(&root, "good_s")?, &Value::Bool(true));
    same!(field(&root, "bad_s")?, &Value::Bool(false));
    ensure!(root.all_invariants_passed());

    let files: Files = [
        (
            "kit/main.arcl",
            "arcl 0.1.0\nuse rules.{nyquist_ok}\npart Top() {\n    invariant nyquist_ok(600 Hz, 1000 Hz)\n}\n",
        ),
        ("kit/rules.arcl", rules),
    ]
    .into_iter()
    .collect();
    let read = |path: &str| files.get(path).map(|text| (*text).to_owned());
    let strict = EvalConfig {
        fail_on_invariant: true,
        ..EvalConfig::default()
    };
    let err = eval_program("kit/main.arcl", "Top", &[], &read, &strict);
    if !matches!(err, Err(EvalError::InvariantFailed { .. })) {
        return Err(format!("expected InvariantFailed, got {err:?}").into());
    }
    Ok(())
}

#[test]
fn negated_celsius_literal_and_cast_to_kelvin() -> Outcome {
    let root = main_only(
        "arcl 0.1.0\npart Top() {\n    cold = -30 degC\n    same = cold == (0 degC - 30 K)\n    abs_k = 20 degC as K\n    scaled = abs_k * 2\n}\n",
    )?;
    let cold = field(&root, "cold")?.as_qty()?;
    ensure!(near(cold.base, 243.15));
    ensure!(cold.is_affine);
    same!(field(&root, "same")?, &Value::Bool(true));
    let abs_k = field(&root, "abs_k")?.as_qty()?;
    ensure!(near(abs_k.base, 293.15));
    ensure!(!abs_k.is_affine);
    let scaled = field(&root, "scaled")?.as_qty()?;
    ensure!(near(scaled.base, 586.30));
    ensure!(!scaled.is_affine);
    Ok(())
}
