use super::{columns, roman, shafts};
use crate::{Design, Library, design};

const LINES: &str = "arc 0.1.0

part line {
  in speed: rate
  in torque: torque
  shaft = cylinder { d = 40 mm, length = 200 mm }
}

part sum {
  in speed: rate
  in torque: torque
}

part choice {
  motor_load = { speed = 1460 rpm, power = 13.1 kW }
}

part plate {
  speed = 1460 rpm
  torque = 72 Nm
}

part drive {
  pick = choice {}
  motor = plate {}
  guess = sum { speed = 508 rpm, torque = 219.4 Nm }
  load = sum { speed = 13.7 rpm, torque = 6215 Nm }
  rated = sum { speed = 515.1 rpm, torque = 267 Nm }
  fast = line { speed = 515.1 rpm, torque = 201.5 Nm }
  slow = line { speed = 14 rpm, torque = 6215 Nm }
  join slow on fast.shaft.end
}
";

fn read(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned())).unwrap();
    design(&library, None).unwrap().0
}

#[test]
fn a_built_shaft_beats_every_sum_near_its_speed() {
    let root = read(LINES).root;
    let found = shafts(&root, None);
    let nm = arc_syntax::unit("Nm").unwrap().factor;
    let torques: Vec<f64> = found.iter().map(|spin| spin.torque / nm).collect();
    assert_eq!(found.len(), 3, "{found:?}");
    assert!((torques[1] - 201.5).abs() < 1e-6, "{torques:?}");
    assert!((torques[2] - 6215.0).abs() < 1e-6, "{torques:?}");
}

#[test]
fn the_motor_column_carries_the_peak_load() {
    let found = columns(&read(LINES).root, None);
    let labels: Vec<&str> = found.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["Motor", "I", "Load"]);
    let kw = arc_syntax::unit("kW").unwrap().factor;
    assert!((found[0].1.power() / kw - 13.1).abs() < 1e-6);
}

#[test]
fn roman_numbers_go_past_eight() {
    let all = [1, 8, 9, 12, 14].map(roman);
    assert_eq!(all, ["I", "VIII", "IX", "XII", "XIV"]);
}
