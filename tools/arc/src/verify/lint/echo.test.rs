use arc_design::{Library, design};

use super::echoes;

fn told(src: &str) -> Vec<String> {
    let lib = Library::load("sample.arcl", &|name| {
        (name == "sample.arcl").then(|| src.to_owned())
    })
    .unwrap();
    let (built, _) = design(&lib, None).unwrap();
    echoes(&built)
        .into_iter()
        .map(|note| note.message)
        .collect()
}

const PIN: &str = "arc 0.1.0

part pin_plan {
  in load: force
  in d = 0 mm
  in grade = \"usual\"
  least = load / (10 N/mm)
  chosen = { d = max(least, d), grade = \"8.8\" }
}
";

#[test]
fn one_input_on_both_sides_proves_nothing() {
    let notes = told(&format!(
        "{PIN}
part frame {{
  in bore = 30 mm
  pin = pin_plan {{ load = 200 N, d = bore }}
  body = block {{ length = bore, width = 20 mm, height = 10 mm }}
  check pin.d >= bore, \"the pin does not fill the bore\"
  check pin.chosen.d >= bore, \"the pin does not fill the bore\"
}}
"
    ));
    assert_eq!(
        notes,
        ["dead check `pin.d >= bore` always holds: `pin.d` and `bore` are the same value"]
    );
}

#[test]
fn a_copy_is_followed_through_plans_and_records() {
    let notes = told(&format!(
        "{PIN}
part plan {{
  in bore = 30 mm
  pin = pin_plan {{ load = 200 N, d = bore }}
  sizes = {{ hole = bore }}
}}

part frame {{
  sums = plan {{}}
  body = block {{ length = 40 mm, width = 20 mm, height = 10 mm }}
  check sums.pin.d >= sums.sizes.hole and sums.bore <= sums.pin.d, \"the pin does not fill the bore\"
}}
"
    ));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("dead check"), "{notes:?}");
}

#[test]
fn separate_inputs_and_a_parts_own_inputs_are_left_alone() {
    let notes = told(
        "arc 0.1.0

part sleeve {
  in outside = 40 mm
  in inside = 20 mm
  body = tube { d = outside + 10 mm, bore = inside, length = 20 mm }
  check outside >= inside, \"the wall is gone\"
}

part frame {
  in wide = 30 mm
  wall = 8 mm
  rib = 8 mm
  half = wide / 2
  ring = sleeve { outside = wide, inside = wide }
  check wall >= rib, \"the rib is thicker than the wall\"
  check ring.outside >= wall, \"the ring is thinner than the wall\"
  check half <= wide, \"half is more than the whole\"
}
",
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_request_read_as_a_result_names_the_chosen_value() {
    let notes = told(&format!(
        "{PIN}
part frame {{
  small = pin_plan {{ load = 200 N, d = 12 mm }}
  held = pin_plan {{ load = 100 N, d = 12 mm, grade = \"8.8\" }}
  body = cylinder {{ d = small.d, length = held.d }}
  label = held.grade
}}
"
    ));
    assert_eq!(
        notes,
        ["`small.d` is the 12 mm asked for, not the one chosen: `small.chosen.d` is 20 mm"]
    );
}
