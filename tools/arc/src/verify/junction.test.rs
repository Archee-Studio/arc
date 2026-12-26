use super::check;
use arc_design::{Design, Library, bundled, design};
use arc_solid::Body;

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
