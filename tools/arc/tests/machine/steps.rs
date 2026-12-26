use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn steps(path: &Path) -> Value {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(["read", "--steps", "--json"])
        .arg(path)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
    serde_json::from_slice(&done.stdout).unwrap()
}

fn rod(name: &str, ring: &str) -> Value {
    let text = format!(
        "arc 0.1.0

part rod {{
  low = cylinder {{ d = 30 mm, length = 5 mm }}
  mid = cylinder {{ d = 20 mm, length = 10 mm }}
  high = cylinder {{ d = 30 mm, length = 5 mm }}
  join mid on low.right {{ centred = true }}
  join high on mid.right {{ centred = true }}
}}

part ring {{
  {ring}
  body = tube {{ d = 40 mm, bore = 20.2 mm, length = 8 mm }}
}}

part whole {{
  rod = rod {{}}
  ring = ring {{}}
  join ring on rod.low.right {{ lift = 1 mm, centred = true }}
}}
"
    );
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, text).unwrap();
    steps(&path)
}

fn count(steps: &Value) -> (usize, BTreeSet<String>) {
    let (mut all, mut seen) = (0, BTreeSet::new());
    for step in steps.as_array().unwrap() {
        if let Some(first) = step.get("first") {
            let (many, inside) = count(first);
            all += many;
            seen.extend(inside);
        } else {
            let put = step["put"].as_array().unwrap();
            all += put.len();
            seen.extend(put.iter().map(|path| path.as_str().unwrap().to_owned()));
        }
    }
    (all, seen)
}

fn check(name: &str, text: &str) -> Value {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, text).unwrap();
    steps(&path)
}

#[test]
fn a_ring_between_two_shoulders_has_no_way_in_unless_it_opens() {
    let shut = rod("shut", "");
    assert_eq!(shut["stuck"][0]["bodies"].as_array().unwrap().len(), 2);
    let open = rod("open", "bends = true");
    assert_eq!(open["stuck"], Value::Array(Vec::new()), "{open}");
}

#[test]
fn a_part_sealed_inside_a_hollow_box_has_no_way_in() {
    let found = check(
        "sealed",
        "arc 0.1.0

part shell {
  outer = block { length = 40 mm, width = 40 mm, height = 40 mm }
  inner = block { length = 24 mm, width = 24 mm, height = 24 mm, cut = true }
  join inner in outer.top { centred = true, lift = -8 mm }
}

part core {
  body = cylinder { d = 14 mm, length = 14 mm }
}

part sealed {
  shell = shell {}
  core = core {}
  join core in shell.outer.top { centred = true, lift = -13 mm }
}
",
    );
    let bodies = found["stuck"][0]["bodies"].as_array().unwrap();
    assert_eq!(bodies.len(), 2, "{found}");
}

#[test]
fn a_tilted_plug_slides_out_along_its_own_axis() {
    let found = check(
        "tilted",
        "arc 0.1.0

part base {
  body = extrude {
    view = \"front\"
    length = 30 mm
    outline = [[0 mm, 0 mm], [40 mm, 0 mm], [40 mm, 20 mm], [20 mm, 40 mm], [0 mm, 40 mm]]
  }
  bore = cylinder { d = 10 mm, length = 16 mm, cut = true }
  join bore in body.side3 { centred = true }
}

part plug {
  body = cylinder { d = 9.6 mm, length = 14 mm }
}

part tilted {
  base = base {}
  plug = plug {}
  join plug in base.body.side3 { centred = true, lift = 10 mm }
}
",
    );
    assert_eq!(found["stuck"], Value::Array(Vec::new()), "{found}");
    let moved = found["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| {
            step["put"]
                .as_array()
                .unwrap()
                .iter()
                .any(|name| name == "tilted.plug")
        })
        .unwrap();
    let along = moved["along"][0].as_array().unwrap();
    let x = along[0].as_f64().unwrap().abs();
    let z = along[2].as_f64().unwrap().abs();
    assert!(x > 0.6 && z > 0.6, "{found}");
}

#[test]
fn a_pin_trapped_under_an_overhang_names_the_headroom_axis() {
    let found = check(
        "overhang",
        "arc 0.1.0

part bracket {
  plate = block { length = 40 mm, width = 40 mm, height = 20 mm }
  post = block { length = 10 mm, width = 40 mm, height = 25 mm }
  roof = block { length = 40 mm, width = 40 mm, height = 10 mm }
  join post on plate.top { left = 0 mm, centred = true }
  join roof on post.top { left = 0 mm, centred = true }
  bore = cylinder { d = 10 mm, length = 22 mm, cut = true }
  join bore in plate.top { left = 25 mm, centred = true }
}

part pin {
  head = cylinder { d = 16 mm, length = 6 mm }
  shank = cylinder { d = 8 mm, length = 50 mm }
  join shank on head.end { centred = true }
}

part overhang {
  bracket = bracket {}
  pin = pin {}
  join pin.head in bracket.plate.top { left = 25 mm, centred = true, lift = 6.1 mm }
}
",
    );
    let stuck = &found["stuck"][0];
    assert_eq!(stuck["bodies"].as_array().unwrap().len(), 2, "{found}");
    let along = stuck["along"].as_array().unwrap();
    let z = along[2].as_f64().unwrap();
    assert!(z > 0.99, "{found}");
}

#[test]
fn a_whole_machine_goes_together_with_each_body_put_in_once() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts/gearbox.arcl");
    let found = steps(&file);
    assert_eq!(found["stuck"], Value::Array(Vec::new()), "{found}");
    let (all, seen) = count(&found["steps"]);
    assert!(all > 40, "{all}");
    assert_eq!(all, seen.len());
}
