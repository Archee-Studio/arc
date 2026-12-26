use std::fmt::Write as _;

use arc_design::{Design, Library, Node, Parsed, Value, bundled_parsed, design};
use proptest::prelude::*;

const MAIN: &str = "main.arcl";
const STACK: usize = 64 << 20;
const TIGHT: f64 = 1e-9;
const FLOOR: f64 = 1e-3;
const NEWTON: f64 = 1e3;
const NEWTON_METRE: f64 = 1e6;

fn worked(text: &str) -> Design {
    std::thread::scope(|scope| {
        let deep = std::thread::Builder::new().stack_size(STACK);
        let run = deep.spawn_scoped(scope, || solved(text));
        run.unwrap().join().unwrap()
    })
}

fn solved(text: &str) -> Design {
    let read = |path: &str| {
        if path == MAIN {
            return Some(Parsed::new(path, text));
        }
        bundled_parsed(path)
    };
    let (library, reports) = Library::open(MAIN, &read);
    assert!(reports.is_empty(), "{reports:?}");
    design(&library, None).unwrap().0
}

fn node<'d>(design: &'d Design, path: &str) -> &'d Node {
    let found = design.root.walk().find(|node| node.path == path);
    found.unwrap_or_else(|| panic!("no {path}"))
}

fn number(node: &Node, name: &str) -> f64 {
    match node.fact(name) {
        Some(Value::Number(size)) => size.base,
        other => panic!("{} {name}: {other:?}", node.path),
    }
}

fn close(one: f64, other: f64, scale: f64) -> bool {
    (one - other).abs() <= TIGHT * scale.max(1.0) + FLOOR
}

#[derive(Clone, Debug)]
struct Load {
    at: f64,
    up: f64,
    side: f64,
    turn: f64,
}

fn load() -> impl Strategy<Value = Load> {
    (
        -600.0..2600.0f64,
        -5e4..5e4f64,
        -5e4..5e4f64,
        -800.0..800.0f64,
    )
        .prop_map(|(at, up, side, turn)| Load { at, up, side, turn })
}

fn beam() -> impl Strategy<Value = (f64, Vec<Load>)> {
    (40.0..2000.0f64, prop::collection::vec(load(), 1..=4))
}

