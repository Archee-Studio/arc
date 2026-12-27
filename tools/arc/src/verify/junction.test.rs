use super::check;
use arc_design::{Design, Library, bundled, design};
use arc_solid::{Body, V3};

fn solve(text: &str) -> (Design, Vec<Body>) {
    let library = Library::load("test", &|name| {
        if name == "test" {
            return Some(text.to_owned());
        }
        bundled(name).map(str::to_owned)
    })
    .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None).unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
}

#[test]
fn bare_protruding_fastener_warns_and_nut_or_tap_silences() {
    let bare = r#"arc 0.1.0
use std/bolt
use std/hole

part plate {
  body = block { length = 12 mm, width = 60 mm, height = 60 mm }
  opening = hole { d = 13.5 mm, depth = 12 mm }
  join opening in body.start
  pin = bolt { size = "M12", length = 35 mm }
  join pin in body.start { lift = pin.table.head }
}
"#;
    let (model, bodies) = solve(bare);
    let notes = check(&model, &bodies);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].message.contains("protrudes without a mating nut"));

    let with_nut = r#"arc 0.1.0
use std/bolt
use std/hole

part plate {
  body = block { length = 12 mm, width = 60 mm, height = 60 mm }
  opening = hole { d = 13.5 mm, depth = 12 mm }
  join opening in body.start
  pin = bolt { size = "M12", length = 35 mm }
  cap = nut { size = "M12" }
  join pin in body.start { lift = pin.table.head }
  join cap on body.end
}
"#;
    let (model, bodies) = solve(with_nut);
    assert!(check(&model, &bodies).is_empty());

    let with_tap = r#"arc 0.1.0
use std/bolt
use std/screw

part plate {
  body = block { length = 12 mm, width = 60 mm, height = 60 mm }
  opening = tapped_through_hole { size = "M12", depth = 12 mm }
  join opening in body.start
  pin = bolt { size = "M12", length = 35 mm }
  join pin in body.start { lift = pin.table.head }
}
"#;
    let (model, bodies) = solve(with_tap);
    assert!(check(&model, &bodies).is_empty());
}

#[test]
fn fluid_cavity_warns_without_seal_and_silences_with_seal() {
    let base = |seal_lines: &str| {
        format!(
            r#"arc 0.1.0
use std/bearing
use std/accessory
use std/seal

part box_unit {{
  cad = {{ oil = {{ of = "room", high = -10 mm, low = -30 mm }} }}
  room = block {{ length = 60 mm, width = 120 mm, height = 120 mm, cut = true }}
  wall = block {{ length = 20 mm, width = 120 mm, height = 120 mm }}
  join wall on room {{ at = 60 mm }}
  seat = bearing {{ size = "6208" }}
  axle = cylinder {{ d = 40 mm, length = 140 mm }}
  drain = oil_plug {{ size = "M20x2" }}
  breather = vent {{ size = "M16" }}
  join seat on room {{ at = 60 mm }}
  join axle on room {{ at = 10 mm }}
  join drain in wall.end {{ lift = drain.proud, across = -50 mm }}
  join breather in wall.end {{ lift = breather.proud, across = 50 mm }}
{seal_lines}
}}
"#
        )
    };
    let (model, bodies) = solve(&base(""));
    let notes = check(&model, &bodies);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].message.contains("without an adjacent seal"),
        "{notes:?}"
    );

    let sealed = base(
        r#"  lip = seal { d = 40 mm, outside = 62 mm, width = 8 mm }
  join lip on seat.inner.end { at = 0 mm }"#,
    );
    let (model, bodies) = solve(&sealed);
    let notes = check(&model, &bodies);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn fluid_cavity_warns_when_drain_or_vent_missing() {
    let bare = r#"arc 0.1.0

part sump {
  cad = { oil = { of = "room", high = -20 mm, low = -60 mm } }
  room = block { length = 100 mm, width = 100 mm, height = 120 mm }
}
"#;
    let (model, bodies) = solve(bare);
    let notes = check(&model, &bodies);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().any(|n| n.message.contains("drain plug")));
    assert!(notes.iter().any(|n| n.message.contains("vent")));
}

