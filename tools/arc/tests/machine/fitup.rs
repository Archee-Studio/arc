use std::collections::BTreeMap;

use arc::Record;

fn told(text: &str) -> Vec<String> {
    let text = format!("arc 0.1.0\n\n{text}");
    let record = Record::new(BTreeMap::from([("rig.arcl".to_owned(), text)]));
    let found = record.check();
    found.problems.into_iter().map(|one| one.message).collect()
}

fn hits(text: &str, words: &str) -> usize {
    let told = told(text);
    let hits = told.iter().filter(|one| one.contains(words)).count();
    assert_eq!(told.len(), hits, "{told:?}");
    hits
}

const STACK: &str = r#"
part house {
  body = cylinder { d = 120 mm, length = 60 mm }
  bore = cylinder { d = 80 mm, length = 40 mm, cut = true }
  through = cylinder { d = 60 mm, length = 60 mm, cut = true }
  join bore in body.start
  join through in body.start
}

part ring {
  ADJUST
  tube = tube { d = 80 mm, bore = 40 mm, length = 18 mm }
}

part lid {
  plate = cylinder { d = 120 mm, length = 10 mm }
  rim = tube { d = 80 mm, bore = 66 mm, length = REACH }
  join plate, rim
}

part rig {
  house = house {}
  ring = ring {}
  lid = lid {}
  join ring.tube on house.bore { at = 22 mm }
  join lid.plate.end on house.body.start
}
"#;

fn stack(reach: &str, adjust: &str) -> usize {
    let text = STACK.replace("REACH", reach).replace("ADJUST", adjust);
    hits(&text, "seated twice")
}

#[test]
fn a_lid_on_its_face_and_on_the_ring_is_seated_twice() {
    assert_eq!(stack("22 mm", ""), 1);
    assert_eq!(stack("21.8 mm", ""), 0);
    assert_eq!(stack("22 mm", "adjusts = true"), 0);
}

const WALL: &str = r#"
use std/bolt

part frame {
  body = block { length = 200 mm, width = 200 mm, height = 20 mm }
  wall = block { length = 200 mm, width = 10 mm, height = 60 mm }
  join wall on body.top { back = 0 mm }
  holes = tapped_hole { size = "M10", thread = 15 mm }
  join holes in body.top { left = 100 mm, back = BACK }
}

part roof {
  body = block { length = 200 mm, width = 200 mm, height = 10 mm }
}

part rig {
  frame = frame {}
  roof = roof {}
  join roof on frame.wall.top { back = 0 mm }
  bolts = bolt { size = "M10", length = 12 mm }
  join bolts in frame.body.top { left = 100 mm, back = BACK, lift = bolts.table.head }
}
"#;

#[test]
fn a_bolt_against_a_wall_has_no_room_for_a_tool() {
    let wall = |back: &str| hits(&WALL.replace("BACK", back), "no tool can turn");
    assert_eq!(wall("19 mm"), 1);
    assert_eq!(wall("60 mm"), 0);
}

#[test]
fn a_bolt_under_a_roof_is_turned_before_the_roof_goes_on() {
    let low = WALL
        .replace("BACK", "24 mm")
        .replace("height = 60 mm", "height = 12 mm");
    assert_eq!(hits(&low, "no tool can turn"), 0);
    let fixed = low.replace("  join wall on", "  cap = block { length = 200 mm, width = 200 mm, height = 10 mm }\n  join cap on wall.top { back = 0 mm }\n  join wall on").replace("join roof on frame.wall.top", "join roof on frame.cap.top");
    assert_eq!(hits(&fixed, "no tool can turn"), 1);
}
