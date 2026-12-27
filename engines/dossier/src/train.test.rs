use arc_design::Library;

use crate::piece::{Piece, Run};
use crate::{Inputs, Sheets, paper};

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

part drive {
  target = sum { speed = 514.1 rpm, torque = 219.4 Nm }
  fast = line { speed = 515.1 rpm, torque = 201.5 Nm }
  slow = line { speed = 14 rpm, torque = 6215 Nm }
  join slow on fast.shaft.end
}
";

#[test]
fn the_report_gives_each_shaft_the_numbers_it_was_built_for() {
    let library = Library::load("drive.arcl", &|_| Some(LINES.to_owned())).unwrap();
    let design = arc_design::design(&library, None).unwrap().0;
    let sheets = Sheets {
        made: Vec::new(),
        bought: Vec::new(),
    };
    let paper = paper(&Inputs {
        file: "drive.arcl",
        design: &design,
        bodies: &[],
        sheets: &sheets,
        studies: &[],
        open: &[],
        faults: &[],
        views: &[],
    });
    let rows = paper.pieces.iter().find_map(|piece| match piece {
        Piece::Table(table) if table.title.contains("speed and torque") => Some(&table.rows),
        _ => None,
    });
    let texts: Vec<&str> = rows
        .unwrap()
        .iter()
        .flatten()
        .flatten()
        .filter_map(|run| match run {
            Run::Text(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"201.5 N\u{b7}m"), "{texts:?}");
    assert!(texts.contains(&"515.1 rpm"), "{texts:?}");
    assert!(!texts.iter().any(|text| text.contains("219")), "{texts:?}");
}