#[test]
fn sealed_and_non_z_up_media_cavities_respect_vented_and_up() {
    let sealed = r#"arc 0.1.0

part jacket {
  cad = { medium = [{ of = "room", kind = "coolant", high = -20 mm, vented = false }] }
  room = block { length = 100 mm, width = 100 mm, height = 120 mm }
}
"#;
    let (model, bodies) = solve(sealed);
    assert!(check(&model, &bodies).is_empty());

    let granular = r#"arc 0.1.0

part hopper {
  cad = { medium = [{ of = "room", kind = "granular", mode = "fill", high = -10 mm }] }
  room = block { length = 100 mm, width = 100 mm, height = 120 mm }
}
"#;
    let (model, bodies) = solve(granular);
    assert!(check(&model, &bodies).is_empty());

    let x_up = r#"arc 0.1.0

part vessel {
  cad = { medium = [{ of = "room", kind = "oil", up = [1, 0, 0], high = 80 mm, low = 40 mm, vented = true }] }
  room = block { length = 120 mm, width = 80 mm, height = 80 mm }
}
"#;
    let (model, bodies) = solve(x_up);
    let notes = check(&model, &bodies);
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes.iter().any(|n| n.message.contains("drain plug")));
    assert!(notes.iter().any(|n| n.message.contains("vent")));
}

#[test]
fn catches_head_side_jam_nut_and_non_hex_in_untapped_bore() {
    let jack = r#"arc 0.1.0
use std/bolt
use std/hole

part flange {
  body = block { length = 40 mm, width = 60 mm, height = 60 mm }
  opening = hole { d = 13.5 mm, depth = 35 mm }
  join opening in body.start
  pin = bolt { size = "M12", length = 28 mm }
  jam = nut { size = "M12" }
  join pin in body.start { lift = pin.table.head }
  join jam on body.start { lift = 0 mm }
}
"#;
    let (model, bodies) = solve(jack);
    let notes = check(&model, &bodies);
    assert!(
        notes.iter().any(|n| n.message.contains("untapped bore")),
        "{notes:?}"
    );

    let sock = r#"arc 0.1.0
use std/screw
use std/hole

part block_sock {
  body = block { length = 40 mm, width = 60 mm, height = 60 mm }
  opening = hole { d = 10.5 mm, depth = 30 mm }
  join opening in body.start
  sc = socket_screw { size = "M10", length = 25 mm }
  join sc in body.start { lift = sc.head }
}
"#;
    let (model, bodies) = solve(sock);
    let notes = check(&model, &bodies);
    assert!(
        notes.iter().any(|n| n.message.contains("untapped bore")),
        "{notes:?}"
    );
}

#[test]
fn catches_blind_tapped_hole_bottoming_and_allows_adequate_clearance() {
    let tight = r#"arc 0.1.0
use std/screw

part blind_tight {
  body = block { length = 40 mm, width = 60 mm, height = 60 mm }
  tap = tapped_hole { size = "M12", thread = 18 mm, depth = 22 mm }
  join tap in body.start
  sc = socket_screw { size = "M12", length = 20 mm }
  join sc in body.start { lift = sc.head }
}
"#;
    let (model, bodies) = solve(tight);
    let notes = check(&model, &bodies);
    assert!(
        notes.iter().any(|n| n.message.contains("bottom clearance")),
        "{notes:?}"
    );

    let room = r#"arc 0.1.0
use std/screw

part blind_ok {
  body = block { length = 40 mm, width = 60 mm, height = 60 mm }
  tap = tapped_hole { size = "M12", thread = 20 mm, depth = 26 mm }
  join tap in body.start
  sc = socket_screw { size = "M12", length = 20 mm }
  join sc in body.start { lift = sc.head }
}
"#;
    let (model, bodies) = solve(room);
    assert!(
        check(&model, &bodies).is_empty(),
        "{:?}",
        check(&model, &bodies)
    );
}