fn rows(loads: &[Load]) -> String {
    let mut out = String::new();
    for (n, one) in loads.iter().enumerate() {
        let comma = if n == 0 { "" } else { ", " };
        let Load { at, up, side, turn } = one;
        write!(
            out,
            "{comma}{{ n = {}, at = {at} mm, up = {up} N, side = {side} N, turn = {turn} Nm }}",
            n + 1
        )
        .unwrap();
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn the_bearings_of_shaft_loads_balance_every_load(beams in prop::collection::vec(beam(), 8)) {
        let mut body = String::from("arc 0.1.0\n\nuse std/strength\n\npart beams {\n");
        for (at, (span, loads)) in beams.iter().enumerate() {
            let far = loads.iter().map(|one| one.at).fold(*span, f64::max) + 1000.0;
            let list = rows(loads);
            writeln!(body, "  b{at} = shaft_loads {{ span = {span} mm, loads = [{list}] }}").unwrap();
            writeln!(body, "  c{at} = shaft_cut {{ at = {far} mm, span = {span} mm, loads = [{list}], left_up = b{at}.left_up, left_side = b{at}.left_side, right_up = b{at}.right_up, right_side = b{at}.right_side }}").unwrap();
        }
        body.push_str("}\n");
        let design = worked(&body);
        for (at, (span, loads)) in beams.iter().enumerate() {
            let sums = node(&design, &format!("beams.b{at}"));
            let cut = node(&design, &format!("beams.c{at}"));
            let [left_up, right_up, left_side, right_side] =
                ["left_up", "right_up", "left_side", "right_side"].map(|name| number(sums, name));
            let up: f64 = loads.iter().map(|one| one.up * NEWTON).sum();
            let side: f64 = loads.iter().map(|one| one.side * NEWTON).sum();
            let turn_up: f64 = loads
                .iter()
                .map(|one| one.up * NEWTON * one.at + one.turn * NEWTON_METRE)
                .sum();
            let turn_side: f64 = loads.iter().map(|one| one.side * NEWTON * one.at).sum();
            let force = loads.iter().map(|one| (one.up.abs() + one.side.abs()) * NEWTON).sum::<f64>();
            let moment = loads
                .iter()
                .map(|one| {
                    (one.up.abs() + one.side.abs()) * NEWTON * one.at.abs() + one.turn.abs() * NEWTON_METRE
                })
                .sum::<f64>();
            prop_assert!(close(left_up + right_up + up, 0.0, force), "{left_up} {right_up} {up}");
            prop_assert!(close(left_side + right_side + side, 0.0, force));
            prop_assert!(close(right_up * span + turn_up, 0.0, moment), "{span} {right_up} {turn_up} {loads:?}");
            prop_assert!(close(right_side * span + turn_side, 0.0, moment));
            let beyond = moment + force * 4000.0;
            prop_assert!(close(number(cut, "up"), 0.0, beyond), "{}", number(cut, "up"));
            prop_assert!(close(number(cut, "side"), 0.0, beyond));
        }
    }

    #[test]
    fn every_end_that_sticks_out_carries_its_own_pull(
        front in 1.0..2e4f64,
        back in 1.0..2e4f64,
        hub in 60.0..120.0f64,
        torque in 500.0..3000.0f64,
    ) {
        let mut body = String::from("arc 0.1.0\n\nuse std/drive\nuse std/sizing\n\npart ends {\n");
        writeln!(body, "  push = mesh_load {{ torque = {torque} Nm, pitch_d = 300 mm, driven = true, clockwise = true }}").unwrap();
        for drive in ["front", "back", "both"] {
            writeln!(body, "  {drive} = shaft_plan {{ inside = 200 mm, hub = {hub} mm, one = push.load, torque = {torque} Nm, speed = 60 rpm, hours = 1000 h, drive = \"{drive}\", end_pull = {front} N, back_pull = {back} N }}").unwrap();
        }
        body.push_str("}\n");
        let design = worked(&body);
        for drive in ["front", "back", "both"] {
            let plan = node(&design, &format!("ends.{drive}"));
            let flat = node(&design, &format!("ends.{drive}.sums.flat"));
            let start = node(&design, &format!("ends.{drive}.sums.flat.start"));
            let end = node(&design, &format!("ends.{drive}.sums.flat.end"));
            let span = number(plan, "span");
            let reach_front = number(plan, "at_end") - span;
            let reach_back = -number(plan, "at_back");
            let (on_front, on_back) = match drive {
                "front" => (front, 0.0),
                "back" => (0.0, front),
                _ => (front, back),
            };
            let (reach_front, reach_back) = match drive {
                "back" => (0.0, -number(plan, "at_end")),
                _ => (reach_front, reach_back),
            };
            prop_assert!(reach_front >= 0.0 && reach_back > 0.0);
            let scale = (on_front + on_back) * NEWTON * (reach_front + reach_back);
            let (front_moment, back_moment) =
                (on_front * NEWTON * reach_front, on_back * NEWTON * reach_back);
            prop_assert!(close(number(end, "moment"), front_moment, scale),
                "{drive}: front {} of {front_moment}", number(end, "moment"));
            prop_assert!(close(number(start, "moment"), back_moment, scale),
                "{drive}: back {} of {back_moment}", number(start, "moment"));
            prop_assert!(close(number(flat, "span"), span, span));
        }
    }
}

const WORM: &str = r#"arc 0.1.0

use std/casing
use std/gearbox
use std/wormgear

part box {
  hold = worm_hold { module = 10 mm, teeth = 40, starts = 2, torque = 2071 Nm, speed = 290 rpm, hours = 12000 h, end_pull = PULL N given "a belt", own_pair = "32310", own_far = "6310" }
  plan = worm_plan { module = 10 mm, teeth = 40, starts = 2, pair = hold.pair, far = hold.far, side = 185 mm }
  size = casing_size {
    first = { at = 0 mm, outside = 140 mm, room = 215 mm }
    second = { at = 315 mm, outside = 180 mm, room = 238 mm }
    cross = plan.place, inside = 260 mm, seat = 75 mm, beside = { from = 10 mm, wide = 100 mm }
  }
  line = worm_line { housing = size, plan = plan, wheel = 185 mm, sized = hold.sized }
}
"#;

#[test]
fn the_built_worm_line_decides_on_its_own_span() {
    for pull in [0.0, 1500.0, 6000.0] {
        let design = worked(&WORM.replace("PULL", &pull.to_string()));
        let hold = node(&design, "box.hold");
        let line = node(&design, "box.line");
        let span = number(line, "span");
        let guessed = number(hold, "span");
        assert!((span - guessed).abs() > 1e-3, "{span} {guessed}");
        for sums in ["loads", "toward"] {
            let sums = node(&design, &format!("box.line.{sums}"));
            assert!(
                close(number(sums, "span"), span, span),
                "{}",
                number(sums, "span")
            );
        }
        let loads = node(&design, "box.line.loads");
        let toward = node(&design, "box.line.toward");
        let near = node(&design, "box.line.near_life");
        let far = node(&design, "box.line.far_life");
        let first = number(loads, "left")
            .max(number(toward, "left"))
            .max(NEWTON);
        let other = number(loads, "right")
            .max(number(toward, "right"))
            .max(NEWTON);
        assert!(close(number(near, "first"), first, first));
        assert!(close(number(far, "first"), other, other));
        let seat = node(&design, "box.line.loads.start");
        let arm = number(line, "arm");
        let moment = number(seat, "moment");
        let wanted = pull * NEWTON * arm;
        assert!(
            close(moment, wanted, wanted),
            "{pull} N at {arm} mm: {moment}"
        );
    }
}