#[test]
fn allows_cover_bolt_through_clearance_plate_into_blind_tap() {
    let stack = r#"arc 0.1.0
use std/screw
use std/hole

part cover_stack {
  base = block { length = 40 mm, width = 60 mm, height = 60 mm }
  cover = block { length = 10 mm, width = 60 mm, height = 60 mm }
  join cover on base.start
  clear = hole { d = 9 mm, depth = 10 mm }
  join clear in cover.end
  tap = tapped_hole { size = "M8", thread = 16 mm, depth = 22 mm }
  join tap in base.start
  sc = socket_screw { size = "M8", length = 25 mm }
  join sc in cover.end { lift = sc.head }
}
"#;
    let (model, bodies) = solve(stack);
    let notes = check(&model, &bodies);
    assert!(notes.is_empty(), "{notes:?}");
}

fn boxed(low: u32, feeder: &str) -> String {
    format!(
        r#"arc 0.1.0
use std/gear

part drive {{
  cad = {{ medium = [{{ of = "room", kind = "oil", high = -40 mm, low = -{low} mm }}] }}
  room = block {{ length = 60 mm, width = 300 mm, height = 200 mm, cut = true }}
  walls = block {{ length = 80 mm, width = 320 mm, height = 220 mm }}
  join room on walls {{ at = 10 mm }}
  big = gear {{ module = 3 mm, teeth = 40, width = 20 mm, bore = 30 mm }}
  small = gear {{ module = 3 mm, teeth = 20, width = 20 mm, bore = 20 mm }}
  join big on walls {{ at = 30 mm }}
  join small on walls {{ at = 30 mm, across = 90 mm }}
{feeder}
}}
"#
    )
}

#[test]
fn a_gear_pair_above_the_oil_fails_with_its_name_and_its_gap() {
    let told = |text: &str| {
        let (model, bodies) = solve(text);
        super::dry(&model, &bodies)
    };
    let dry = told(&boxed(80, ""));
    assert_eq!(dry.len(), 1, "{dry:?}");
    let said = &dry[0].message;
    assert!(
        said.contains("drive.big") && said.contains("drive.small"),
        "{said}"
    );
    assert!(said.contains("17.0 mm above"), "{said}");
    assert!(told(&boxed(55, "")).is_empty());
    let rolled = |around: u32| {
        format!(
            "  loose = lifter {{}}\n  join loose.body on big.rim {{ across = 75 mm, around = {around} deg }}\n"
        )
    };
    let lifter = "\npart lifter {\n  brings = \"oil\"\n  body = tube { d = 24 mm, bore = 8 mm, length = 20 mm }\n}\n";
    let fed = |around: u32| {
        let text = boxed(80, &rolled(around));
        told(&text.replace("\npart drive", &format!("{lifter}\npart drive")))
    };
    assert!(fed(270).is_empty(), "{:?}", fed(270));
    assert_eq!(fed(90).len(), 1, "a roller above the oil brings none");
    let lidded = boxed(80, "").replace(
        "join room on walls { at = 10 mm }",
        "join room on walls { at = 10 mm, across = -70 mm }",
    );
    assert_eq!(
        told(&lidded).len(),
        1,
        "one wheel of the pair stands outside the room"
    );
}

#[test]
fn a_bevel_pair_and_a_helical_pair_need_oil_too() {
    let box_of = |low: u32, gears: &str| {
        format!(
            "arc 0.1.0\nuse std/gear\nuse std/bevel\n\npart drive {{\n  cad = {{ medium = [{{ of = \"room\", kind = \"oil\", high = -40 mm, low = -{low} mm }}] }}\n  room = block {{ length = 260 mm, width = 300 mm, height = 300 mm, cut = true }}\n  walls = block {{ length = 280 mm, width = 320 mm, height = 320 mm }}\n  join room on walls {{ at = 10 mm }}\n{gears}}}\n"
        )
    };
    let helical = "  big = gear_wheel { module = 3 mm, teeth = 40, width = 20 mm, bore = 30 mm, helix = 12 deg }\n  small = gear_wheel { module = 3 mm, teeth = 20, width = 20 mm, bore = 20 mm, helix = -12 deg }\n  join big on walls { at = 30 mm }\n  join small on walls { at = 30 mm, across = 91 mm }\n";
    let bevel = "  pair = bevel_pair { module = 4 mm, pinion_teeth = 20, wheel_teeth = 30, pinion_bore = 20 mm, wheel_bore = 30 mm }\n  join pair.wheel on walls { at = 60 mm }\n";
    let told = |low: u32, gears: &str| {
        let (model, bodies) = solve(&box_of(low, gears));
        super::dry(&model, &bodies).len()
    };
    assert_eq!((told(90, helical), told(50, helical)), (1, 0));
    assert_eq!((told(90, bevel), told(50, bevel)), (1, 0));
}

#[test]
fn a_rib_of_the_lid_ends_under_the_outside_of_the_lid() {
    let boxes = [
        (
            "two shafts",
            "first = { at = 0 mm, outside = 62 mm, room = 45 mm }, second = { at = 140 mm, outside = 85 mm, room = 110 mm }, inside = 80 mm, seat = 46 mm",
        ),
        (
            "three shafts",
            "first = { at = 0 mm, outside = 80 mm, room = 50 mm }, second = { at = 150 mm, outside = 100 mm, room = 130 mm }, third = { at = 350 mm, outside = 150 mm, room = 165 mm }, inside = 160 mm",
        ),
        (
            "worm on top",
            "first = { at = 0 mm, outside = 120 mm, room = 130 mm }, second = { at = 240 mm, outside = 200 mm, room = 160 mm }, inside = 250 mm, beside = { from = 130 mm, wide = 80 mm }, cross = { up = 200 mm, side = 70 mm, over = 110 mm, far = 90 mm, wide = 20 mm, wheel = 125 mm, half = 60 mm, tip = 40 mm, hold = 40 mm }",
        ),
    ];
    for (name, given) in boxes {
        let text = format!(
            "arc 0.1.0\nuse std/casing\nuse std/lid\n\npart one {{\n  size = casing_size {{ {given} }}\n  lid = coaxial_lid {{ size = size }}\n}}\n"
        );
        let (model, bodies) = solve(&text);
        let lid = bodies
            .iter()
            .find(|body| body.path.contains("lid"))
            .unwrap();
        let number = |path: &str| {
            let node = model.root.find("size").unwrap();
            let (at, key) = path.split_once('.').unwrap_or(("", path));
            let value = if at.is_empty() {
                node.fact(key)
            } else {
                node.fact(at).and_then(|one| one.field(key))
            };
            value
                .and_then(arc_design::Value::number)
                .map_or(0.0, |one| one.base)
        };
        let top = |x: f64, y: f64| {
            let spans = lid.spans(V3::new(x, y, 1e4), -V3::Z);
            1e4 - spans.first().map_or(1e4, |span| span.0)
        };
        let bounds = lid.bounds().unwrap();
        let wall = number("wall");
        let front = (bounds.high.y + bounds.low.y - number("inside")) / 2.0 - wall;
        let mut ribs = 0;
        for shaft in ["first.at", "second.at", "third.at"] {
            for off in [-0.45_f64, 0.45] {
                let x = off.mul_add(wall, number(shaft));
                let (rib, roof) = (top(x, front - 0.5), top(x, front + wall / 2.0));
                assert!(
                    rib <= roof + 0.01,
                    "{name}, {shaft}: the rib reaches {rib}, the lid {roof}"
                );
                ribs += usize::from(rib > number("flange") + 1.0);
            }
        }
        assert!(ribs >= 4, "{name}: {ribs}");
    }
}
